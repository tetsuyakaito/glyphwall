// SPDX-License-Identifier: GPL-3.0-or-later
//! Links the native client and listener paths without running them in cloud CI.
#[cfg(windows)]
fn main() {
    use glyphfall_wire::{win_client, win_listener::PipeListener};
    use std::os::windows::io::AsRawHandle;
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Opt in explicitly; running the cross-link probe with no args never opens
    // or alters a live daemon on Windows.
    if args.first().is_some_and(|arg| arg == "--listen-explicitly") {
        let listener = PipeListener::bind(|args| {
            if args.as_slice() != ["status"] {
                return Err("Only status is supported".into());
            }
            Ok(("status".into(), ()))
        })
        .expect("bind");
        let event = listener.ready_event().as_raw_handle();
        if unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(event, 5000) } == 0 {
            if let Some(request) = listener.accept_one().expect("accept") {
                request.peer.reply_json(&serde_json::json!({"ok":true}));
            }
        }
    } else if args.first().is_some_and(|arg| arg == "--client-explicitly") {
        println!(
            "{}",
            win_client::request(&["status".into()], 5000).expect("request")
        );
    }
}
#[cfg(not(windows))]
fn main() {}
