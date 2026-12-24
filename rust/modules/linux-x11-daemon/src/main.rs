// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional standalone Linux daemon/client launcher.
use glyphfall_linux_x11_daemon::commands;
use glyphwall_cli::{entry, resources::resource_root, CliError, Platform, Route};
use glyphwall_settings::Options;
use std::path::Path;
fn main() {
    let argv = std::env::args().skip(1).collect::<Vec<_>>();
    let result = entry(
        &argv,
        Platform::Linux,
        "1.0.3",
        Options::parse,
        || {
            resource_root(Path::new(
                option_env!("GLYPHFALL_DEFAULT_ROOT").unwrap_or("."),
            ))
        },
        |route, opts, root| match route {
            Route::Daemon => commands::daemon(&opts, &root),
            Route::Client => commands::client(&opts),
            Route::Capture => Err(CliError::Runtime(
                "Use the separate native capture launcher for offscreen capture".into(),
            )),
        },
    );
    print!("{}", result.stdout);
    eprint!("{}", result.stderr);
    std::process::exit(result.code);
}
