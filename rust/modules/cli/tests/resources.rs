use std::path::{Path,PathBuf};
use glyphwall_cli::{resources::locate,Platform::*};
#[test]fn roots(){
 for (p,cust,exe,shader,want) in [
 (Linux,None,"/opt/gf/bin/glyphfall",true,"/opt/gf"),
 (Linux,None,"/opt/gf/bin/glyphfall",false,"/src"),
 (Linux,None,"/opt/gf/build/glyphfall",true,"/src"),
 (Linux,Some(""),"/opt/gf/bin/glyphfall",true,""),
 (Windows,None,"/opt/gf/bin/glyphfall",false,"/opt/gf/bin"),
 (Windows,Some("relative"),"/opt/gf/bin/glyphfall",false,"relative")] {
 assert_eq!(locate(p,cust.map(Into::into),||Ok(PathBuf::from(exe)),Path::new("/src"),|s|{assert_eq!(s,Path::new("/opt/gf/shaders/ascii/analyze.comp"));shader}).unwrap(),PathBuf::from(want));
 }}
