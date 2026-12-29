//! Gives the Windows executable its icon and product name.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=../../packaging/icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("../../packaging/icons/icon.ico")
            .set("ProductName", "Inkling")
            .set("FileDescription", "Inkling");
        if let Err(err) = resource.compile() {
            panic!("could not embed the Windows resources: {err}");
        }
    }
}
