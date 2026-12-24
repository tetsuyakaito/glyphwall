// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure controller policy: invalidate old acknowledgements, decide when to
//! debounce/retry or send, and allow exactly one live adjustment in flight.
#![cfg_attr(not(test), no_std)]
#[repr(C)]
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct State { generation:u64, in_flight:u32, action:u32 }
const CANCEL:u32=0; const QUEUE:u32=1; const EXPIRE:u32=2; const ACK:u32=3; const DISPATCH:u32=4;
const ACTIVE:u32=1; const SUPPORTED:u32=2; const HAS_KEYS:u32=4; const BUSY:u32=8;
const NONE:u32=0; const TIMER:u32=1; const SEND:u32=2; const CURRENT:u32=3;
#[no_mangle]
pub extern "C" fn gf_picker_live_edit_step_v1(generation:u64, in_flight:u32, event:u32, flags:u32, request:u64)->State {
    let enabled = flags & (ACTIVE|SUPPORTED) == (ACTIVE|SUPPORTED);
    let mut s=State{generation,in_flight,action:NONE};
    match event {
        CANCEL => s.generation=s.generation.wrapping_add(1),
        QUEUE if enabled => {s.generation=s.generation.wrapping_add(1);s.action=TIMER;},
        EXPIRE if enabled && flags&HAS_KEYS!=0 => {
            if in_flight!=0 || flags&BUSY!=0 {s.action=TIMER;} else {s.action=SEND;}
        },
        DISPATCH => s.in_flight=1,
        ACK => {s.in_flight=0;if request==generation{s.action=CURRENT;}},
        _=>{}
    }
    s
}
#[cfg(test)]mod tests {
 use super::*;
 #[test]fn all_expiry_combinations(){for f in 0..16 {for flight in 0..=1{
    let s=gf_picker_live_edit_step_v1(31,flight,EXPIRE,f,0);
    let a=if f&7!=7{NONE}else if flight!=0||f&BUSY!=0{TIMER}else{SEND};
    assert_eq!(s.action,a);assert_eq!(s.generation,31);assert_eq!(s.in_flight,flight);
 }}}
 #[test]fn invalidate_preserves_in_flight(){let s=gf_picker_live_edit_step_v1(u64::MAX,1,CANCEL,0,0);assert_eq!(s.generation,0);assert_eq!(s.in_flight,1);
 let stale=gf_picker_live_edit_step_v1(0,1,ACK,0,u64::MAX);assert_eq!(stale.action,NONE);assert_eq!(stale.in_flight,0);}
 #[test]fn queue_and_ack(){for f in 0..16 {let s=gf_picker_live_edit_step_v1(2,0,QUEUE,f,0);assert_eq!((s.generation,s.action),if f&3==3{(3,TIMER)}else{(2,NONE)});}assert_eq!(gf_picker_live_edit_step_v1(13,1,ACK,0,13).action,CURRENT);}
}
