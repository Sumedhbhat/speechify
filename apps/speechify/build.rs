const COMMANDS: &[&str] = &[
    "replay",
    "history",
    "settings",
    "set_settings",
    "vocabulary",
    "set_vocabulary",
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).expect("the Tauri build failed");
}
