use crate::http;
use serde::Deserialize;
use serde_json::{Value, json};
use speechify_app::{Install, Updates};
use std::collections::BTreeMap;
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use tauri::test::MockRuntime;

const SIGNED: &str = include_str!("../../fixtures/updates.json");
const INSTALLER: &str = "installer";
const PLATFORMS: [&str; 6] = [
    "linux-x86_64",
    "linux-aarch64",
    "darwin-x86_64",
    "darwin-aarch64",
    "windows-x86_64",
    "windows-aarch64",
];

#[derive(Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Published {
    pub pages: Vec<Vec<Value>>,
    pub latest: Option<Value>,
    pub latest_fails: bool,
    pub install_fails: Option<String>,
}

#[derive(Deserialize)]
struct Signed {
    pubkey: String,
    installer: String,
    signatures: BTreeMap<String, String>,
}

struct Feed {
    published: Published,
    signed: Signed,
    downloads: String,
    pages: Mutex<Vec<Option<u32>>>,
}

#[derive(Clone)]
pub struct ReleaseServer {
    feed: Arc<Feed>,
    api: String,
    installs: Arc<Mutex<Vec<String>>>,
}

impl ReleaseServer {
    pub fn serving(published: Published) -> ReleaseServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let feed = Arc::new(Feed {
            published,
            signed: serde_json::from_str(SIGNED).unwrap(),
            downloads: format!("{url}/download"),
            pages: Mutex::default(),
        });
        let serving = Arc::clone(&feed);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                serve(&serving, stream);
            }
        });
        ReleaseServer {
            feed,
            api: format!("{url}/repos"),
            installs: Arc::default(),
        }
    }

    pub fn plugin_config(&self) -> Value {
        json!({
            "pubkey": self.feed.signed.pubkey,
            "requireSignedVersion": true,
            "dangerousInsecureTransportProtocol": true
        })
    }

    pub fn updates(&self) -> Updates<MockRuntime> {
        let installs = Arc::clone(&self.installs);
        let fails = self.feed.published.install_fails.clone();
        let install: Install<MockRuntime> = Box::new(move |_, update, _| match &fails {
            Some(reason) => Err(reason.clone()),
            None => {
                installs.lock().unwrap().push(update.version.clone());
                Ok(())
            }
        });
        Updates::new(self.api.clone(), self.feed.downloads.clone(), install)
    }

    pub fn pages(&self) -> Vec<Option<u32>> {
        self.feed.pages.lock().unwrap().clone()
    }

    pub fn installs(&self) -> Vec<String> {
        self.installs.lock().unwrap().clone()
    }
}

fn serve(feed: &Feed, mut stream: TcpStream) {
    let Some(request) = http::read(&stream) else {
        return;
    };
    let path = request.path.trim_start_matches('/');
    let (status, body) = if path == "repos/releases/latest" {
        feed.pages.lock().unwrap().push(None);
        match (&feed.published.latest, feed.published.latest_fails) {
            (_, true) => (403, json!({"message": "API rate limit exceeded"})),
            (Some(latest), false) => (200, latest.clone()),
            (None, false) => (404, json!({"message": "Not Found"})),
        }
    } else if let Some(page) = path
        .strip_prefix("repos/releases?per_page=100&page=")
        .and_then(|page| page.parse::<u32>().ok())
    {
        feed.pages.lock().unwrap().push(Some(page));
        let index = usize::try_from(page).unwrap_or(usize::MAX).saturating_sub(1);
        (200, json!(feed.published.pages.get(index).cloned().unwrap_or_default()))
    } else if let Some(version) = path
        .strip_prefix("download/v")
        .and_then(|rest| rest.strip_suffix("/update.json"))
    {
        (200, manifest(feed, version))
    } else if path.starts_with("download/v") && path.ends_with(INSTALLER) {
        let installer = feed.signed.installer.as_bytes();
        if http::head(
            &mut stream,
            200,
            "application/octet-stream",
            Some(installer.len() as u64),
        )
        .is_ok()
        {
            let _ = stream.write_all(installer);
        }
        return;
    } else {
        (404, Value::Null)
    };
    http::respond(&mut stream, status, &body.to_string());
}

fn manifest(feed: &Feed, version: &str) -> Value {
    let signatures = &feed.signed.signatures;
    let signature = signatures.get(version).or_else(|| signatures.values().next());
    let url = format!("{}/v{version}/{INSTALLER}", feed.downloads);
    let platforms: BTreeMap<&str, Value> = PLATFORMS
        .into_iter()
        .map(|platform| (platform, json!({"url": url, "signature": signature})))
        .collect();
    json!({"version": version, "platforms": platforms})
}
