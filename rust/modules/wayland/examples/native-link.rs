fn main() -> Result<(), String> {
    if !std::env::args_os()
        .skip(1)
        .any(|x| x == "--connect-display")
    {
        return Ok(());
    }
    let mut w = glyphfall_wayland::Wayland::connect()?;
    for o in w.outputs().collect::<Vec<_>>() {
        println!("{} {}x{} {}", o.name, o.size.w, o.size.h, o.ready);
        if std::env::args_os()
            .skip(1)
            .any(|x| x == "--present-test-window")
        {
            w.begin(&o.name)?;
            w.present(&o.name)?;
        }
    }
    w.dispatch(-1, 0)
}
