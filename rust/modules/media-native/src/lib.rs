// SPDX-License-Identifier: GPL-3.0-or-later
//! Local-file FFmpeg source for Glyphfall. FFmpeg C ABI layout is private to the shim.
use std::{ffi::{c_char,c_int,c_void,CStr},path::Path,
    ptr::{self,NonNull},slice,sync::{Arc,atomic::{AtomicBool,Ordering}}};
use glyphfall_media_clock::{Decoder,FrameSource,FrameTime,Stream,StreamTiming};
pub use glyphfall_media_clock::Picture;
pub use glyphfall_media_postprocess::Frame as Pixels;

#[cfg(unix)]
use std::{ffi::CString, os::unix::ffi::OsStrExt};
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
#[cfg(unix)]
type NativePathUnit = c_char;
#[cfg(windows)]
type NativePathUnit = u16;

#[cfg(unix)]
fn native_path(path: &Path) -> Result<CString, String> {
    CString::new(path.as_os_str().as_bytes()).map_err(|_|"Media path contains NUL".into())
}
#[cfg(windows)]
fn native_path(path: &Path) -> Result<Vec<u16>, String> {
    let mut name: Vec<u16> = path.as_os_str().encode_wide().collect();
    if name.contains(&0) {return Err("Media path contains NUL".into())}
    name.push(0);
    Ok(name)
}

#[cfg(all(windows, feature="experimental-d3d11"))]
pub mod d3d11;

enum Native {}
enum AvFrame {}

#[repr(C)]
struct Timing {tick:f64,rate:f64,duration:i64,start:i64}
#[repr(C)]
struct PixelInfo {
    width:i32,height:i32,premul:i32,sar:f64,
    frame_matrix:*const u8,stream_matrix:*const u8,frame_bytes:usize,stream_bytes:usize,
}
extern "C" {
    fn gf_native_free(n:*mut Native);
    fn gf_native_open(n:*mut *mut Native,path:*const NativePathUnit,stop:extern "C" fn(*mut c_void)->c_int,cancel:*mut c_void,step:*mut *const c_char,hardware:c_int)->c_int;
    fn gf_native_timing(n:*mut Native)->Timing;
    fn gf_native_receive(n:*mut Native,f:*mut AvFrame)->c_int;
    fn gf_native_send(n:*mut Native,drain:c_int)->c_int;
    fn gf_native_read(n:*mut Native)->c_int;
    fn gf_native_packet_wanted(n:*mut Native)->c_int;
    fn gf_native_packet_clear(n:*mut Native);
    fn gf_native_seek(n:*mut Native,at:i64)->c_int;
    fn gf_native_flush(n:*mut Native);
    fn gf_native_eof()->c_int;
    fn gf_native_again()->c_int;
    fn gf_native_damaged(f:*const AvFrame)->c_int;
    fn gf_native_frame_ts(f:*const AvFrame)->i64;
    fn gf_native_frame_duration(f:*const AvFrame)->i64;
    fn gf_native_pixels(n:*mut Native,f:*mut AvFrame)->PixelInfo;
    fn gf_native_convert(n:*mut Native,f:*const AvFrame,rgba:*mut u8,step:*mut *const c_char)->c_int;
    fn gf_native_padding()->c_int;
    fn av_frame_alloc()->*mut AvFrame;
    fn av_frame_free(f:*mut *mut AvFrame);
    fn av_strerror(n:c_int,out:*mut c_char,len:usize)->c_int;
}

