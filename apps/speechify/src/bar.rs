use tauri::{AppHandle, Manager, PhysicalPosition, Runtime, WebviewWindow};

pub const BAR: &str = "bar";

const BOTTOM_MARGIN: f64 = 72.0;

pub fn set_visible<R: Runtime>(app: &AppHandle<R>, wanted: bool) {
    let allowed = app
        .try_state::<speechify_core::Library>()
        .is_none_or(|library| library.settings().bar);
    let visible = wanted && allowed;
    let handle = app.clone();
    let change = move || match handle.get_webview_window(BAR) {
        Some(bar) if visible => show(&handle, &bar),
        Some(bar) => {
            let _ = bar.hide();
        }
        None => {}
    };
    if let Err(error) = app.run_on_main_thread(change) {
        eprintln!("speechify: could not change the bar: {error}");
    }
}

fn show<R: Runtime>(app: &AppHandle<R>, bar: &WebviewWindow<R>) {
    let position = bottom_centre(app, bar);
    if let Some(position) = position {
        let _ = bar.set_position(position);
    }
    let _ = bar.show();
    let _ = bar.set_ignore_cursor_events(true);
    #[cfg(windows)]
    if let Some(position) = position {
        let _ = bar.set_position(position);
    }
}

fn bottom_centre<R: Runtime>(app: &AppHandle<R>, bar: &WebviewWindow<R>) -> Option<PhysicalPosition<i32>> {
    let under_cursor = bar
        .cursor_position()
        .ok()
        .and_then(|cursor| bar.monitor_from_point(cursor.x, cursor.y).ok().flatten());
    let monitor = under_cursor.or_else(|| bar.primary_monitor().ok().flatten())?;
    let (width, height) = configured_size(app)?;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let left = f64::from(area.position.x) + (f64::from(area.size.width) - width * scale) / 2.0;
    let top = f64::from(area.position.y) + f64::from(area.size.height) - (height + BOTTOM_MARGIN) * scale;
    Some(PhysicalPosition::new(left.round() as i32, top.round() as i32))
}

fn configured_size<R: Runtime>(app: &AppHandle<R>) -> Option<(f64, f64)> {
    let windows = &app.config().app.windows;
    let bar = windows.iter().find(|window| window.label == BAR)?;
    Some((bar.width, bar.height))
}
