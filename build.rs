use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app_icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_path = manifest_dir.join("app_icon.ico");
    if !ico_path.exists() {
        return;
    }

    let rc_path = out_dir.join("app_icon.rc");
    let res_path = out_dir.join("app_icon.o");
    let ico_escaped = ico_path.to_string_lossy().replace('\\', "/");
    fs::write(&rc_path, format!("1 ICON \"{ico_escaped}\"\n")).unwrap();

    let status = Command::new("llvm-windres")
        .args([
            rc_path.to_str().unwrap(),
            "-O",
            "coff",
            "-o",
            res_path.to_str().unwrap(),
        ])
        .status()
        .or_else(|_| {
            Command::new("windres")
                .args([
                    rc_path.to_str().unwrap(),
                    "-O",
                    "coff",
                    "-o",
                    res_path.to_str().unwrap(),
                ])
                .status()
        });

    if let Ok(st) = status {
        if st.success() && res_path.exists() {
            println!("cargo:rustc-link-arg={}", res_path.display());
        }
    }
}
