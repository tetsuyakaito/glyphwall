#[cfg(target_os="linux")]
use std::path::Path;
use std::{path::PathBuf,sync::Arc,thread,time::{Duration,Instant}};
use glyphfall_media_native::{open,stream};
fn wait<F,T>(mut poll:F)->T where F:FnMut()->Option<T>{
    let end=Instant::now()+Duration::from_secs(15);
    loop{
        if let Some(x)=poll(){return x;}
        assert!(Instant::now()<end,"native media worker deadline");
        thread::sleep(Duration::from_millis(1));
    }
}
fn fixtures()->PathBuf{
    PathBuf::from(std::env::var_os("GLYPHFALL_FIXTURES").expect("set GLYPHFALL_FIXTURES to examples/media in pinned C++ checkout"))
}
#[test]
#[ignore="requires pinned C++ repository's media fixture directory"]
fn movie_async_stall_and_sync_oracle(){
    let movie=fixtures().join("motion.mp4");
    let mut sync=open(&movie).unwrap();
    let expected=sync.at(6.5).unwrap();
    let asynchronous=stream(&movie,0.).unwrap();
    let first=wait(||asynchronous.at(0.));
    assert!(Arc::ptr_eq(&first,&asynchronous.at(0.).unwrap()));
    let actual=wait(||{
        assert!(asynchronous.error().is_empty());
        let p=asynchronous.at(6.5)?;
        (p.pts==expected.pts&&p.pixels.rgba==expected.pixels.rgba).then_some(p)
    });
    assert_eq!(actual.pixels.rgba,expected.pixels.rgba);
    assert_eq!(actual.duration,expected.duration);
    assert_eq!(asynchronous.fps(),sync.fps());
    assert!(!asynchronous.still());
}
#[cfg(target_os="linux")]
#[test]
#[ignore="requires pinned C++ repository's media fixture directory"]
fn still_holds_and_cancel_closes_descriptor(){
    let file=fixtures().join("landscape.png");
    let fd_count=||{
        std::fs::read_dir("/proc/self/fd").unwrap().filter_map(Result::ok)
          .filter(|e|std::fs::read_link(e.path()).is_ok_and(|p|p==file)).count()
    };
    let before=fd_count();
    for _ in 0..8{
        drop(stream(&file,0.).unwrap());
    }
    let still=stream(&file,0.).unwrap();
    let f=wait(||still.at(0.));
    assert!(still.still()&&Arc::ptr_eq(&f,&still.at(180.).unwrap()));
    drop(still);
    assert_eq!(fd_count(),before);
    let invalid=stream(Path::new("/dev/null"),0.).unwrap();
    let error=wait(||{let e=invalid.error();(!e.is_empty()).then_some(e)});
    assert!(error.contains("Expected a regular local file"));
    assert!(invalid.at(0.).is_none());
}

#[cfg(target_os="linux")]
#[test]
#[ignore="requires pinned C++ fixtures; /proc/self/fd checks the native input lifetime"]
fn sync_still_releases_native_input_while_pixels_remain_live() {
    use std::fs;
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    // Each parallel test/process needs independent inode/path evidence.
    let dir = std::env::temp_dir().join(format!("glyphfall-still-fd-{}",std::process::id()));
    fs::create_dir(&dir).unwrap();
    let temp = Temp(dir);
    let png = temp.0.join("still.png");
    let mp4 = temp.0.join("video.mp4");
    fs::copy(fixtures().join("landscape.png"), &png).unwrap();
    fs::copy(fixtures().join("motion.mp4"), &mp4).unwrap();
    fn count(path: &Path) -> usize {
        fs::read_dir("/proc/self/fd").unwrap().filter_map(Result::ok)
            .filter(|e|fs::read_link(e.path()).is_ok_and(|p|p==path)).count()
    }
    let mut stills = Vec::new();
    for _ in 0..8 {
        let mut decoder = open(&png).unwrap();
        assert!(decoder.still());
        assert_eq!(count(&png), 0, "still source remains open after conversion");
        let picture = decoder.at(0.).unwrap();
        assert!(!picture.pixels.rgba.is_empty());
        stills.push((decoder, picture));
    }
    fs::remove_file(&png).unwrap();
    for (mut decoder, picture) in stills {
        assert!(Arc::ptr_eq(&picture,&decoder.at(f64::MAX).unwrap()));
        assert_eq!(decoder.fps(),0.);
    }
    let mut movie = open(&mp4).unwrap();
    assert!(!movie.still());
    assert!(count(&mp4)>0);
    assert!(!movie.at(6.5).unwrap().pixels.rgba.is_empty());
    drop(movie);
    assert_eq!(count(&mp4),0);
}

#[test]
#[ignore = "set GLYPHFALL_HD_FIXTURE to the 1080p motion test video"]
fn hd_worker_matches_inline_across_loops() {
    let movie = PathBuf::from(std::env::var_os("GLYPHFALL_HD_FIXTURE").unwrap());
    check_worker(movie, (1920, 1080), 210);
}

#[test]
#[ignore = "set GLYPHFALL_QHD_FIXTURE to an 8-second 1440p30 H.264 video"]
fn qhd_worker_matches_inline_across_loop() {
    let movie = PathBuf::from(std::env::var_os("GLYPHFALL_QHD_FIXTURE").unwrap());
    check_worker(movie, (2560, 1440), 245);
}

fn check_worker(movie: PathBuf, size: (usize, usize), frames: usize) {
    let mut sync = open(&movie).unwrap();
    let worker = stream(&movie, 0.).unwrap();
    for index in 0..frames {
        let time = index as f64 / 30.;
        let expected = sync.at(time).unwrap();
        assert_eq!((expected.pixels.width, expected.pixels.height), size);
        let actual = wait(|| {
            assert!(worker.error().is_empty());
            worker.at(time).filter(|p| p.pts == expected.pts)
        });
        assert_eq!(actual.duration, expected.duration);
        assert!(actual.pixels.rgba == expected.pixels.rgba, "frame {index}");
    }
}
