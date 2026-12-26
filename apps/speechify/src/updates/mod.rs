mod releases;

use speechify_core::Channel;
use std::fmt::Display;
use std::time::Duration;
use tauri::async_runtime::{Mutex, spawn_blocking};
use tauri::{AppHandle, Manager, Runtime, State, Url};
use tauri_plugin_updater::{Update, UpdaterExt};

const GITHUB_API: &str = "https://api.github.com/repos/Sumedhbhat/speechify";
const GITHUB_DOWNLOADS: &str = "https://github.com/Sumedhbhat/speechify/releases/download";
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
const BUSY: &str = "An update is already in progress.";

pub type Install<R> = Box<dyn Fn(&AppHandle<R>, &Update, &[u8]) -> Result<(), String> + Send + Sync>;

pub struct Updates<R: Runtime> {
    api: String,
    downloads: String,
    install: Install<R>,
    downloaded: Mutex<Option<(Update, Vec<u8>)>>,
}

impl<R: Runtime> Updates<R> {
    pub fn new(api: impl Into<String>, downloads: impl Into<String>, install: Install<R>) -> Updates<R> {
        Updates {
            api: api.into(),
            downloads: downloads.into(),
            install,
            downloaded: Mutex::new(None),
        }
    }

    pub fn github() -> Updates<R> {
        Updates::new(GITHUB_API, GITHUB_DOWNLOADS, Box::new(install_and_restart))
    }
}

fn install_and_restart<R: Runtime>(app: &AppHandle<R>, update: &Update, bytes: &[u8]) -> Result<(), String> {
    update.install(bytes).map_err(text)?;
    app.request_restart();
    Ok(())
}

fn text(error: impl Display) -> String {
    error.to_string()
}

#[tauri::command]
pub async fn releases<R: Runtime>(
    app: AppHandle<R>,
    channel: Channel,
    page: u32,
) -> Result<releases::Releases, String> {
    let api = app.state::<Updates<R>>().api.clone();
    spawn_blocking(move || releases::list(&api, channel, page))
        .await
        .map_err(text)?
}

#[tauri::command]
pub async fn download_update<R: Runtime>(
    app: AppHandle<R>,
    updates: State<'_, Updates<R>>,
    version: String,
) -> Result<(), String> {
    let mut downloaded = updates.downloaded.try_lock().map_err(|_| BUSY)?;
    *downloaded = None;
    releases::channel_of(&version).ok_or("This is not a Speechify release.")?;
    let base = format!("{}/v{version}/", updates.downloads);
    let endpoint = Url::parse(&format!("{base}update.json")).map_err(text)?;
    let closing = app.clone();
    let mut update = app
        .updater_builder()
        .endpoints(vec![endpoint])
        .map_err(text)?
        .timeout(CHECK_TIMEOUT)
        .version_comparator(move |current, release| {
            release.version.to_string() == version && current.to_string() != version
        })
        .on_before_exit(move || closing.cleanup_before_exit())
        .build()
        .map_err(text)?
        .check()
        .await
        .map_err(text)?
        .ok_or("The selected release is unavailable or already installed.")?;
    if !update.download_url.as_str().starts_with(&base) {
        return Err("The installer does not belong to the selected release.".into());
    }
    update.timeout = Some(DOWNLOAD_TIMEOUT);
    let bytes = update.download(|_, _| {}, || {}).await.map_err(text)?;
    *downloaded = Some((update, bytes));
    Ok(())
}

#[tauri::command]
pub async fn install_update<R: Runtime>(
    app: AppHandle<R>,
    updates: State<'_, Updates<R>>,
    version: String,
) -> Result<(), String> {
    let mut downloaded = updates.downloaded.try_lock().map_err(|_| BUSY)?;
    let (update, bytes) = downloaded
        .take()
        .filter(|(update, _)| update.version == version)
        .ok_or("Download this version before installing.")?;
    (updates.install)(&app, &update, &bytes)
}
