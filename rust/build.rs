fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        // Icon resource 1 is also the tray icon.
        res.set_icon_with_id("icons/icon.ico", "1");
        res.set("ProductName", "SiR RGB Commander");
        res.set("FileDescription", "SiR RGB Commander");
        res.set("CompanyName", "SiR_KaMiKaZeE");
        if let Err(e) = res.compile() { println!("cargo:warning=Unable to embed Windows resources: {e}"); }
    }
}
