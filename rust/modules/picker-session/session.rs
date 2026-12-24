// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure updates of the picker's rotation and selection-follow state.
#![cfg_attr(not(test), no_std)]
#[repr(C)] #[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Session { minutes:i32, apply_minutes:i32, count:i32, rotation:i32, follow:i32 }
#[repr(C)] pub struct Result { state:Session, action:i32 }
// 0 initialize, 1 immediately observe rotation capability, 2 commit status,
// 3 choose interval, 4 snapshot Apply, 5 acknowledge command,
// 6 plan follow, 7 clear follow AFTER emitting the externally reentrant signal.
#[no_mangle]
pub extern "C" fn gf_picker_session_step_v1(mut s:Session,e:u32,flags:u32,a:i32,b:i32)->Result {
    let bit=|n:u32| flags & (1u32<<n)!=0;
    let mut action=0;
    match e {
        0=>s=Session{minutes:2,apply_minutes:2,count:0,rotation:0,follow:0},
        1=>s.rotation=bit(0) as i32,
        2=>{s.count=if bit(0){a}else{0}; if s.count>1 && !bit(1){s.minutes=b;}},
        3=>if !bit(1) && (0..=525600).contains(&a) && a!=s.minutes {
            s.minutes=a;
            action=if bit(0)&&s.rotation!=0&&s.count>1{1}
              else if bit(0)&&s.rotation==0{2} else if a!=0{3}else{4};
        },
        4=>s.apply_minutes=if bit(0){s.minutes}else{0},
        5=>s.follow=(bit(0)&&bit(1)) as i32,
        6=>if bit(0)&&!bit(1)&&bit(2) {
            action=if !bit(3)&&(s.follow!=0 || bit(4)&&bit(5)&&bit(6)){2}else{1};
        },
        7=>s.follow=0,
        _=>{}
    }
    Result{state:s,action}
}
#[cfg(test)] mod tests {
 use super::*;
 fn initial()->Session{gf_picker_session_step_v1(Session{minutes:0,apply_minutes:0,count:0,rotation:0,follow:0},0,0,0,0).state}
 #[test] fn interval_boundaries(){let s=initial();for (v,expected) in [(i32::MIN,0),(-1,0),(0,4),(1,3),(2,0),(525600,3),(525601,0),(i32::MAX,0)]{assert_eq!(gf_picker_session_step_v1(s,3,0,v,0).action,expected);assert_eq!(gf_picker_session_step_v1(s,3,2,v,0).action,0);}}
 #[test] fn follow_gates(){for f in 0..128u32{for pending in 0..=1{let mut s=initial();s.follow=pending;let r=gf_picker_session_step_v1(s,6,f,0,0);let expect=if f&7!=5{0}else if f&8==0&&(pending==1||f&112==112){2}else{1};assert_eq!(r.action,expect);assert_eq!(r.state,s);}}}
 #[test] fn playlist_counters(){let s=initial();let s=gf_picker_session_step_v1(s,2,1,3,22).state;assert_eq!((s.count,s.minutes),(3,22));let s=gf_picker_session_step_v1(s,2,3,2,94).state;assert_eq!((s.count,s.minutes),(2,22));let s=gf_picker_session_step_v1(s,4,1,0,0).state;assert_eq!(s.apply_minutes,22);let s=gf_picker_session_step_v1(s,2,0,2,99).state;assert_eq!((s.count,s.minutes),(0,22));}
}
