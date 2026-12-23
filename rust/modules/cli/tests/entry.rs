use glyphwall_cli::*;
fn v(s:&[&str])->Vec<String>{s.iter().map(|x|x.to_string()).collect()}
#[test]fn short_circuit(){
 for (a,p,text) in [(v(&[]),Platform::Windows,help(Platform::Windows)),
 (v(&["bad","--","--help"]),Platform::Linux,help(Platform::Linux)),
 (v(&["--version","--help"]),Platform::Linux,help(Platform::Linux)),
 (v(&["--version","extra"]),Platform::Windows,"glyphfall 1.0.3\n")]{
 let o=entry::<(),()>(&a,p,"1.0.3",|_|panic!("parser"),||panic!("root"),|_,_,_|panic!("dispatch"));
 assert_eq!(o,Output::ok(text));}}
#[test]fn routes_and_code(){for(c,route)in [("set",Route::Client),("capture",Route::Capture),("daemon",Route::Daemon)]{
 let mut seen=Vec::new();
 let o=entry(&v(&[c]),Platform::Linux,"test",|a|Ok(a[0].clone()),||Ok(42),|r,c,root|{assert_eq!(root,42);seen.push((r,c));Ok(Output{code:77,stdout:"out".into(),stderr:"err".into()})});
 assert_eq!(o.code,77);assert_eq!(seen,[(route,c.into())]);}}
#[test]fn errors(){let a=v(&["foo"]);let x=entry::<(),()>(&a,Platform::Linux,"test",|_|Err("bad".into()),||panic!(),|_,_,_|panic!());assert_eq!(x,Output{code:2,stdout:"".into(),stderr:"glyphfall: bad. See --help\n".into()});
 let x=entry::<(),()>(&a,Platform::Linux,"test",|_|Ok(()),||Err(CliError::Runtime("root failed".into())),|_,_,_|panic!());assert_eq!(x.code,1);assert_eq!(x.stderr,"glyphfall: root failed\n");
 let x=entry::<(),()>(&a,Platform::Linux,"test",|_|Ok(()),||Ok(()),|_,_,_|Err(CliError::Invalid("invalid at dispatch".into())));assert_eq!(x.code,2);}
#[test]fn serialize(){let a=control_arguments("set",[("replay","true"),("output","dp 1"),("mono","true")],&v(&["a.jpg"]),|s|Ok(format!("/repo/{s}"))).unwrap();assert_eq!(a,v(&["set","--mono","--output","dp 1","--replay","/repo/a.jpg"]));}
#[cfg(unix)]#[test]fn path_slashes(){assert_eq!(absolute_utf8("///a//./b/../c///").unwrap(),"/a/./b/../c/");}
#[cfg(unix)]#[test]fn resource_path_serialization(){use std::path::Path;assert_eq!(generic_utf8(Path::new("/a//b///")).unwrap(),"/a/b/");assert_eq!(generic_utf8(Path::new("")).unwrap(),"");}
