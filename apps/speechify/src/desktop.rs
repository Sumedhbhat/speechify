use speechify_app::show_window;
use tauri::menu::{Menu, MenuItem};
use tauri::plugin::TauriPlugin;
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Result, Webview, Wry};

const SHOW: &str = "show";
const QUIT: &str = "quit";
const BAR: &str = "bar";

pub fn plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("desktop")
        .setup(|app, _| install_tray(app))
        .on_webview_ready(|webview| {
            if webview.label() == BAR {
                keep_focus_off(&webview);
            }
        })
        .build()
}

fn install_tray(app: &AppHandle) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, SHOW, "Show Speechify", true, None::<&str>)?,
            &MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?,
        ],
    )?;
    with_icon(app, TrayIconBuilder::new())?
        .tooltip("Speechify")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            SHOW => show_window(app),
            QUIT => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

fn keep_focus_off(bar: &Webview) {
    #[cfg(target_os = "linux")]
    if let Ok(window) = bar.window().gtk_window() {
        use gtk::prelude::GtkWindowExt;
        window.set_focus_on_map(false);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = bar;
}

#[cfg(target_os = "macos")]
fn with_icon(_: &AppHandle, builder: TrayIconBuilder<Wry>) -> Result<TrayIconBuilder<Wry>> {
    const TEMPLATE: &[u8] = include_bytes!("../icons/tray-template.png");
    Ok(builder.icon_templated(tauri::image::Image::from_bytes(TEMPLATE)?))
}

#[cfg(not(target_os = "macos"))]
fn with_icon(app: &AppHandle, builder: TrayIconBuilder<Wry>) -> Result<TrayIconBuilder<Wry>> {
    Ok(match app.default_window_icon() {
        Some(icon) => builder.icon(icon.clone()),
        None => builder,
    })
}
