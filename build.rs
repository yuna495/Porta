//! Windows resources compiled by GNU windres; no build-time crate dependencies.
use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/icons/porta.ico");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    assert_eq!(
        env::var("CARGO_CFG_TARGET_ARCH").unwrap(),
        "x86_64",
        "Porta targets Windows x64"
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy("assets/icons/porta.ico", out.join("porta.ico"))
        .expect("copy icon to resource build directory");
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = ["MAJOR", "MINOR", "PATCH"].map(|p| {
        env::var(format!("CARGO_PKG_VERSION_{p}"))
            .unwrap()
            .parse::<u16>()
            .expect("VERSIONINFO component must fit u16")
    });
    let numeric = format!("{},{},{},0", numbers[0], numbers[1], numbers[2]);
    let rc = format!(
        r#"
LANGUAGE 9, 1
1 ICON "porta.ico"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0
FILEOS 0x40004L
FILETYPE 1
FILESUBTYPE 0
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "ProductName", "Porta\0"
   VALUE "FileDescription", "Porta - Lightweight Application Launcher\0"
   VALUE "InternalName", "porta\0"
   VALUE "OriginalFilename", "porta.exe\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "ProductVersion", "{version}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#
    );
    fs::write(out.join("porta.rc"), rc).unwrap();
    let compiler = env::var_os("WINDRES").unwrap_or_else(|| "windres".into());
    let status = Command::new(compiler)
        .current_dir(&out)
        .args([
            "--codepage=65001",
            "--input-format=rc",
            "--output-format=coff",
            "--target=pe-x86-64",
            "-i",
            "porta.rc",
            "-o",
            "porta-res.o",
        ])
        .status()
        .expect("GNU windres is required; put it on PATH or set process WINDRES");
    assert!(status.success(), "windres resource compilation failed");
    println!("cargo:rustc-link-arg={}", out.join("porta-res.o").display());
}
