// SPDX-License-Identifier: GPL-3.0-or-later
#[cfg(all(windows, target_pointer_width = "64"))]
fn main() -> Result<(), String> {
    use glyphfall_win_present::{native::BgraFrame, Presentation};
    let mut d = Presentation::desktop()?;
    if std::env::args_os().nth(1).is_some() {
        d.begin();
        let size = d.outputs().size;
        if let Some((_, len)) = glyphfall_win_present::DibHeader::for_bgra(size) {
            let black = vec![0; len];
            d.submit(size, BgraFrame::Bytes(&black))?;
            d.present();
        }
        unsafe { d.dispatch(0, 0) }?;
        d.hide();
    }
    Ok(())
}
#[cfg(not(all(windows, target_pointer_width = "64")))]
fn main() {}
