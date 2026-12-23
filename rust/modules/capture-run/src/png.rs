// SPDX-License-Identifier: GPL-3.0-or-later
use glyphwall_capture::Size;
use std::{ffi::{c_char,c_int,c_void,CStr},ptr};

/// ABI layout of png_image (simplified API, libpng 1.6).
#[repr(C)]
struct Image {
    opaque: *mut c_void,
    version: u32,
    width: u32,
    height: u32,
    format: u32,
    flags: u32,
    colormap_entries: u32,
    warning_or_error: u32,
    message: [c_char;64],
}
#[link(name="png16")]
extern "C" {
    fn png_image_write_to_memory(
        image:*mut Image,out:*mut c_void,len:*mut usize, convert_to_8bit:c_int,
        pixels:*const c_void,stride:i32,colormap:*const c_void,
    )->c_int;
    fn png_image_free(image:*mut Image);
}
pub fn encode(size:Size,rgba:&[u8])->Result<Vec<u8>,String>{
    if !(1..=8192).contains(&size.width) || !(1..=8192).contains(&size.height) ||
        rgba.len()!=size.width as usize * size.height as usize * 4 {
        return Err("Invalid RGBA image dimensions or byte count".into());
    }
    let mut im=Image {
        opaque:ptr::null_mut(),version:1,width:size.width as u32,height:size.height as u32,
        format:3,flags:2,colormap_entries:0,warning_or_error:0,message:[0;64],
    };
    // Same PNG_ZLIB_MAX_SIZE upper bound as libpng 1.6. Allow overhead even
    // when a distributor compiles it with a smaller IDAT compression buffer.
    let n=rgba.len();
    let bound=n+((n+7)>>3)+((n+63)>>6)+11;
    let mut allocation=bound+256+12*(bound/8192);
    let mut out=vec![0u8;allocation];
    let result=unsafe {png_image_write_to_memory(
        &mut im,out.as_mut_ptr().cast(),&mut allocation,0,rgba.as_ptr().cast(),
        size.width*4,ptr::null()
    )};
    let error=unsafe {CStr::from_ptr(im.message.as_ptr())}.to_string_lossy().into_owned();
    unsafe {png_image_free(&mut im)};
    if result==0 || allocation>out.len(){return Err(error)}
    out.truncate(allocation);
    Ok(out)
}
