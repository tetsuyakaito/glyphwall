// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{runtime_error,Result};
use std::ffi::{c_char,c_int,CStr};

extern "C" {fn snprintf(out:*mut c_char,size:usize,fmt:*const c_char,...)->c_int;}
pub fn number(x:f64)->String{
    let mut buf=[0;c_int::BITS as usize * 2];
    // C++ defaultfloat with setprecision(10) uses the same %g format.
    unsafe {
        snprintf(buf.as_mut_ptr(),buf.len(),b"%.10g\0".as_ptr().cast(),x);
        CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
    }
}

#[cfg(not(windows))]
extern "C" {fn clock()->std::ffi::c_long;}
#[cfg(not(windows))]
pub fn cpu_seconds()->Result<f64>{Ok(unsafe {clock()} as f64 / 1_000_000.0)}
#[cfg(target_os="linux")]
pub fn peak_kib()->Result<usize>{
    // Linux getrusage(RUSAGE_SELF).ru_maxrss and VmHWM represent
    // the process's peak resident set in KiB; avoid OS struct ABI coupling.
    let status=std::fs::read_to_string("/proc/self/status").map_err(runtime_error)?;
    status.lines().find_map(|s|s.strip_prefix("VmHWM:"))
        .and_then(|s|s.split_whitespace().next())
        .and_then(|s|s.parse().ok())
        .ok_or_else(||runtime_error("Cannot read process memory"))
}
#[cfg(not(any(target_os="linux",windows)))]
pub fn peak_kib()->Result<usize>{Err(runtime_error("Cannot read process memory"))}

#[cfg(windows)]
mod windows_metrics {
    use super::*;
    use std::ffi::c_void;
    #[repr(C)]#[derive(Clone,Copy,Default)]
    struct Time {low:u32,high:u32}
    #[repr(C)]
    #[derive(Default)]
    struct Memory {
        cb:u32,page_faults:u32,peak_ws:usize,ws:usize,peak_pool_paged:usize,pool_paged:usize,
        peak_pool_nonpaged:usize,pool_nonpaged:usize,pagefile:usize,peak_pagefile:usize,
    }
    #[link(name="kernel32")]
    extern "system" {
        fn GetCurrentProcess()->*mut c_void;
        fn GetProcessTimes(process:*mut c_void, creation:*mut Time, exit:*mut Time, kernel:*mut Time,user:*mut Time)->i32;
    }
    #[link(name="psapi")]
    extern "system" {fn GetProcessMemoryInfo(process:*mut c_void,memory:*mut Memory,size:u32)->i32;}
    pub fn cpu_seconds()->Result<f64>{
        let (mut start,mut end,mut kernel,mut user)=(Time::default(),Time::default(),Time::default(),Time::default());
        if unsafe {GetProcessTimes(GetCurrentProcess(),&mut start,&mut end,&mut kernel,&mut user)}==0{
            return Err(runtime_error("Cannot read process time"));
        }
        let ticks=|t:Time| (u64::from(t.high)<<32)+u64::from(t.low);
        Ok((ticks(kernel)+ticks(user)) as f64 / 1.0e7)
    }
    pub fn peak_kib()->Result<usize>{
        let mut m=Memory::default();m.cb=std::mem::size_of::<Memory>() as u32;
        if unsafe {GetProcessMemoryInfo(GetCurrentProcess(),&mut m,std::mem::size_of::<Memory>() as u32)}==0{
            return Err(runtime_error("Cannot read process memory"));
        }
        Ok(m.peak_ws/1024)
    }
}
#[cfg(windows)]
pub use windows_metrics::*;
