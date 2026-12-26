fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icon.ico");
    // The .exe icon and version details need Microsoft's resource compiler, so only when building on Windows.
    if cfg!(windows) && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new().set_icon("../../packaging/icon.ico").set("ProductName", "Aural Overdrive").set("FileDescription", "Aural Overdrive").compile().expect("resources");
    }
}
