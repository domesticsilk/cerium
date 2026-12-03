fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/cerium.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("packaging/windows/cerium.ico");
    resource.set("ProductName", "Cerium");
    resource.set("FileDescription", "Cerium media player");
    resource.set("CompanyName", "Cerium");
    resource.set("LegalCopyright", "GPL-3.0-or-later");
    resource.set("OriginalFilename", "cerium.exe");
    resource.set("FileVersion", "0.2.0.0");
    resource.set("ProductVersion", "0.2.0");
    if let Err(error) = resource.compile() {
        panic!("Windows resource compilation failed: {error}");
    }
}
