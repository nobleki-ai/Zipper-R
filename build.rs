//! On Windows, puts the icon and the version into the .exe so Explorer, the taskbar and the
//! installer show the Zipper-R icon. (assets/zipper-r.ico is made by scripts/make-assets.)

fn main() {
    println!("cargo:rerun-if-changed=assets/zipper-r.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/zipper-r.ico");
        res.set("ProductName", "Zipper-R");
        res.set("FileDescription", "Zipper-R archive manager");
        res.set("OriginalFilename", "zipper-r.exe");
        res.set("LegalCopyright", "MIT licence");
        if let Err(e) = res.compile() {
            // A missing resource compiler must not stop the build: the program just gets no file icon.
            println!("cargo:warning=could not add the Windows icon: {e}");
        }
    }
}
