// SPDX-License-Identifier: GPL-3.0-or-later
#[cfg(all(windows, target_arch = "x86_64"))]
fn main() {
    if let Err(error) = glyphfall_windows_daemon::windows::run() {
        eprintln!("glyphfall: {error}");
        std::process::exit(1);
    }
}
#[cfg(not(all(windows, target_arch = "x86_64")))]
fn main() {
    eprintln!("The native Glyphfall Windows daemon requires Windows x64.");
    std::process::exit(1);
}
