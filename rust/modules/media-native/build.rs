use std::{env,path::PathBuf,process::Command};
fn override_tool(name:&str,target:&str,fallback:&str)->String{
    let key=format!("{name}_{}",target.replace('-',"_"));
    println!("cargo:rerun-if-env-changed={key}");
    println!("cargo:rerun-if-env-changed={name}");
    env::var(key).or_else(|_|env::var(name)).unwrap_or_else(|_|fallback.into())
}
fn main(){
    println!("cargo:rerun-if-changed=c/ff_abi.c");
    for key in ["GLYPHFALL_FFMPEG_INCLUDE","GLYPHFALL_FFMPEG_LIBDIR"]{
        println!("cargo:rerun-if-env-changed={key}");
    }
    let target=env::var("TARGET").unwrap();
    let host=env::var("HOST").unwrap();
    let win=target.contains("-windows-");
    assert!(!win||target=="x86_64-pc-windows-gnu","Windows build needs the x86_64-pc-windows-gnu Rust target and MinGW-w64");
    let cross_win=win&&!host.contains("-windows-");
    let cc_name=if cross_win{"x86_64-w64-mingw32-gcc"}else if win{"gcc"}else{"cc"};
    let ar_name=if cross_win{"x86_64-w64-mingw32-ar"}else{"ar"};
    let out=PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut cc=Command::new(override_tool("CC",&target,cc_name));
    cc.args(["-O2","-std=c11","-Wall","-Wextra"]);
    if win && env::var_os("CARGO_FEATURE_EXPERIMENTAL_D3D11").is_some() {
        cc.args(["-DGF_D3D11", "-DCOBJMACROS"]);
        println!("cargo:rerun-if-changed=c/bridge.inc");
        println!("cargo:rustc-link-lib=opengl32");
        println!("cargo:rustc-link-lib=d3dcompiler_47");
        println!("cargo:rerun-if-changed=c/d3d11.inc");
    }
    if !win{cc.args(["-D_GNU_SOURCE","-fPIC"]);}
    if let Some(inc)=env::var_os("GLYPHFALL_FFMPEG_INCLUDE"){cc.arg("-I").arg(inc);}
    assert!(cc.args(["-c","c/ff_abi.c","-o"]).arg(out.join("ff_abi.o")).status().unwrap().success());
    let a=override_tool("AR",&target,ar_name);
    assert!(Command::new(a).arg("crs").arg(out.join("libglyphfall_ffabi.a")).arg(out.join("ff_abi.o")).status().unwrap().success());
    println!("cargo:rustc-link-search=native={}",out.display());
    if let Some(lib)=env::var_os("GLYPHFALL_FFMPEG_LIBDIR"){
        println!("cargo:rustc-link-search=native={}",PathBuf::from(lib).display());
    }
    println!("cargo:rustc-link-lib=static=glyphfall_ffabi");
    for lib in ["avformat","avcodec","swscale","avutil"]{println!("cargo:rustc-link-lib=dylib={lib}");}
}
