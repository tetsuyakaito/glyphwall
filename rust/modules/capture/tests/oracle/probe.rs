// SPDX-License-Identifier: GPL-3.0-or-later
use glyphwall_capture::CapturePlan;
use glyphwall_cli::{generic_utf8, CliError};
use glyphwall_settings::{serialize_settings,Options};
use serde_json::{json,Value};
use std::{io::{self,BufRead},path::Path};

fn bits(t:f64)->String {format!("{:016x}",t.to_bits())}
fn schedule(times: &[f64]) -> Value {
    if times.len()<=4096 {return json!(times.iter().copied().map(bits).collect::<Vec<_>>())}
    let mut hash=14695981039346656037_u64;
    for t in times {
        for b in t.to_bits().to_le_bytes(){
            hash=(hash^u64::from(b)).wrapping_mul(1099511628211_u64);
        }
    }
    json!({"size":times.len(),"first":bits(times[0]),"last":bits(*times.last().unwrap()),"fnv1a":format!("{hash:016x}")})
}
fn run(r:&Value,events:&mut Vec<Value>)->Result<(),CliError>{
    let args:Vec<String>=serde_json::from_value(r["argv"].clone()).unwrap();
    let fail=r["fail"].as_str().unwrap_or("");
    let dump=r["dump"].as_bool().unwrap_or(false);
    let index=r["index"].as_u64().unwrap_or(0);
    let opts=Options::parse(&args).map_err(CliError::Invalid)?;
    let p=CapturePlan::preflight(&opts)?;
    events.push(json!({
        "size":[p.size.width,p.size.height],"times":schedule(&p.times),
        "settings":serialize_settings(&p.settings),"dir":p.directory,
        "to":p.incoming_path,"bench":p.bench,"budget":bits(p.frame_budget_ms())
    }));
    if let Some(prev)=&p.previous{
        events.push(json!(["open_previous",generic_utf8(Path::new(&prev.path))?]));
        if fail=="open" {return Err(CliError::Runtime("mock decoder open failed".into()))}
        events.push(json!(["decode_previous",bits(prev.time()?)]));
        if fail=="decode" {return Err(CliError::Runtime("mock decoder read failed".into()))}
        events.push(json!(["prepare_previous",serialize_settings(&prev.settings(p.settings)?)]));
        events.push(json!(["draw_previous",bits(0.0)]));
    }
    if let Some(names)=p.frame_files(index as usize,dump){
        events.push(json!(["png",names.png]));
        if let Some(grid)=names.grid{events.push(json!(["grid",grid]));}
    }
    Ok(())
}
fn main(){
    for request in io::stdin().lock().lines(){
        let input:Value=serde_json::from_str(&request.unwrap()).unwrap();
        let mut events=Vec::new();
        let (code,error)=match run(&input,&mut events){
            Ok(())=>(0,String::new()),
            Err(CliError::Invalid(s))=>(2,s),
            Err(CliError::Runtime(s))=>(1,s),
        };
        println!("{}",json!({"code":code,"error":error,"events":events}));
    }
}
