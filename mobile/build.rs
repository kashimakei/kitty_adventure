//! Windows builds: put Kitty's icon (desktop/kitty.ico) and the game's name and version into the
//! .exe, for Explorer, shortcuts, the taskbar and Task Manager. Every other target skips this.
//!
//! Needs a resource compiler: x86_64-w64-mingw32-windres (from mingw-w64) is tried first, then
//! windres and llvm-windres; set RC to use another. Without one the game still builds, just with
//! Windows' plain program icon.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=desktop/kitty.ico");
    println!("cargo:rerun-if-env-changed=RC");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        println!("cargo:warning=no icon in the .exe: it's only added for the -gnu target");
        return;
    }
    let format = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => "pe-x86-64",
        Ok("x86") => "pe-i386",
        _ => {
            println!("cargo:warning=no icon in the .exe: it's only added for x86 and x86-64");
            return;
        }
    };
    let var = |name: &str| env::var(name).unwrap();
    let out_dir = PathBuf::from(var("OUT_DIR"));
    let icon = PathBuf::from(var("CARGO_MANIFEST_DIR")).join("desktop").join("kitty.ico");
    let (major, minor, patch, version) = (
        var("CARGO_PKG_VERSION_MAJOR"),
        var("CARGO_PKG_VERSION_MINOR"),
        var("CARGO_PKG_VERSION_PATCH"),
        var("CARGO_PKG_VERSION"),
    );
    let script = out_dir.join("kitty.rc");
    fs::write(
        &script,
        format!(
            r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Kitty Adventure"
      VALUE "FileVersion", "{version}"
      VALUE "ProductName", "Kitty Adventure: The Treetop Rescue"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "KittyAdventure.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
            icon = icon.display().to_string().replace('\\', "/"),
        ),
    )
    .unwrap();

    let object = out_dir.join("kitty-res.o");
    let tools: Vec<String> = match env::var("RC") {
        Ok(rc) => vec![rc],
        Err(_) => ["x86_64-w64-mingw32-windres", "windres", "llvm-windres"].map(String::from).to_vec(),
    };
    for tool in &tools {
        let status =
            Command::new(tool).arg(format!("--target={format}")).args(["-O", "coff", "-i"]).arg(&script).arg("-o").arg(&object).status();
        match status {
            Ok(status) if status.success() => {
                // Only the game's .exe needs it, not the library's DLL
                println!("cargo:rustc-link-arg-bins={}", object.display());
                return;
            }
            Ok(status) => println!("cargo:warning={tool} failed ({status}) to compile the .exe's icon"),
            Err(_) => {}
        }
    }
    println!("cargo:warning=no icon in the .exe: none of {tools:?} is installed (install mingw-w64, or set RC)");
}
