// SPDX-License-Identifier: GPL-3.0-or-later
use glyphwall_capture::{Size,CSV_HEADER};
use glyphwall_capture_run::{capture,Backend,Graphics,Result,Stage};
use glyphwall_cli::CliError;
use glyphwall_settings::{Effect,Options,Settings};
use std::{cell::RefCell,fs,path::{Path,PathBuf},rc::Rc,sync::atomic::{AtomicUsize,Ordering},time::{SystemTime,UNIX_EPOCH}};

type Trace=Rc<RefCell<Vec<String>>>;
struct Mock { trace:Trace,fail:&'static str }
impl Mock { fn record(&self,s:String){self.trace.borrow_mut().push(s);} }
impl Backend for Mock {
    type Decoder=Rc<String>;
    type Frame=(Rc<String>,f64);
    fn open_decoder(&mut self,p:&Path)->Result<Self::Decoder>{
        let p=p.to_string_lossy().into_owned();self.record(format!("open {p}"));
        if self.fail=="open" {return Err(CliError::Runtime("open failure".into()))}
        Ok(Rc::new(p))
    }
    fn at(&mut self,d:&mut Self::Decoder,time:f64)->Result<Self::Frame>{
        assert_eq!(Rc::strong_count(d), 1, "capture retained a frame between decoder requests");
        self.record(format!("at {d} {time}"));
        if self.fail=="at" {return Err(CliError::Runtime("decode failure".into()))}
        Ok((d.clone(),time))
    }
    fn presentation_seconds(f:&Self::Frame)->f64{f.1}
    fn handoff(&mut self,f:&Self::Frame,s:Settings)->Result<()>{
        self.record(format!("handoff {} {:?} {} {}",f.0,s.effect,s.cols,s.mono));
        if f.0.as_str()=="previous" {assert_eq!(s.effect,Effect::None)}
        Ok(())
    }
    fn draw(&mut self,f:&Self::Frame,t:f64)->Result<()>{
        self.record(format!("draw {} {t}",f.0));Ok(())
    }
    fn finish(&mut self){self.record("finish".into());}
    fn stage(&self)->Stage{Stage{phase:"steady".into(),a:8,b:9,mix:0.75}}
    fn graphics(&self)->Graphics{Graphics{backend:"test",gpu:"mock".into(),gl:"mock".into()}}
    fn read_rgba(&mut self)->Result<Vec<u8>>{self.record("rgba".into());Ok(vec![45;64*64*4])}
    fn read_grids(&mut self)->Result<Vec<u8>>{self.record("grids".into());Ok(vec![1,2,3,4])}
}
struct Temp(PathBuf);
impl Temp {
    fn new()->Self{
        static COUNTER:AtomicUsize=AtomicUsize::new(0);
        let name=format!("glyphwall-capture-flow-{}-{}-{}",std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
            COUNTER.fetch_add(1,Ordering::Relaxed));
        Self(std::env::temp_dir().join(name))
    }
    fn options(&self,extra:&[&str])->Options{
        let mut av:Vec<String>=["capture","--to","incoming","--dir",self.0.to_str().unwrap(),"--times","0,1.25","--size","64x64","--transition","wipe","--cols","8"].iter().map(|s|s.to_string()).collect();
        av.extend(extra.iter().map(|s|s.to_string()));Options::parse(&av).unwrap()
    }
}
impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}

#[test]
fn writes_csv_metrics_and_png_through_capture_entrypoint(){
    let dir=Temp::new();let trace=Trace::default();
    let result=capture(&dir.options(&["--from","previous","--old-time","0.5","--old-cols","10","--old-mono"]),Path::new("asset-root"),|root,s|{
        assert_eq!(root,Path::new("asset-root"));assert_eq!(s,Size{width:64,height:64});
        assert!(dir.0.join("frames.csv").is_file());
        Ok(Mock{trace:trace.clone(),fail:""})
    }).unwrap();
    assert_eq!(result.code,0);
    let expected=["open previous","at previous 0.5","handoff previous None 10 true","draw previous 0","open incoming","at incoming 0","handoff incoming Wipe 8 false","finish","at incoming 0","draw incoming 0","finish","rgba","at incoming 1.25","draw incoming 1.25","finish","rgba"];
    let got:Vec<_>=trace.borrow().iter().filter(|s|s.as_str()!="grids").cloned().collect();
    assert_eq!(got,expected);
    let m:serde_json::Value=serde_json::from_str(&result.stdout).unwrap();
    assert_eq!(m["samples"],2);
    assert_eq!(m["png"],true);
    assert_eq!(result.stdout,fs::read_to_string(dir.0.join("metrics.json")).unwrap());
    let csv=fs::read_to_string(dir.0.join("frames.csv")).unwrap();
    assert!(csv.starts_with(CSV_HEADER));
    let rows:Vec<_>=csv.lines().skip(1).collect();
    assert_eq!(rows.len(),2);
    assert!(rows[0].starts_with("0,0,steady,8,9,0.75,0,"));
    assert!(rows[1].starts_with("1,1.25,steady,8,9,0.75,1.25,"));
    let png=fs::read(dir.0.join("000000.png")).unwrap();
    assert_eq!(&png[..8],b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[16..24],&[0,0,0,64,0,0,0,64]);
}
#[test]
fn benchmark_does_not_read_back_or_write_images(){
    let dir=Temp::new();let trace=Trace::default();
    let result=capture(&dir.options(&["--bench"]),Path::new("r"),|_,_|Ok(Mock{trace:trace.clone(),fail:""})).unwrap();
    assert!(!trace.borrow().iter().any(|s|s=="rgba"||s=="grids"));
    assert!(!dir.0.join("000000.png").exists());
    assert!(!dir.0.join("000000.grid").exists());
    assert!(dir.0.join("frames.csv").exists());
    assert_eq!(serde_json::from_str::<serde_json::Value>(&result.stdout).unwrap()["png"],false);
}
#[test]
fn late_options_do_not_mask_earlier_errors(){
    for (fails,t,c,want,calls) in [
        ("open","bad","bad",CliError::Runtime("open failure".into()),vec!["open previous"]),
        ("","bad","bad",CliError::Invalid("Invalid time 'bad'".into()),vec!["open previous"]),
        ("at","0","bad",CliError::Runtime("decode failure".into()),vec!["open previous","at previous 0"]),
        ("","0","bad",CliError::Invalid("Expected integer in 8..1024, got 'bad'".into()),vec!["open previous","at previous 0"]) ]{
        let dir=Temp::new();let trace=Trace::default();
        let result=capture(&dir.options(&["--from","previous","--old-time",t,"--old-cols",c]),
            Path::new("r"),|_,_|Ok(Mock{trace:trace.clone(),fail:fails}));
        assert_eq!(result,Err(want));assert_eq!(*trace.borrow(),calls);
        assert_eq!(fs::read_to_string(dir.0.join("frames.csv")).unwrap(),CSV_HEADER);
    }
}
