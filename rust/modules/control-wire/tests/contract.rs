// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_wire::*;
use serde_json::json;
#[test] fn unicode_roundtrip() {
    let args=vec!["set".into(), "/壁紙/⌨.png".into(),"--replay".into()];
    for t in [Transport::LinuxSeqpacket, Transport::WindowsMessagePipe] {
        let raw=encode_request(t,&args).unwrap();
        assert_eq!(&raw[..8],br#"{"args":"#);
        assert_eq!(request_arguments(&decode_packet(t,&raw).unwrap()).unwrap(),args);
    }
}
#[test] fn raw_boundaries(){
    for n in [0,1,65535,65536,65537] {
        let data=vec![b'x';n];
        let out=frame_serialized_reply(data.clone());
        if n>MAX_PACKET {assert_eq!(out,REPLY_TOO_LARGE)} else {assert_eq!(out,data)}
    }
}
#[test] fn client_gate_after_options(){
    for c in ["capture","daemon"]{assert!(require_client_command(c).is_err());}
    assert!(require_client_command("adjust").is_ok());
    assert!(request_arguments(&json!({"version":1,"args":["capture"]})).is_ok());
}
#[test] fn dialect_difference(){
    assert_eq!(decode_packet(Transport::LinuxSeqpacket,b"[]").unwrap(),json!([]));
    assert_eq!(decode_packet(Transport::WindowsMessagePipe,b"[]").unwrap_err(),"Expected a control object");
    let args=vec!["x".repeat(MAX_PACKET)];
    assert_eq!(encode_request(Transport::LinuxSeqpacket,&args).unwrap(),REPLY_TOO_LARGE);
    assert_eq!(encode_request(Transport::WindowsMessagePipe,&args).unwrap_err(),"Control packet exceeds 64 KiB");
}
#[test] fn more_fields_protocol(){
    assert_eq!(request_arguments(&json!({"version":1.0,"args":["status"],"future":{}})).unwrap(),vec!["status"]);
    assert_eq!(request_arguments(&json!({"version":true,"args":[]})).unwrap_err(),"Unsupported protocol");
}
