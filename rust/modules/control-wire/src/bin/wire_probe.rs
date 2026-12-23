// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_wire::*;
use std::io::{self, BufRead};
use serde_json::{Value, json};

fn run(input: &Value) -> Result<Value, String> {
    let t = match input["t"].as_str(){Some("win")=>Transport::WindowsMessagePipe, _=>Transport::LinuxSeqpacket};
    let s = || input["s"].as_str().unwrap_or_default().as_bytes();
    match input["op"].as_str().unwrap() {
      "request" => {
         let args: Vec<String> = serde_json::from_value(input["args"].clone()).unwrap();
         Ok(Value::String(String::from_utf8(encode_request(t,&args)?).unwrap()))
      },
      "reply" => Ok(Value::String(String::from_utf8(frame_serialized_reply(s().to_vec())).unwrap())),
      "error" => Ok(Value::String(String::from_utf8(encode_error(input["s"].as_str().unwrap())).unwrap())),
      "decode" => decode_packet(t,s()),
      "unwrap" => {
          let args = request_arguments(&decode_packet(t,s())?)?;
          if let Some(cmd)=args.first() { require_client_command(cmd)?; } // fixtures use otherwise valid Options
          Ok(json!(args))
      },
      _ => Err("unknown test operation".into())
    }
}
fn main(){
    for line in io::stdin().lock().lines().map_while(Result::ok){
        let v: Value = serde_json::from_str(&line).unwrap();
        println!("{}", match run(&v){Ok(x)=>json!({"ok":x}), Err(e)=>json!({"err":e})});
    }
}
