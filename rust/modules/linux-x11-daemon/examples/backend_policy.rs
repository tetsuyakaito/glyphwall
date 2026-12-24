// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_linux_x11_daemon::native_host::connect_selected;
fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    let mut seen = Vec::new();
    let pick = connect_selected(
        &args[1],
        std::env::var_os("WAYLAND_DISPLAY").is_some(),
        std::env::var_os("WAYLAND_SOCKET").is_some(),
        |kind| {
            let name = kind.name();
            seen.push(name);
            if args[2] == name {
                Err(format!("Mock {name} refused"))
            } else {
                Ok(name)
            }
        },
    );
    println!(
        "{}|{}",
        pick.map(str::to_owned)
            .unwrap_or_else(|e| format!("ERR:{e}")),
        seen.join(",")
    );
}
