//! Give the Windows `qs-trainer.exe` its icon and version details.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/icon.ico")
        .set("ProductName", "QS Trainer")
        .set(
            "FileDescription",
            "QS Trainer: QUICKSURFACE training course",
        )
        .set(
            "LegalCopyright",
            "MIT licence. Unofficial; not affiliated with QUICKSURFACE.",
        );
    if let Err(e) = res.compile() {
        // A missing resource compiler only costs the icon, not the build.
        println!("cargo:warning=could not embed the Windows icon: {e}");
    }
}
