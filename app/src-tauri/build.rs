use std::path::Path;

/// `bundle.externalBin` in `tauri.conf.json`, relative to this crate.
const SIDECAR: &str = "../../target/sidecar/relay-cli";

fn main() {
    stub_missing_sidecar();
    tauri_build::build();
}

/// tauri-build refuses to build when the sidecar is missing, but the real CLI only exists after
/// `scripts/bundle-cli.sh` (the `beforeBundleCommand`). Plain cargo builds, tests and clippy get an
/// empty, non-executable stub instead, which the app reports as "not part of this build".
fn stub_missing_sidecar() {
    let target = std::env::var("TARGET").expect("cargo sets TARGET for build scripts");
    let extension = if target.contains("windows") {
        ".exe"
    } else {
        ""
    };
    let path = format!("{SIDECAR}-{target}{extension}");
    let path = Path::new(&path);
    if path.exists() {
        return;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("create target/sidecar");
    }
    std::fs::write(path, b"").expect("write the sidecar stub");
}
