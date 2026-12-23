use glyphwall_capture::*;
use glyphwall_cli::CliError;
use glyphwall_settings::{Effect, Options};

fn options(a: &[&str]) -> Options {
    let argv: Vec<String> = a.iter().map(|x| x.to_string()).collect();
    Options::parse(&argv).unwrap()
}
fn build(a: &[&str]) -> Result<CapturePlan> {
    CapturePlan::preflight(&options(a))
}

#[test]
fn default_plan_and_file_names() {
    let p = build(&["capture","--to","日本 語.png","--dir","/tmp/out"]).unwrap();
    assert_eq!(p.size, Size { width:1920,height:1080 });
    assert_eq!(p.times.len(),343);
    assert_eq!(p.times[342],5.7);
    assert_eq!(p.incoming_path,"日本 語.png");
    assert_eq!(p.directory,"/tmp/out");
    assert_eq!(p.frame_files(0,true).unwrap(),FrameFiles{png:"000000.png".into(),grid:Some("000000.grid".into())});
    assert_eq!(p.frame_files(1_000_000,false).unwrap().png,"1000000.png");
    assert_eq!(p.frame_budget_ms(),1000.0/60.);
}

#[test]
fn preflight_preserves_error_order() {
    for (opts, want) in [
        (vec!["capture","--size","bad"],CliError::Runtime("capture requires --to FILE --dir DIRECTORY".into())),
        (vec!["capture","--to","v","--dir","o","--size","bad","--times","bad"],CliError::Runtime("Expected --size WIDTHxHEIGHT".into())),
        (vec!["capture","--to","v","--dir","o","--size","32xbad"],CliError::Invalid("Expected integer in 64..8192, got '32'".into())),
        (vec!["capture","--to","v","--dir","o","--size","64x257","--times","bad"],CliError::Runtime("Unsupported aspect ratio".into())),
        (vec!["capture","--to","v","--dir","o","--times","1,0,abc"],CliError::Invalid("Invalid time 'abc'".into())),
        (vec!["capture","--to","v","--dir","o","--times","1,0"],CliError::Runtime("Use sorted comma-separated --times in seconds".into())),
    ] {
        assert_eq!(build(&opts), Err(want));
    }
}

#[test]
fn explicit_times_ignore_seconds_and_keep_duplicates_and_signed_zero() {
    let p=build(&["capture","--dir","o","--to","f","--seconds","invalid-ignored","--times","-0,0,1.2,1.2,86400,","--bench"]).unwrap();
    assert_eq!(p.times,&[-0.,0.,1.2,1.2,86400.]);
    assert!(p.times[0].is_sign_negative());
    assert_eq!(p.frame_files(0,true),None);
    let e=build(&["capture","--dir","o","--to","f","--times","0,,"]);
    assert_eq!(e,Err(CliError::Invalid("Invalid time ''".into())));
}

#[test]
fn previous_options_only_apply_when_there_is_a_previous_frame() {
    let p=build(&["capture","--dir","o","--to","f","--old-time","bad","--old-cols","bad","--old-mono"]).unwrap();
    assert!(p.previous.is_none());
    assert!(!p.settings.mono);
    let p=build(&["capture","--dir","o","--to","f","--from","p","--old-time","bad","--old-cols","8"]).unwrap();
    let previous=p.previous.unwrap();
    assert_eq!(previous.time(),Err(CliError::Invalid("Invalid time 'bad'".into())));
    assert_eq!(previous.settings(p.settings).unwrap().cols,8);
    let p=build(&["capture","--dir","o","--to","f","--from","p","--old-time","1.5","--old-cols","bad"]).unwrap();
    let previous=p.previous.unwrap();
    assert_eq!(previous.time().unwrap(),1.5);
    assert!(matches!(previous.settings(p.settings),Err(CliError::Invalid(_))));
    let p=build(&["capture","--dir","o","--to","f","--from","p","--old-cols","100","--old-mono","--fps","240","--color","--transition","wipe"]).unwrap();
    let old=p.previous.unwrap().settings(p.settings).unwrap();
    assert_eq!(old.effect,Effect::None);
    assert_eq!(old.cols,100);
    assert!(old.mono);
    assert_eq!(old.fps,240);
    assert!(!p.settings.mono);
    assert_eq!(p.settings.effect,Effect::Wipe);
}
