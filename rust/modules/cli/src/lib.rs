// SPDX-License-Identifier: GPL-3.0-or-later
//! Front-end for the pinned Glyphfall CLI. Supply the real parser, resource-root
//! resolver and one dispatcher from the application. No runtime or test-mode
//! branch is hidden in this library.
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Platform { Linux, Windows }
impl Platform {
    pub fn native() -> Self { if cfg!(windows) { Self::Windows } else { Self::Linux } }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route { Capture, Daemon, Client }
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CliError { Invalid(String), Runtime(String) }
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Output { pub code: i32, pub stdout: String, pub stderr: String }
impl Output {
    pub fn ok(s: impl Into<String>) -> Self { Self { code: 0, stdout:s.into(), stderr:String::new() } }
    pub fn from_error(e: CliError) -> Self {
        let (code,stderr)=match e {
            CliError::Invalid(m)=>(2,format!("glyphfall: {m}. See --help\n")),
            CliError::Runtime(m)=>(1,format!("glyphfall: {m}\n"))
        };
        Self {code,stdout:String::new(),stderr}
    }
}
pub fn help(platform:Platform) -> &'static str {
    match platform {
        Platform::Linux=>include_str!("help-linux.txt"),
        Platform::Windows=>include_str!("help-windows.txt"),
    }
}
/// Mirrors src/main.cpp's precedence: help anywhere (also after --) wins;
/// --version is recognized only as the first argument. Resource lookup happens
/// after successful parsing, including for client commands. The chosen backend
/// is allowed to return its own code/stdout/stderr or propagate a typed error.
pub fn entry<T, R>(
    argv: &[String],
    platform: Platform,
    version: &str,
    parse: impl FnOnce(&[String]) -> Result<T,String>,
    resource_root: impl FnOnce() -> Result<R,CliError>,
    dispatch: impl FnOnce(Route,T,R) -> Result<Output,CliError>,
) -> Output {
    if argv.is_empty() || argv.iter().any(|a| a=="--help") { return Output::ok(help(platform)); }
    if argv[0]=="--version" { return Output::ok(format!("glyphfall {version}\n")); }
    let result=(|| {
        let opt=parse(argv).map_err(CliError::Invalid)?;
        let root=resource_root()?;
        let route=match argv[0].as_str() {"capture"=>Route::Capture, "daemon"=>Route::Daemon, _=>Route::Client};
        dispatch(route,opt,root)
    })();
    result.unwrap_or_else(Output::from_error)
}
/// Build controlArguments() in the same (lexically ordered) key order as
/// nlohmann's std::map object. Keep the C++ set of flags, which is deliberately
/// narrower than the full CLI flag set. This only serializes validated options.
/// The original delegates filesystem absolution, so it does not resolve symlinks,
/// discard '..' or remove interior '.' on Linux.
pub fn control_arguments<'a>(
    command:&str,
    values:impl IntoIterator<Item=(&'a str,&'a str)>,
    paths:&[String],
    absolute:impl Fn(&str)->Result<String,CliError>,
)->Result<Vec<String>,CliError> {
    let mut fields:Vec<_>=values.into_iter().collect();
    fields.sort_unstable_by(|a,b|a.0.cmp(b.0));
    let mut out=vec![command.to_owned()];
    for (k,v) in fields {
        out.push(format!("--{k}"));
        if !matches!(k,"json"|"mono"|"color"|"spaces"|"no-spaces"|"replay") {
            out.push(v.to_owned());
        }
    }
    for p in paths { out.push(absolute(p)?); }
    Ok(out)
}
/// C++ uses std::filesystem::absolute, then generic_u8string. Repeated separators
/// in a Linux path collapse, but trailing slashes and dot segments are preserved.
#[cfg(not(windows))]
pub fn absolute_utf8(path:&str)->Result<String,CliError> {
    if path.is_empty() {
        return Err(CliError::Runtime("filesystem error: cannot make absolute path: Invalid argument []".to_owned()));
    }
    let file=Path::new(path);
    let abs:PathBuf=if file.is_absolute() {file.into()} else {
        std::env::current_dir().map_err(|e|CliError::Runtime(e.to_string()))?.join(file)
    };
    // A valid relative argument can inherit non-UTF-8 bytes from the cwd.
    // Match the C++ JSON wire replacement policy only for control arguments.
    // Native file access and generic resource serialization remain strict.
    generic_utf8(Path::new(abs.to_string_lossy().as_ref()))
}
/// Like gf::utf8(path): string for IPC and diagnostics, without canonicalizing dot components.
#[cfg(not(windows))]
pub fn generic_utf8(path:&Path)->Result<String,CliError>{
    let s=path.to_str().ok_or_else(||CliError::Runtime("Path is not UTF-8".into()))?;
    let mut out=String::with_capacity(s.len());
    let mut slash=false;
    for ch in s.chars() {
        if !(ch=='/' && slash) {out.push(ch);}
        slash=ch=='/';
    }
    Ok(out)
}
#[cfg(windows)]
pub fn absolute_utf8(path:&str)->Result<String,CliError> {
    let abs:PathBuf=std::path::absolute(Path::new(path)).map_err(|e|CliError::Runtime(e.to_string()))?;
    // A valid relative argument can inherit non-UTF-8 bytes from the cwd.
    // Match the C++ JSON wire replacement policy only for control arguments.
    // Native file access and generic resource serialization remain strict.
    generic_utf8(Path::new(abs.to_string_lossy().as_ref()))
}
#[cfg(windows)]
pub fn generic_utf8(path:&Path)->Result<String,CliError>{
    Ok(path.to_str().ok_or_else(||CliError::Runtime("Path is not UTF-8".into()))?.replace('\\',"/"))
}

pub mod resources;
