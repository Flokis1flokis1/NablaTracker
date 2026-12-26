//! Embeds the icon in the Windows executable. windres does not accept spaces in the path (the game folder
//! may have them), so it runs inside OUT_DIR using relative names.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    let var = |k: &str| env::var(k).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" || var("CARGO_CFG_TARGET_ENV") != "gnu" {
        return;
    }
    let out = PathBuf::from(var("OUT_DIR"));
    fs::copy("assets/icon.ico", out.join("icon.ico")).unwrap();
    fs::write(out.join("icon.rc"), "1 ICON \"icon.ico\"\n").unwrap();
    let ok = Command::new("windres")
        .args(["icon.rc", "-O", "coff", "-o", "icon.o"])
        .current_dir(&out)
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        println!("cargo:rustc-link-arg-bins={}", out.join("icon.o").display());
    } else {
        println!("cargo:warning=windres not available: executable without an icon");
    }
}
