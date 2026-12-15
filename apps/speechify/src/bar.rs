use speechify_core::Event;
use tauri::{AppHandle, LogicalPosition, Manager, WebviewWindow};

pub const BAR: &str = "bar";

const BOTTOM_MARGIN: f64 = 72.0;

pub fn follow(app: &AppHandle, event: &Event) {
    let Some(bar) = app.get_webview_window(BAR) else { return };
    match event {
        Event::Heard(_) if !bar.is_visible().unwrap_or(false) => show(&bar),
        Event::Finished(_) | Event::Cancelled | Event::Failed(_) => {
            let _ = bar.hide();
        }
        _ => {}
    }
}

fn show(bar: &WebviewWindow) {
    if let Some(position) = bottom_centre(bar) {
        let _ = bar.set_position(position);
    }
    let _ = bar.set_ignore_cursor_events(true);
    let _ = bar.show();
}

fn bottom_centre(bar: &WebviewWindow) -> Option<LogicalPosition<f64>> {
    let monitor = bar
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| bar.primary_monitor().ok().flatten())?;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let size = bar.outer_size().ok()?.to_logical::<f64>(scale);
    let origin = area.position.to_logical::<f64>(scale);
    let extent = area.size.to_logical::<f64>(scale);
    Some(LogicalPosition::new(
        origin.x + (extent.width - size.width) / 2.0,
        origin.y + extent.height - size.height - BOTTOM_MARGIN,
    ))
}
