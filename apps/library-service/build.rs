use std::path::PathBuf;
use std::process::Command;

/// Tesseract is C++, and Windows has no runtime for it. The linker takes the first library it finds
/// by a name, so the compiler's static one goes into a folder ahead of the compiler's own, which
/// holds it as a DLL too.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.ends_with("windows-gnu") {
        return;
    }
    let ours = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo names a folder"));
    for name in ["libstdc++.a", "libwinpthread.a"] {
        let asked = Command::new("g++")
            .arg(format!("-print-file-name={name}"))
            .output()
            .expect("g++ is on the PATH");
        let found = String::from_utf8_lossy(&asked.stdout).trim().to_string();
        std::fs::copy(&found, ours.join(name)).expect("g++ has its libraries");
    }
    println!("cargo:rustc-link-search=native={}", ours.display());
    println!("cargo:rustc-link-arg-bins=-static");
}
