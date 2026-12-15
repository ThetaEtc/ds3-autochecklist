// Puts the icon and the version details (name, version, author) into the exe,
// shown by Explorer, the taskbar and Task Manager.
fn main() {
    println!("cargo:rerun-if-changed=data/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("data/icon.ico")
            .set("FileDescription", "Dark Souls 3 AutoChecklist")
            .set("ProductName", "Dark Souls 3 AutoChecklist")
            .set("LegalCopyright", "MIT License, ThetaEtc");
        res.compile().expect("cannot embed the icon and version details");
    }
}
