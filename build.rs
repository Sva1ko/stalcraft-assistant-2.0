fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/stalcraft.ico");
        res.set("FileDescription", "STALCRAFT Assistant RU — Reborn");
        res.set("ProductName", "STALCRAFT Assistant RU");
        res.set("ProductVersion", "2.0.0");
        res.compile().expect("Windows resource compilation failed");
    }
}
