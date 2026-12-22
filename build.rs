//! Gives the Windows program its icon and version details.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/icon.ico")
            .set("ProductName", "Overgrown Cursor")
            .set("FileDescription", "Overgrown Cursor")
            .set("LegalCopyright", "MIT License, GredesCerber");
        // Only the icon would be missing, so a machine without the resource compiler can
        // still build.
        if let Err(error) = resource.compile() {
            println!("cargo:warning=no program icon: {error}");
        }
    }
}
