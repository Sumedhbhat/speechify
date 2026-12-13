fn main() {
    if std::env::var_os("DEP_SPEECHIFY_CORE_RUNTIME_DIR").is_some()
        && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux")
    {
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../lib/Speechify:$ORIGIN");
    }
    tauri_build::build()
}
