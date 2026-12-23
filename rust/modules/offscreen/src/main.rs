use glyphfall_offscreen::{gl::Offscreen, shaders::Programs};
fn run() -> Result<(), String> {
    let root = std::env::args_os()
        .nth(1)
        .ok_or("usage: glyphfall-offscreen ROOT")?;
    let ctx = Offscreen::new()?;
    let programs = Programs::new(&ctx, std::path::Path::new(&root))?;
    assert!(programs.all_linked());
    println!("6 linked: premultiply analyze still fall wipe refine");
    println!("{}", ctx.version());
    println!("{}", ctx.renderer());
    Ok(())
}
fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        std::process::exit(1)
    }
}
