fn main() {
    slint_build::compile("ui/app.slint").expect("ui/app.slint");
    // Inside the program, for when it is opened without the app around it:
    // macOS only asks for a permission that says what it is for.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let folder = std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo");
        println!("cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{folder}/packaging/Info.plist");
        println!("cargo:rerun-if-changed=packaging/Info.plist");
    }
}
