// Compile scanner-generated, pinned interface tables only. All runtime calls use Rust.
use std::{env, path::PathBuf, process::Command};
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let cc = env::var_os("CC").unwrap_or_else(|| "cc".into());
    let ar = env::var_os("AR").unwrap_or_else(|| "ar".into());
    let flags = env::var("GLYPHFALL_WAYLAND_CFLAGS").unwrap_or_default();
    let mut objects = Vec::new();
    for name in ["viewporter", "wlr-layer-shell-unstable-v1", "xdg-shell"] {
        let source = format!("bindings/{name}.c");
        let dest = out.join(format!("{name}.o"));
        println!("cargo:rerun-if-changed={source}");
        let status = Command::new(&cc)
            .args(["-c", "-fPIC"])
            .args(flags.split_ascii_whitespace())
            .arg(source)
            .arg("-o")
            .arg(&dest)
            .status()
            .expect("compile protocol metadata");
        assert!(status.success(), "Wayland development headers are required");
        objects.push(dest);
    }
    let status = Command::new(ar)
        .args(["crs"])
        .arg(out.join("libglyphfall_wl_proto.a"))
        .args(objects)
        .status()
        .expect("archive Wayland bindings");
    assert!(status.success());
    println!("cargo:rerun-if-env-changed=GLYPHFALL_WAYLAND_CFLAGS");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=glyphfall_wl_proto");
}
