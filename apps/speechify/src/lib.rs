mod bar;
mod bridge;
mod computer;
mod dictation;
mod insight;
mod library;
mod updates;
mod window;

pub use bridge::{EVENT, Numbered, Snapshot};
pub use computer::{Computer, Folders, ThisComputer};
pub use updates::{Install, Updates};
pub use window::show as show_window;

use bridge::Bridge;
use tauri::{Builder, Context, Manager, Runtime};

pub fn app<R: Runtime>(builder: Builder<R>, computer: impl Computer<R>) -> Builder<R> {
    builder
        .manage(Bridge::default())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            bridge::replay,
            library::history,
            library::settings,
            library::set_settings,
            library::vocabulary,
            library::set_vocabulary,
            updates::releases,
            updates::download_update,
            updates::install_update
        ])
        .on_window_event(window::hide_main_instead_of_closing)
        .setup(move |app| {
            let Folders { data, models } = computer.folders(app.handle())?;
            let library = speechify_core::Library::open(&data).map_err(|error| error.to_string())?;
            insight::install(app.handle(), &data).map_err(|error| error.to_string())?;
            app.manage(library.clone());
            app.manage(computer.updates());
            dictation::spawn(app.handle().clone(), library, models, computer);
            Ok(())
        })
}

pub fn context<R: Runtime>() -> Context<R> {
    tauri::generate_context!()
}
