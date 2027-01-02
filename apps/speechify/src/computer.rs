use crate::Updates;
use speechify_core::{ModelFile, Platform};
use speechify_os::Desktop;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, Runtime};

#[derive(Clone)]
pub struct Folders {
    pub data: PathBuf,
    pub models: PathBuf,
}

pub trait Computer<R: Runtime>: Send + 'static {
    type Platform: Platform;

    fn folders(&self, app: &AppHandle<R>) -> tauri::Result<Folders>;
    fn speech_model(&self) -> ModelFile;
    fn platform(&self) -> speechify_core::Result<Self::Platform>;
    fn updates(&self) -> Updates<R>;
}

pub struct ThisComputer;

impl<R: Runtime> Computer<R> for ThisComputer {
    type Platform = Desktop;

    fn folders(&self, app: &AppHandle<R>) -> tauri::Result<Folders> {
        let data = app.path().app_data_dir()?;
        Ok(Folders {
            models: data.join("models"),
            data,
        })
    }

    fn speech_model(&self) -> ModelFile {
        ModelFile::reference()
    }

    fn platform(&self) -> speechify_core::Result<Desktop> {
        Desktop::new()
    }

    fn updates(&self) -> Updates<R> {
        Updates::github()
    }
}
