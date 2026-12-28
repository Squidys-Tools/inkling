//! ONNX Runtime's `CoreML` objects call `__isPlatformVersionAtLeast`, which is in
//! clang's runtime library. rustc does not link that library, so a macOS build
//! fails without this.

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let clang = Command::new("clang")
        .arg("-print-resource-dir")
        .output()
        .expect("clang, which the Xcode command line tools provide");
    let resources = String::from_utf8(clang.stdout).expect("clang prints a UTF-8 path");
    println!("cargo:rustc-link-search={}/lib/darwin", resources.trim());
    println!("cargo:rustc-link-lib=clang_rt.osx");
}
