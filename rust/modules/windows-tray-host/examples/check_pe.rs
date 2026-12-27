// SPDX-License-Identifier: GPL-3.0-or-later
// Link-reference only: this executable does not call the Windows host.
#[cfg(windows)]
fn reference_symbols(mode: glyphfall_windows_tray_host::Mode) {
    use glyphfall_windows_tray_host::{notify_picker, Notice, Status, WindowsTray};
    if let Ok(Some(tray)) = WindowsTray::start(mode) {
        tray.update(Status::default());
        let _ = tray.take_command();
        drop(tray);
    }
    let _ = notify_picker(Notice::Show);
    let _ = notify_picker(Notice::Exit { wait: true });
}

fn main() {
    #[cfg(windows)]
    std::hint::black_box(reference_symbols as fn(glyphfall_windows_tray_host::Mode));
}