fn checked(code:i32,operation:&str)->Result<(),String>{
    if code>=0 {return Ok(())}
    let mut msg=[0;128];
    let ff=unsafe {
        av_strerror(code,msg.as_mut_ptr(),msg.len());
        CStr::from_ptr(msg.as_ptr()).to_string_lossy()
    };
    Err(format!("{operation}: {ff}"))
}
fn operation<'a>(step:*const c_char,default:&'a str)->String {
    if step.is_null(){ return default.to_owned(); }
    // Every diagnostic pointer from the ABI shim references a static string.
    unsafe{CStr::from_ptr(step)}.to_string_lossy().into_owned()
}
extern "C" fn stop_callback(p:*mut c_void)->c_int {
    // The owning NativeSource retains the Arc until after closing all FFmpeg contexts.
    if p.is_null(){0}else{c_int::from(unsafe{&*(p.cast::<AtomicBool>())}.load(Ordering::SeqCst))}
}
fn optional_ts(n:i64)->Option<i64>{(n!=i64::MIN).then_some(n)}

// std::filesystem::path::generic_u8string collapses repeated POSIX separators.
fn display_path(path:&Path)->String{
    let name=path.to_string_lossy();
    let mut result=String::with_capacity(name.len());
    let mut slash=false;
    for c in name.chars(){
        #[cfg(windows)]
        let c = if c == '\\' { '/' } else { c };
        if c!='/'||!slash{result.push(c);}
        slash=c=='/';
    }
    result
}

pub struct RawFrame(NonNull<AvFrame>);
impl RawFrame {
    fn new()->Result<Self,String>{
        NonNull::new(unsafe{av_frame_alloc()}).map(Self).ok_or_else(||"Allocate decoded frame".into())
    }
    fn ptr(&self)->*mut AvFrame{ self.0.as_ptr() }
}
impl Drop for RawFrame {
    fn drop(&mut self){unsafe{av_frame_free(&mut self.ptr())}}
}

pub struct NativeSource {
    core:NonNull<Native>,
    cancelled:Arc<AtomicBool>,
    draining:bool,
}
impl NativeSource {
    fn open(path:&Path,display_as:&Path,stop:Arc<AtomicBool>)->Result<Self,String>{
        Self::open_backend(path,display_as,stop,false)
    }
    fn open_backend(path:&Path,display_as:&Path,stop:Arc<AtomicBool>,hardware:bool)->Result<Self,String>{
        let name=native_path(path)?;
        let mut state=ptr::null_mut();
        let mut step=ptr::null();
        let code=unsafe{gf_native_open(&mut state,name.as_ptr(),stop_callback,Arc::as_ptr(&stop) as *mut c_void,&mut step,hardware.into())};
        if code<0 {
            unsafe{gf_native_free(state)};
            let action=operation(step,"Open media");
            return Err(match action.as_str(){
                "Expected a regular local file"|"Cannot open regular media file"=>format!("{action}: {}",display_path(display_as)),
                "Invalid media file"|"No video stream beyond cover art"|"Playback stopped"=>action,
                _=>checked(code,&action).unwrap_err(),
            });
        }
        Ok(Self{core:NonNull::new(state).ok_or("Missing FFmpeg context")?,cancelled:stop,draining:false})
    }
    fn check_stop(&self)->Result<(),String>{
        if self.cancelled.load(Ordering::SeqCst){Err("Playback stopped".into())}else{Ok(())}
    }
    fn ptr(&self)->*mut Native{self.core.as_ptr()}
}
impl Drop for NativeSource {
    fn drop(&mut self){unsafe{gf_native_free(self.ptr())}}
}

