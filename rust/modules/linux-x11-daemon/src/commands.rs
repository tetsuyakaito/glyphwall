// SPDX-License-Identifier: GPL-3.0-or-later
//! Native Wayland/X11 daemon and Linux client entry points shared by launchers.
use crate::{Host, NativeHost, Runtime};
use glyphfall_linux_client_bridge::{execute, Reply};
use glyphfall_linux_daemon_control::daemon_with_factory;
use glyphfall_linux_headless_engine::Mode;
use glyphfall_offscreen::gl::Offscreen;
use glyphwall_cli::{CliError, Output};
use glyphwall_settings::Options;
use std::{cell::OnceCell, path::Path};

pub fn daemon(options: &Options, root: &Path) -> Result<Output, CliError> {
    // This token borrows the one display context from the chosen host.
    let context = OnceCell::new();
    daemon_with_factory(
        options,
        root,
        |name, root, defaults| {
            let host = NativeHost::connect(name)?;
            context
                .set(unsafe { Offscreen::borrow_current()? })
                .map_err(|_| "A renderer context is already registered")?;
            let mut engine = Runtime::new(
                host,
                context.get().expect("registered context"),
                root.to_path_buf(),
                defaults,
                Mode::Prefetch,
            );
            if let Some(file) = std::env::var_os("GLYPHFALL_TRACE") {
                engine.open_trace(file.into())?;
            }
            if let Err(e) = engine.engine.configure_xdg_playlist() {
                engine.engine.last_error = e;
            }
            Ok(engine)
        },
        |e| eprintln!("glyphfall: {} / {}", e.host.name(), e.renderer_name()),
    )
    .map_err(CliError::Runtime)?;
    Ok(Output::ok(""))
}

pub fn client(options: &Options) -> Result<Output, CliError> {
    match execute(options)? {
        Reply::Quiet => Ok(Output::ok("")),
        Reply::Status { data, compact } => {
            let text = if compact {
                serde_json::to_string(&data)
            } else {
                serde_json::to_string_pretty(&data)
            }
            .map_err(|e| CliError::Runtime(e.to_string()))?;
            Ok(Output::ok(format!("{text}\n")))
        }
    }
}
