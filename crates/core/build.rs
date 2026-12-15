use std::process::Command;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        link_clang_runtime();
    }
}

fn link_clang_runtime() {
    let output = Command::new("clang")
        .arg("--print-runtime-dir")
        .output()
        .expect("clang is installed on macOS builders");
    let dir = String::from_utf8(output.stdout).expect("clang prints a UTF-8 path");
    println!("cargo:rustc-link-search=native={}", dir.trim());
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}
