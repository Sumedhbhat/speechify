#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

fn main() {
    if let Some(app) = speechify_desktop::launch(std::env::args().collect(), speechify_desktop::context()) {
        speechify_desktop::run(app);
    }
}
