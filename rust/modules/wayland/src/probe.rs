use glyphfall_wayland::Wayland;
use std::io::{self, Write};
extern "C" {
    fn mock_fixture(s: i32);
    fn mock_phase(s: i32);
}
fn phase(s: i32) {
    io::stdout().flush().unwrap();
    unsafe {
        mock_phase(s);
    }
}
fn snapshot(w: &Wayland) {
    for o in w.outputs() {
        println!(
            "output {} {} {} {}",
            o.name,
            o.size.w,
            o.size.h,
            i32::from(o.ready)
        );
    }
    io::stdout().flush().unwrap();
}
fn run(s: i32) -> Result<(), String> {
    let mut w = Wayland::connect()?;
    snapshot(&w);
    w.begin("eDP-1")?;
    if s == 7 {
        phase(7);
    }
    w.present("eDP-1")?;
    snapshot(&w);
    phase(1);
    w.dispatch(55, 31)?;
    snapshot(&w);
    w.begin("WL-9")?;
    w.present("WL-9")?;
    snapshot(&w);
    for p in [2, 3, 4] {
        phase(p);
        w.dispatch(55, 31)?;
        snapshot(&w);
    }
    w.begin("WL-9")?;
    w.present("WL-9")?;
    phase(5);
    w.dispatch(55, 31)?;
    snapshot(&w);
    Ok(())
}
fn main() {
    let s = std::env::args().nth(1).unwrap().parse::<i32>().unwrap();
    unsafe {
        mock_fixture(s);
    }
    if let Err(e) = run(s) {
        println!("error {e}");
    }
}
