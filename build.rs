use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=TINY_NOTCH_EXE");
    println!("cargo:rerun-if-env-changed=TONY_NOTCH_EXE");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    // Accept the pre-rename env name too.
    if std::env::var_os("TINY_NOTCH_EXE").is_none() {
        if let Some(old) = std::env::var_os("TONY_NOTCH_EXE") {
            println!(
                "cargo:rustc-env=TINY_NOTCH_EXE={}",
                PathBuf::from(old).display()
            );
        }
    }
    if std::env::var_os("TINY_NOTCH_EXE").is_none() && std::env::var_os("TONY_NOTCH_EXE").is_none()
    {
        // Placeholder so `cargo check` works before the app is built;
        // the real build sets TINY_NOTCH_EXE to the release exe.
        let placeholder =
            Path::new(&std::env::var("OUT_DIR").unwrap()).join("tiny-notch-placeholder.bin");
        let _ = std::fs::write(&placeholder, b"");
        println!("cargo:rustc-env=TINY_NOTCH_EXE={}", placeholder.display());
    }
    embed_windows_icon();
    stub_libgcc();
}

/// On windows-gnu, rustc passes `-lgcc_eh -lgcc` to the linker.
/// llvm-mingw ships both (libgcc.a empty, libgcc_eh.a carrying
/// the unwind symbols) under <root>/x86_64-w64-mingw32/lib,
/// but on clean CI machines lld does not search that directory
/// and fails with "unable to find library -lgcc". Locate the
/// real archives next to the toolchain on PATH and add their
/// directory to the link search path. Only if they truly are
/// absent, fall back to empty stub archives (plus libunwind)
/// so the flags still resolve.
fn stub_libgcc() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.ends_with("windows-gnu") {
        return;
    }
    if let Ok(paths) = std::env::var("PATH") {
        for dir in std::env::split_paths(&paths) {
            for cand in [
                dir.join("..").join("x86_64-w64-mingw32").join("lib"),
                dir.join("..").join("lib"),
            ] {
                if cand.join("libgcc_eh.a").exists() && cand.join("libgcc.a").exists() {
                    println!("cargo:rustc-link-search=native={}", cand.display());
                    return;
                }
            }
        }
    }
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    // A valid empty ar archive is just the magic header.
    for name in ["libgcc.a", "libgcc_eh.a"] {
        let _ = std::fs::write(out_dir.join(name), b"!<arch>\n");
    }
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=unwind");
}

/// Embed assets/icon.ico (+ version info) into both binaries
/// (tiny-notch.exe and tiny-notch-setup.exe) so Explorer, the
/// taskbar, shortcuts and Settings > Apps all show the app icon.
/// Uses windres (llvm-mingw / MinGW). If windres is unavailable
/// (e.g. a plain MSVC toolchain) the build still succeeds and
/// simply ships without an embedded icon.
fn embed_windows_icon() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") {
        return;
    }
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico = manifest.join("assets").join("icon.ico");
    if !ico.exists() {
        println!("cargo:warning=assets/icon.ico missing; building without exe icon");
        return;
    }
    let Some(windres) = find_windres(&manifest) else {
        println!("cargo:warning=windres not found; building without exe icon");
        return;
    };
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".into());
    let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let (a, b, c) = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    );
    let ico_rc = ico.to_string_lossy().replace('\\', "/");
    let rc = format!(
        "1 ICON \"{ico_rc}\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {a},{b},{c},0\n\
         PRODUCTVERSION {a},{b},{c},0\n\
         BEGIN\n\
         \x20 BLOCK \"StringFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   BLOCK \"040904B0\"\n\
         \x20   BEGIN\n\
         \x20     VALUE \"CompanyName\", \"Mohamed Fetoh Ragab\"\n\
         \x20     VALUE \"FileDescription\", \"Tiny Notch\"\n\
         \x20     VALUE \"FileVersion\", \"{version}\"\n\
         \x20     VALUE \"InternalName\", \"tiny-notch\"\n\
         \x20     VALUE \"LegalCopyright\", \"Copyright (c) Mohamed Fetoh Ragab\"\n\
         \x20     VALUE \"OriginalFilename\", \"tiny-notch.exe\"\n\
         \x20     VALUE \"ProductName\", \"Tiny Notch\"\n\
         \x20     VALUE \"ProductVersion\", \"{version}\"\n\
         \x20   END\n\
         \x20 END\n\
         \x20 BLOCK \"VarFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   VALUE \"Translation\", 0x409, 1200\n\
         \x20 END\n\
         END\n"
    );
    let rc_path = out_dir.join("tiny-notch.rc");
    let obj_path = out_dir.join("tiny-notch-res.o");
    if std::fs::write(&rc_path, rc).is_err() {
        return;
    }
    let status = std::process::Command::new(&windres)
        .arg(&rc_path)
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&obj_path)
        .status();
    match status {
        Ok(s) if s.success() && obj_path.exists() => {
            println!("cargo:rustc-link-arg={}", obj_path.display());
        }
        _ => println!("cargo:warning=windres failed; building without exe icon"),
    }
}

fn find_windres(manifest: &Path) -> Option<PathBuf> {
    if let Ok(p) = std::env::var("WINDRES") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    for name in [
        "x86_64-w64-mingw32-windres",
        "x86_64-w64-mingw32-windres.exe",
        "llvm-windres",
        "llvm-windres.exe",
        "windres",
        "windres.exe",
    ] {
        if let Ok(paths) = std::env::var("PATH") {
            for dir in std::env::split_paths(&paths) {
                let cand = dir.join(name);
                if cand.exists() {
                    return Some(cand);
                }
            }
        }
    }
    // Local llvm-mingw layout used for cross-building from Linux:
    // <workspace>/.llvm-mingw/bin next to projects/tiny-notch.
    let cand = manifest
        .join("..")
        .join("..")
        .join(".llvm-mingw")
        .join("bin")
        .join("x86_64-w64-mingw32-windres");
    if cand.exists() {
        return Some(cand);
    }
    None
}