impl FrameSource for NativeSource {
    type Raw=RawFrame;
    type Pixels=Pixels;
    fn timing(&self)->StreamTiming{
        let v=unsafe{gf_native_timing(self.ptr())};
        StreamTiming{tick:v.tick,guessed_rate:Some(v.rate),duration:optional_ts(v.duration),start_time:optional_ts(v.start)}
    }
    fn timing_of(&self,raw:&Self::Raw)->FrameTime{
        FrameTime{best_effort_timestamp:optional_ts(unsafe{gf_native_frame_ts(raw.ptr())}),duration:unsafe{gf_native_frame_duration(raw.ptr())}}
    }
    fn read_frame(&mut self)->Result<Option<Self::Raw>,String>{
        let f=RawFrame::new()?;
        let n=self.ptr();
        let eof=unsafe{gf_native_eof()};
        let again=unsafe{gf_native_again()};
        loop{
            self.check_stop()?;
            let result=unsafe{gf_native_receive(n,f.ptr())};
            if result==eof{return Ok(None)}
            if result>=0 {
                if unsafe{gf_native_damaged(f.ptr())}!=0{return Err("Damaged video frame".into())}
                return Ok(Some(f));
            }
            if result!=again||self.draining{checked(result,"Decode frame")?;}
            let result=unsafe{gf_native_read(n)};
            if result==eof{
                checked(unsafe{gf_native_send(n,1)},"Drain decoder")?;
                self.draining=true;
            }else{
                checked(result,"Read media packet")?;
                let sent=if unsafe{gf_native_packet_wanted(n)}!=0{unsafe{gf_native_send(n,0)}}else{0};
                unsafe{gf_native_packet_clear(n)};
                checked(sent,"Submit media packet")?;
            }
        }
    }
    fn rewind(&mut self,at:i64)->Result<(),String>{
        checked(unsafe{gf_native_seek(self.ptr(),at)},"Rewind video")?;
        unsafe{gf_native_flush(self.ptr())};
        self.draining=false;
        Ok(())
    }
    fn convert(&mut self,frame:&Self::Raw)->Result<(Self::Pixels,usize),String>{
        self.check_stop()?;
        let n=self.ptr();
        let metadata=unsafe{gf_native_pixels(n,frame.ptr())};
        let (w,h)=(usize::try_from(metadata.width).unwrap_or(0),usize::try_from(metadata.height).unwrap_or(0));
        if w==0||h==0||w>i32::MAX as usize/4||w.checked_mul(h).is_none_or(|v|v>4096*8192) {
            return Err("Invalid decoded frame dimensions".into());
        }
        let pixel_bytes=w*h*4;
        let mut rgba=vec![0;pixel_bytes+unsafe{gf_native_padding()} as usize];
        let mut step=ptr::null();
        let code=unsafe{gf_native_convert(n,frame.ptr(),rgba.as_mut_ptr(),&mut step)};
        if code<0{
            let op=operation(step,"Convert media");
            return match op.as_str(){
                "Unsupported pixel format"|"Incomplete color conversion"=>Err(op),
                _=>checked(code,&op).map(|_|unreachable!()),
            };
        }
        rgba.truncate(pixel_bytes);
        let mut pixels=Pixels{width:w,height:h,sar:metadata.sar,rgba};
        // FFmpeg owns side data through the lifetime of frame / source. Conversion does not
        // mutate either side-data owner; only these local borrow views are created.
        let frame_matrix=(!metadata.frame_matrix.is_null()).then(||unsafe{slice::from_raw_parts(metadata.frame_matrix,metadata.frame_bytes)});
        let stream_matrix=(!metadata.stream_matrix.is_null()).then(||unsafe{slice::from_raw_parts(metadata.stream_matrix,metadata.stream_bytes)});
        pixels.postprocess(metadata.premul!=0,frame_matrix,stream_matrix).map_err(|e|e.to_string())?;
        Ok((pixels,pixel_bytes))
    }
}

pub fn open(path:&Path)->Result<Decoder<NativeSource>,String>{
    open_labeled(path, path)
}
/// Read the native filesystem path; use a caller-supplied spelling only in diagnostics.
pub fn open_labeled(path:&Path,display_as:&Path)->Result<Decoder<NativeSource>,String>{
    Decoder::new(NativeSource::open(path,display_as,Arc::new(AtomicBool::new(false)))?)
}
pub fn stream(path:&Path,start:f64)->std::io::Result<Stream<Pixels>>{
    let owned=path.to_owned();
    Stream::new(display_path(&owned),start,move|stop|NativeSource::open(&owned,&owned,stop))
}
