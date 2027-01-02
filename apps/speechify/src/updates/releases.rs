use serde::{Deserialize, Serialize};
use speechify_core::Channel;
use std::time::Duration;
use ts_rs::TS;

const PER_PAGE: usize = 100;
const TIMEOUT: Duration = Duration::from_secs(20);
const MANIFEST: &str = "update.json";
const PREVIEW_OF: &str = " — Preview of ";

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export)]
pub struct Release {
    pub version: String,
    pub branch: Option<String>,
    pub date: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct Releases {
    pub releases: Vec<Release>,
    pub next: Option<u32>,
}

#[derive(Deserialize)]
struct Published {
    name: Option<String>,
    tag_name: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

impl Published {
    fn on(self, channel: Channel) -> Option<Release> {
        let listed = !self.draft && self.prerelease == (channel != Channel::Stable);
        let signed = self.assets.iter().any(|asset| asset.name == MANIFEST);
        let date = self.published_at.filter(|_| listed && signed)?;
        let version = self.tag_name.strip_prefix('v')?;
        if channel_of(version)? != channel {
            return None;
        }
        let branch = self
            .name
            .as_deref()
            .and_then(|name| name.split_once(PREVIEW_OF))
            .map(|(_, branch)| branch.to_string());
        Some(Release {
            version: version.to_string(),
            branch,
            date,
        })
    }
}

pub fn channel_of(version: &str) -> Option<Channel> {
    let (number, suffix) = match version.split_once('-') {
        Some((number, suffix)) => (number, Some(suffix)),
        None => (version, None),
    };
    let parts: Vec<&str> = number.split('.').collect();
    if parts.len() != 3 || !parts.iter().all(|part| is_number(part)) {
        return None;
    }
    match suffix.map(|suffix| suffix.split_once('.')) {
        None => Some(Channel::Stable),
        Some(Some(("nightly", run))) if is_number(run) => Some(Channel::Nightly),
        Some(Some(("preview", run))) if is_number(run) => Some(Channel::Preview),
        _ => None,
    }
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn list(api: &str, channel: Channel, mut page: u32) -> Result<Releases, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent("Speechify")
        .build()
        .into();
    if channel == Channel::Stable {
        let latest = get(&agent, &format!("{api}/releases/latest"))?;
        let release = latest.map(|text| parse::<Published>(&text)).transpose()?;
        return Ok(Releases {
            releases: release.and_then(|release| release.on(channel)).into_iter().collect(),
            next: None,
        });
    }
    loop {
        let url = format!("{api}/releases?per_page={PER_PAGE}&page={page}");
        let items: Vec<Published> = parse(&get(&agent, &url)?.unwrap_or_else(|| "[]".to_string()))?;
        let more = items.len() == PER_PAGE;
        let mut releases: Vec<Release> = items.into_iter().filter_map(|item| item.on(channel)).collect();
        releases.sort_by(|a, b| b.date.cmp(&a.date));
        if channel == Channel::Nightly {
            releases.truncate(1);
        }
        if !releases.is_empty() || !more {
            let next = (channel == Channel::Preview && more).then_some(page + 1);
            return Ok(Releases { releases, next });
        }
        page += 1;
    }
}

fn get(agent: &ureq::Agent, url: &str) -> Result<Option<String>, String> {
    match agent.get(url).header("Accept", "application/vnd.github+json").call() {
        Ok(mut response) => response
            .body_mut()
            .read_to_string()
            .map(Some)
            .map_err(|error| error.to_string()),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(ureq::Error::StatusCode(status)) => Err(format!("GitHub answered with status {status}.")),
        Err(error) => Err(error.to_string()),
    }
}

fn parse<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|error| format!("GitHub sent an unexpected answer: {error}"))
}
