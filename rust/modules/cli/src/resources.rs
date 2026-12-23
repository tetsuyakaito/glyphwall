// SPDX-License-Identifier: GPL-3.0-or-later
use super::{CliError,Platform};
use std::path::{Path,PathBuf};
use std::ffi::OsString;
/// Shared testable semantics of src/resources.cpp. On Linux a relocated install is
/// recognized only if the executable lives in bin and its sibling shader exists.
pub fn locate(
    platform:Platform, custom:Option<OsString>, executable:impl FnOnce()->std::io::Result<PathBuf>,
    fallback:&Path, exists:impl FnOnce(&Path)->bool
)->Result<PathBuf,CliError>{
    if let Some(p)=custom {return Ok(p.into());}
    let exe=executable();
    if platform==Platform::Windows {
        let p=exe.map_err(|_|CliError::Runtime("Cannot locate executable".into()))?;
        return Ok(p.parent().unwrap_or(Path::new("")).to_owned())
    }
    if let Ok(p)=exe {
        if let Some(dir)=p.parent() {
            if dir.file_name()==Some("bin".as_ref()) {
                if let Some(root)=dir.parent(){if exists(&root.join("shaders/ascii/analyze.comp")){return Ok(root.to_owned());}}
            }
        }
    }
    Ok(fallback.into())
}
pub fn resource_root(default_root:&Path)->Result<PathBuf,CliError>{
    locate(Platform::native(),std::env::var_os("GLYPHFALL_ROOT"),std::env::current_exe,default_root,Path::exists)
}
