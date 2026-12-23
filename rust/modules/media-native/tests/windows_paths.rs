#![cfg(windows)]
use std::{path::PathBuf,process,thread,time::{Duration,Instant}};
use glyphfall_media_native::{open,stream};

#[test]
#[ignore="requires Windows and the pinned reference media fixture directory"]
fn unicode_reopen_rewind_and_nonfiles(){
    let source=PathBuf::from(std::env::var_os("GLYPHFALL_FIXTURES").expect("set the pinned C++ examples/media path"));
    let directory=std::env::temp_dir().join(format!("glyphfall-wide-{}",process::id()));
    std::fs::create_dir(&directory).unwrap();
    let path=directory.join("風景-🦀-सूरज.mp4");
    std::fs::copy(source.join("motion.mp4"),&path).unwrap();
    let mut sync=open(&path).unwrap();
    let first=sync.at(0.).unwrap();
    let wrap=sync.at(3.).unwrap();
    assert_eq!(wrap.pts,0.);
    assert_eq!(wrap.pixels.rgba,first.pixels.rgba);
    let start=Instant::now();
    let async_play=stream(&path,0.).unwrap();
    loop {
        if let Some(frame)=async_play.at(0.){
            assert_eq!(frame.pixels.rgba,first.pixels.rgba);
            break;
        }
        assert!(start.elapsed()<Duration::from_secs(10), "{}",async_play.error());
        thread::sleep(Duration::from_millis(1));
    }
    drop(async_play);
    drop(sync);
    // A still-open CRT descriptor can prevent removal on Windows.
    std::fs::remove_file(&path).unwrap();
    assert!(open(&path).is_err());
    assert!(open(&directory).is_err());
    assert!(open(&PathBuf::from("https://invalid/not-media")).is_err());
    assert!(open(&PathBuf::from("NUL")).is_err());
    std::fs::remove_dir(&directory).unwrap();
}
