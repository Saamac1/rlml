//! The feature `window` on macOS: where the program finds
//! `SDL3.framework`, both when it is linked and when it runs. The folder
//! is `SDL3_FRAMEWORK_DIR`, or `third_party` at the root of this
//! workspace (`crates/rlml-sdl/fetch-sdl.sh`).

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=SDL3_FRAMEWORK_DIR");
    if std::env::var_os("CARGO_FEATURE_WINDOW").is_none()
        || std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
    {
        return;
    }
    let dir = std::env::var_os("SDL3_FRAMEWORK_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party"));
    println!(
        "cargo:rerun-if-changed={}",
        dir.join("SDL3.framework").display()
    );
    if !dir.join("SDL3.framework").exists() {
        println!("cargo:warning=no SDL3.framework: run crates/rlml-sdl/fetch-sdl.sh");
        return;
    }
    let dir = dir.canonicalize().unwrap_or(dir);
    println!("cargo:rustc-link-search=framework={}", dir.display());
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
}
