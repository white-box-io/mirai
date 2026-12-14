//! Puts Mirai's icon and version info into mirai.exe (Explorer, taskbar, Start menu).

fn main() {
    println!("cargo:rerun-if-changed=../../assets/logo/mirai.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../assets/logo/mirai.ico");
        resource.set("ProductName", "Mirai");
        resource.set("FileDescription", "Mirai");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=no icon embedded: {error}");
        }
    }
}
