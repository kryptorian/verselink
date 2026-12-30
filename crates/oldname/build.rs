fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon("../../src-tauri/icons/icon.ico");
        res.set("ProductName", "VerseLink");
        res.set("FileDescription", "Opens VerseLink (the app's new name)");
        res.compile().expect("Windows resources");
    }
}
