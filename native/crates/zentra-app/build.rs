//! The program's icon and version, compiled by the Windows SDK's `rc.exe`, the fill sounds and the
//! indicators' pictures.
//! Without an SDK or the sound files the build still works, only without them.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The fill sounds may not be redistributed: they lie only on the owner's computer, outside git,
/// and `ZENTRA_PUBLIC` leaves them out of a build that others get.
fn sounds() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sounds");
    println!("cargo:rerun-if-env-changed=ZENTRA_PUBLIC");
    println!("cargo:rerun-if-changed={}", dir.display());
    let public = std::env::var_os("ZENTRA_PUBLIC").is_some();
    let clip = |id: &str| {
        let file = dir.join(format!("{id}.mp3"));
        let bytes = if !public && file.is_file() { format!("include_bytes!({file:?})") } else { "&[]".into() };
        format!("(\"{id}\", {bytes}),\n")
    };
    let list: String = ["order-filled", "level-up", "orb", "aura", "punch", "charm", "wobble", "knockout", "ka-ching"].into_iter().map(clip).collect();
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("clips.rs");
    std::fs::write(out, format!("[\n{list}]")).expect("OUT_DIR can be written");
}

/// The pictures on the indicators' cards, `<id>-dark.png` and `<id>-light.png`. Those of this
/// computer's own indicators lie with them, and a public build leaves them out too.
fn pictures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut dirs = vec![root.join("assets/indicators")];
    let local = root.join("../zentra-indicators/src/local/pictures");
    if std::env::var_os("ZENTRA_PUBLIC").is_none() && local.is_dir() {
        dirs.push(local);
    }
    let mut list = String::new();
    for dir in dirs {
        println!("cargo:rerun-if-changed={}", dir.display());
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().filter_map(|e| Some(e.ok()?.path())).collect();
        files.sort();
        for file in files.iter().filter(|f| f.extension().is_some_and(|e| e == "png")) {
            let name = file.file_stem().unwrap_or_default().to_string_lossy();
            list += &format!("({name:?}, include_bytes!({file:?})),\n");
        }
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("pictures.rs");
    std::fs::write(out, format!("&[\n{list}]")).expect("OUT_DIR can be written");
}

fn main() {
    sounds();
    pictures();
    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", icon.display());
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    if let Err(why) = resource(&icon) {
        println!("cargo:warning=no icon or version resource: {why}");
    }
}

/// The newest `rc.exe` of an installed Windows 10/11 SDK.
fn find_rc() -> Option<PathBuf> {
    let bin = PathBuf::from(std::env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
    let host = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    std::fs::read_dir(bin)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path().join(host).join("rc.exe")))
        .filter(|rc| rc.is_file())
        .max()
}

fn resource(icon: &Path) -> Result<(), String> {
    let rc = find_rc().ok_or("rc.exe of the Windows SDK was not found")?;
    let out = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("no OUT_DIR")?);
    let version = env!("CARGO_PKG_VERSION");
    let numbers = format!("{},{},{},0", env!("CARGO_PKG_VERSION_MAJOR"), env!("CARGO_PKG_VERSION_MINOR"), env!("CARGO_PKG_VERSION_PATCH"));
    let icon = icon.display().to_string().replace('\\', "/");
    let values: String = [
        ("FileDescription", "Zentra"),
        ("ProductName", "Zentra"),
        ("FileVersion", version),
        ("ProductVersion", version),
        ("OriginalFilename", "zentra-native.exe"),
    ]
    .iter()
    .map(|(k, v)| format!("      VALUE \"{k}\", \"{v}\"\n"))
    .collect();
    let script = format!(
        "1 ICON \"{icon}\"\n1 VERSIONINFO\nFILEVERSION {numbers}\nPRODUCTVERSION {numbers}\nFILEOS 0x40004L\nFILETYPE 0x1L\nBEGIN\n  BLOCK \"StringFileInfo\"\n  BEGIN\n    BLOCK \"040904b0\"\n    BEGIN\n{values}    END\n  END\n  BLOCK \"VarFileInfo\"\n  BEGIN\n    VALUE \"Translation\", 0x409, 1200\n  END\nEND\n"
    );
    let (source, built) = (out.join("zentra.rc"), out.join("zentra.res"));
    std::fs::write(&source, script).map_err(|e| e.to_string())?;
    let status = Command::new(rc).args(["/nologo", "/fo"]).arg(&built).arg(&source).status().map_err(|e| format!("rc.exe: {e}"))?;
    if !status.success() {
        return Err(format!("rc.exe: {status}"));
    }
    println!("cargo:rustc-link-arg-bins={}", built.display());
    Ok(())
}
