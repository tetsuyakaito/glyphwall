// SPDX-License-Identifier: GPL-3.0-or-later
// End-to-end frontend probe. The linked settings parser is real, as is argument
// forwarding and resource discovery. Backends are the only substitution.
use std::path::Path;
use glyphwall_cli::{entry,generic_utf8,absolute_utf8,control_arguments,resources::resource_root,Output,Platform,Route};
use glyphwall_settings::Options;
fn emit(out:&mut String,s:&str) {
    use std::fmt::Write;
    for c in s.bytes(){write!(out,"{c:02x}").unwrap();}
    out.push('\n');
}
fn main(){
    let argv:Vec<_>=std::env::args().skip(1).collect();
    let out=entry(&argv,Platform::native(),"1.0.3",Options::parse,||resource_root(Path::new("/example/source")),|r,o,root|{
        let (code,stdout)=match r{
            Route::Capture|Route::Daemon=>{
                let (n,s)=if r==Route::Capture {(73,"capture\n")} else {(74,"daemon\n")};
                let mut out=s.to_owned();emit(&mut out,&generic_utf8(&root)?);(n,out)
            }
            Route::Client=>{
                let fields=o.values.as_object().unwrap().iter().map(|(k,v)|(k.as_str(),v.as_str().unwrap()));
                let args=control_arguments(&o.command,fields,&o.paths,absolute_utf8)?;
                let mut out="client\n".to_owned();for a in args{emit(&mut out,&a);} (75,out)
            }
        };Ok(Output{code,stdout,stderr:String::new()})
    });print!("{}",out.stdout);eprint!("{}",out.stderr);std::process::exit(out.code);
}
