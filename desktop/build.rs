fn main() {
    if std::env::var_os("CARGO_FEATURE_E2E").is_some() {
        let config = r#"{"identifier":"org.sumedhbhat.speechify.e2e"}"#;
        std::env::set_var("TAURI_CONFIG", config);
        println!("cargo:rustc-env=TAURI_CONFIG={config}");
    }
    tauri_build::build()
}
