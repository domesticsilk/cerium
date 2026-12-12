fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/cerium.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").expect("Cargo sets CARGO_PKG_VERSION");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("packaging/windows/cerium.ico");
    resource.set("ProductName", "Cerium");
    resource.set("FileDescription", "Cerium media player");
    resource.set("CompanyName", "Cerium");
    resource.set("LegalCopyright", "GPL-3.0-or-later");
    resource.set("OriginalFilename", "cerium.exe");
    resource.set("FileVersion", &format!("{version}.0"));
    resource.set("ProductVersion", &version);
    if let Err(error) = resource.compile() {
        panic!("Windows resource compilation failed: {error}");
    }
}
