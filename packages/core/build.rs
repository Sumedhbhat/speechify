use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    if env::var_os("CARGO_FEATURE_CPU_VARIANTS").is_some() {
        bundle_backends();
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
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

// Give the bundler a stable path, independent of Cargo's hashed build directories.
fn bundle_backends() {
    let backend = if cfg!(feature = "vulkan") { "vulkan" } else { "cpu" };
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../.build/speech")
        .join(backend);
    fs::create_dir_all(&out).unwrap();
    let mut files = std::collections::BTreeSet::new();
    for key in ["DEP_TRANSCRIBE_CPP_RUNTIME_DIR", "DEP_TRANSCRIBE_CPP_MODULE_DIR"] {
        let dir = env::var_os(key).unwrap_or_else(|| panic!("missing {key} for dynamic backends"));
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if name.ends_with(".dll") || name.ends_with(".so") || name.contains(".so.") || name.ends_with(".dylib") {
                files.insert(path);
            }
        }
    }
    assert!(!files.is_empty(), "no speech libraries to package");
    for path in files {
        fs::copy(&path, out.join(path.file_name().unwrap())).unwrap();
    }
    println!("cargo::metadata=runtime_dir={}", out.display());
}
