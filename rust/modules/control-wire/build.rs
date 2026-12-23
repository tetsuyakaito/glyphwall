// SPDX-License-Identifier: GPL-3.0-or-later
use std::{env, path::PathBuf, process::Command};
fn tool(name: &str, fallback: &str) -> std::ffi::OsString {
    let target = "x86_64_pc_windows_gnu";
    let key = format!("{name}_{target}");
    println!("cargo:rerun-if-env-changed={key}");
    println!("cargo:rerun-if-env-changed={name}");
    env::var_os(key).or_else(|| env::var_os(name)).unwrap_or_else(|| fallback.into())
}
fn main() {
    println!("cargo:rerun-if-changed=cpp/TestHomeTag.cpp");
    if env::var_os("CARGO_FEATURE_WINDOWS_TEST_HOME").is_none()
        || env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" { return; }
    assert_eq!(env::var("TARGET").unwrap(), "x86_64-pc-windows-gnu",
               "private test scope requires the matching Windows x64 GNU C++ standard library");
    let cross = !env::var("HOST").unwrap().contains("windows");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let obj = out.join("test_home_tag.o");
    let cxx = tool("CXX", if cross { "x86_64-w64-mingw32-g++" } else { "g++" });
    let ar = tool("AR", if cross { "x86_64-w64-mingw32-ar" } else { "ar" });
    assert!(Command::new(cxx).args(["-std=c++17", "-O2", "-c", "cpp/TestHomeTag.cpp", "-o"])
            .arg(&obj).status().expect("run target C++ compiler").success());
    assert!(Command::new(ar).arg("crs").arg(out.join("libgf_test_home_tag.a")).arg(obj)
            .status().expect("run target ar").success());
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=gf_test_home_tag");
    println!("cargo:rustc-link-lib=dylib=stdc++");
}
