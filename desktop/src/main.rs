#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

fn main() {
    // The Windows installer delay-loads Vulkan. Limit both the device probe
    // and the app to CPU before starting any threads if the driver is absent.
    #[cfg(all(target_os = "windows", feature = "vulkan"))]
    if !std::env::var_os("SystemRoot")
        .is_some_and(|root| std::path::Path::new(&root).join("System32/vulkan-1.dll").is_file())
    {
        std::env::set_var("TRANSCRIBE_BACKENDS", "cpu");
    }
    if let Some(app) = speechify_desktop::launch(std::env::args().collect(), speechify_desktop::context()) {
        speechify_desktop::run(app);
    }
}
