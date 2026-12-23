// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure picker callback-generation reducer. No QObject, allocator, timer, IPC or image ownership.
#![cfg_attr(not(test), no_std)]
const IDLE:u32=0; const RENDER:u32=1; const VALIDATING:u32=2; const READY:u32=3;
const ADVANCE:u32=1; const BEGIN:u32=2; const CLEAR:u32=3; const FRAME:u32=4; const FINISH:u32=5;
const VERIFIED:u32=6; const IS_RENDERING:u32=7; const IS_READY:u32=8;
#[repr(C)] #[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Step { pub generation:u64,pub phase:u32,pub accepted:u32 }
#[no_mangle] pub extern "C" fn gf_picker_preview_ticket_step_v1(generation:u64,phase:u32,event:u32,id:u64)->Step {
    let deny=||Step{generation:generation.wrapping_add(1),phase:IDLE,accepted:0};
    if phase>READY{return deny()}
    let (generation,phase,accepted)=match event {
        ADVANCE=>(generation.wrapping_add(1),phase,true),
        BEGIN=>(generation,RENDER,true), CLEAR=>(generation,IDLE,true),
        FRAME=>(generation,phase,phase==RENDER && generation==id),
        FINISH if phase==RENDER && generation==id=>(generation,VALIDATING,true),
        FINISH=>(generation,phase,false),
        VERIFIED if phase==VALIDATING=>(generation,READY,true),
        VERIFIED=>(generation,phase,false),
        IS_RENDERING=>(generation,phase,phase==RENDER),
        IS_READY=>(generation,phase,phase==READY), _=>return deny()
    };
    Step{generation,phase,accepted:accepted as u32}
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn boundaries() {
        assert_eq!(gf_picker_preview_ticket_step_v1(u64::MAX,READY,ADVANCE,0),Step{generation:0,phase:READY,accepted:1});
        for phase in 0..4 {for g in [0,1,u64::MAX] {for id in [0,1,u64::MAX] {
            let f=gf_picker_preview_ticket_step_v1(g,phase,FRAME,id);
            assert_eq!(f,Step{generation:g,phase,accepted:(phase==RENDER && id==g)as u32});
            let e=gf_picker_preview_ticket_step_v1(g,phase,FINISH,id);
            assert_eq!(e.phase,if f.accepted==1 {VALIDATING} else {phase});
            assert_eq!(e.accepted,f.accepted);
            assert_eq!(gf_picker_preview_ticket_step_v1(g,e.phase,VERIFIED,id).accepted,(e.phase==VALIDATING)as u32);
        }}}
    }
    #[test] fn malformed_state_event_never_accepts() {
        for (phase,event) in [(4,BEGIN),(u32::MAX,FINISH),(READY,0),(IDLE,9)]{
            assert_eq!(gf_picker_preview_ticket_step_v1(32,phase,event,32),Step{generation:33,phase:IDLE,accepted:0});
        }
    }
}
