use super::show_main;
use crate::worker::{Shared, WorkerMessage};
use speechify_application::dictation::Event;
use speechify_application::shortcuts::Bind;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, label: &str| MenuItem::with_id(app, id, label, true, None::<&str>);
    let menu = Menu::with_items(
        app,
        &[
            &item("open", "Open Speechify")?,
            &item("toggle", "Start or stop dictation")?,
            &PredefinedMenuItem::separator(app)?,
            &item("paste", "Paste last dictation")?,
            &item("copy", "Copy last dictation")?,
            &PredefinedMenuItem::separator(app)?,
            &item("settings", "Settings")?,
            &item("quit", "Quit Speechify")?,
        ],
    )?;
    #[cfg(target_os = "macos")]
    {
        let update = item("update", "Check for Updates…")?;
        menu.insert(&update, 7)?;
        crate::updates::watch(app, update);
    }
    let tray = TrayIconBuilder::with_id("main")
        .tooltip("Speechify")
        .menu(&menu)
        .show_menu_on_left_click(true);
    #[cfg(target_os = "macos")]
    let tray = tray
        .icon(tauri::image::Image::from_bytes(include_bytes!(
            "../../icons/tray-template.png"
        ))?)
        .icon_as_template(true);
    #[cfg(not(target_os = "macos"))]
    let tray = match app.default_window_icon() {
        Some(icon) => tray.icon(icon.clone()),
        None => tray,
    };
    tray.on_menu_event(|app, event| {
        let shared = app.state::<Arc<Shared>>();
        match event.id().as_ref() {
            "open" => show_main(app, "home"),
            "settings" | "update" => show_main(app, "settings"),
            "toggle" => shared.send(WorkerMessage::Input(Event::BarClick)),
            "paste" => {
                shared.send(WorkerMessage::Input(Event::Down(Bind::PasteLast)));
                shared.send(WorkerMessage::Input(Event::Released));
            }
            "copy" => {
                shared.send(WorkerMessage::Input(Event::Down(Bind::CopyLast)));
                shared.send(WorkerMessage::Input(Event::Released));
            }
            "quit" => shared.quit(app),
            _ => {}
        }
    })
    .build(app)?;
    Ok(())
}
