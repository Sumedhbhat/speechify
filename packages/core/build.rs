fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // ggml's Metal availability checks need __isPlatformVersionAtLeast.
        // rustc links with -nodefaultlibs, so Clang does not add it for us.
        let clang = std::process::Command::new("xcrun")
            .args(["clang", "-print-resource-dir"])
            .output()
            .expect("install the Xcode command line tools");
        assert!(clang.status.success(), "could not locate the Clang runtime");
        let resources = String::from_utf8(clang.stdout).expect("Clang resource directory");
        println!("cargo:rustc-link-search=native={}/lib/darwin", resources.trim());
        println!("cargo:rustc-link-lib=static:-bundle=clang_rt.osx");
    }
}
