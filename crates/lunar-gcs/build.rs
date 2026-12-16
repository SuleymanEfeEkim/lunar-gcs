//! Build script for `lunar-gcs`: detects pre-generated app icons and embeds
//! the Windows executable icon when `assets/icon.ico` is present.

use std::path::Path;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(lunar_has_icon)");
    println!("cargo::rerun-if-changed=assets/icon-256.png");
    println!("cargo::rerun-if-changed=assets/icon.ico");

    if Path::new("assets/icon-256.png").exists() {
        println!("cargo::rustc-cfg=lunar_has_icon");
    }

    #[cfg(target_os = "windows")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && Path::new("assets/icon.ico").exists()
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        if let Err(err) = res.compile() {
            println!("cargo::warning=Failed to embed Windows executable icon: {err}");
        }
    }
}
