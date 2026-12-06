mod commands;
mod diagnostics;
mod shell;
mod updates;
mod wiring;
mod worker;

use speechify_application::dictation::Event;
use speechify_application::services::Bar;
use std::sync::Arc;
use tauri::{App, Context, Manager, RunEvent, WindowEvent};

const VERSION: &str = match option_env!("SPEECHIFY_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

pub fn context() -> Context {
    tauri::generate_context!()
}

pub fn launch(arguments: Vec<String>, context: Context) -> Option<App> {
    if arguments.iter().any(|arg| arg == "--version") {
        println!("speechify {VERSION}");
        return None;
    }
    if wiring::answer_probe(&arguments) {
        return None;
    }
    let toggle = arguments.iter().any(|arg| arg == "--toggle");
    let cancel = arguments.iter().any(|arg| arg == "--cancel");
    let background = arguments.iter().any(|arg| arg == "--background") || toggle || cancel;
    let builder = tauri::Builder::default().plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
        // A second launch talks to the running app: `speechify --toggle`
        // starts or stops dictation (for system shortcuts on Wayland).
        let Some(shared) = app.try_state::<Arc<worker::Shared>>() else { return };
        if arguments.iter().any(|arg| arg == "--toggle") {
            shared.send(worker::WorkerMessage::Input(Event::BarClick));
        } else if arguments.iter().any(|arg| arg == "--update") {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = updates::install(&app).await;
            });
        } else if arguments.iter().any(|arg| arg == "--cancel") {
            shared.send(worker::WorkerMessage::Input(Event::BarCancel));
        } else if !arguments.iter().any(|arg| arg == "--background") {
            shell::show_main(app, "home");
        }
    }));
    let app = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--background"]),
        ))
        .invoke_handler(tauri::generate_handler![
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::pause_shortcuts,
            commands::status::get_status,
            commands::models::rewrite_status,
            commands::history::history,
            commands::history::edit_dictation,
            commands::history::delete_dictations,
            commands::history::flag_dictation,
            commands::history::dictation_audio,
            commands::history::copy_text,
            commands::insights::get_insights,
            commands::vocabulary::dictionary,
            commands::vocabulary::add_word,
            commands::vocabulary::remove_word,
            commands::vocabulary::suggestions,
            commands::vocabulary::resolve_suggestion,
            commands::vocabulary::snippets,
            commands::vocabulary::save_snippet,
            commands::vocabulary::delete_snippet,
            commands::notes::notes,
            commands::notes::save_note,
            commands::notes::delete_note,
            commands::rules::rules,
            commands::rules::save_rules,
            commands::models::models,
            commands::models::download_model,
            commands::models::cancel_download,
            commands::models::delete_model,
            commands::models::pull_rewrite_model,
            commands::review::teacher_status,
            commands::review::run_teacher,
            commands::review::export_training,
            commands::diagnostics::export_diagnostics,
            commands::preview::try_format,
            commands::bar::bar_action,
            commands::bar::bar_hit,
            commands::updates::check_update,
            commands::updates::install_update,
        ])
        .setup(move |app| {
            match app.path().app_log_dir() {
                Ok(dir) => {
                    if let Err(error) = diagnostics::init(&dir) {
                        eprintln!("Could not start Speechify diagnostics: {error}");
                    }
                }
                Err(error) => eprintln!("Could not find Speechify diagnostics folder: {error}"),
            }
            diagnostics::event("app.version", VERSION);
            let shared = worker::start(app.handle().clone())?;
            app.manage(shared.clone());
            for window in &app.config().app.windows {
                tauri::WebviewWindowBuilder::from_config(app.handle(), window)?.build()?;
            }
            #[cfg(target_os = "macos")]
            shell::build_app_menu(app.handle())?;
            shell::build_tray(app.handle())?;
            shell::track_bar(app.handle());
            #[cfg(target_os = "macos")]
            shell::bar_never_activates(app.handle());
            shell::place_bar(app.handle(), &Bar::Idle);
            if toggle {
                shared.send(worker::WorkerMessage::StartupToggle);
            }
            if !background {
                shell::show_main(app.handle(), "home");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(context)
        .expect("Speechify could not start");
    Some(app)
}

pub fn run(app: App) {
    app.run(|app, event| {
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen { .. } = event {
            shell::show_main(app, "home");
            return;
        }
        if let RunEvent::Exit = event {
            if let Some(shared) = app.try_state::<Arc<worker::Shared>>() {
                shared.release_for_exit(wiring::RELEASE_WAIT + std::time::Duration::from_secs(5));
            }
            return;
        }
        if let RunEvent::ExitRequested { api, code, .. } = event {
            diagnostics::event(
                "app.exit_requested",
                if code.is_some() { "explicit" } else { "implicit" },
            );
            // Only an explicit Quit (which passes a code) ends the app.
            if code.is_none() {
                api.prevent_exit();
            }
        }
    });
}
