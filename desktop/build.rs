fn main() {
    // The SDK provides the import library. The driver provides the DLL, which
    // may be absent on a CPU-only Windows machine.
    if cfg!(feature = "vulkan") && std::env::var("TARGET").is_ok_and(|target| target.ends_with("windows-msvc")) {
        println!("cargo:rerun-if-env-changed=VULKAN_SDK");
        let sdk = std::env::var("VULKAN_SDK").expect("install the Vulkan SDK to enable Vulkan");
        println!("cargo:rustc-link-search=native={sdk}/Lib");
        println!("cargo:rustc-link-arg=/DELAYLOAD:vulkan-1.dll");
        println!("cargo:rustc-link-lib=delayimp");
    }
    tauri_build::build()
}
