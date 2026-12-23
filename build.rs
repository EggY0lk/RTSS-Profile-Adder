use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));

    let rc = find_rc().expect("rc.exe (Windows SDK) is required to embed the requireAdministrator manifest");

    let rc_file = manifest_dir.join("resources").join("app.rc");
    let res_file = out_dir.join("app.res");

    let status = std::process::Command::new(&rc)
        .arg("/r")
        .arg(format!("/fo{}", res_file.display()))
        .arg(&rc_file)
        .status()
        .expect("failed to launch rc.exe");

    if !status.success() {
        panic!("rc.exe failed to compile resources/app.rc");
    }

    // Embed the requireAdministrator manifest into the binary target.
    // Test binaries also receive the manifest, but .cargo/config.toml sets
    // __COMPAT_LAYER=RunAsInvoker so Windows ignores the elevation requirement
    // when cargo spawns them. The shipped exe elevates correctly on launch.
    println!("cargo:rustc-link-arg={}", res_file.display());
    println!("cargo:rerun-if-changed=resources/app.rc");
    println!("cargo:rerun-if-changed=resources/app.manifest");
}

/// Locate the Windows SDK resource compiler. Probes the Windows Kits 10
/// version folders (newest first) and falls back to `rc.exe` on PATH.
fn find_rc() -> Option<PathBuf> {
    if let Ok(entries) = std::fs::read_dir(r"C:\Program Files (x86)\Windows Kits\10\bin") {
        let mut dirs: Vec<_> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .collect();
        dirs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
        for d in dirs {
            for arch in ["x64", "arm64", "x86"] {
                let p = d.path().join(arch).join("rc.exe");
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    Some(PathBuf::from("rc.exe"))
}
