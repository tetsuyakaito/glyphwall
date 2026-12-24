// Compiled in the cloud; real-display branch is intentionally not executed there.
#[cfg(not(feature = "mock"))]
fn main() -> Result<(), String> {
    if !std::env::args_os()
        .skip(1)
        .any(|x| x == "--connect-display")
    {
        return Ok(());
    }
    let mut x = glyphfall_x11::X11::connect(glyphfall_x11::desktop_egl::DesktopEgl::default())?;
    for o in x.outputs().collect::<Vec<_>>() {
        println!("{} {}x{}", String::from_utf8_lossy(&o.name), o.w, o.h);
        x.begin(&o.name)?;
        x.present(&o.name)?;
    }
    x.dispatch(-1, 0)
}
#[cfg(feature = "mock")]
fn main() {}
