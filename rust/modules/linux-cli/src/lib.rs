// SPDX-License-Identifier: GPL-3.0-or-later
//! Unified Linux CLI. The dispatch routes reuse the original per-feature crates.
use glyphwall_cli::{entry, resources::resource_root, CliError, Output, Platform, Route};
use glyphwall_settings::Options;
use std::path::{Path, PathBuf};

pub const VERSION: &str = "1.0.3";

/// Pass real or test-only feature handlers through the identical front-end.
pub fn dispatch(
    argv: &[String],
    root: impl FnOnce() -> Result<PathBuf, CliError>,
    capture: impl FnOnce(&Options, &Path) -> Result<Output, CliError>,
    daemon: impl FnOnce(&Options, &Path) -> Result<Output, CliError>,
    client: impl FnOnce(&Options) -> Result<Output, CliError>,
) -> Output {
    entry(
        argv,
        Platform::Linux,
        VERSION,
        Options::parse,
        root,
        |route, opts, root| match route {
            Route::Capture => capture(&opts, &root),
            Route::Daemon => daemon(&opts, &root),
            Route::Client => client(&opts),
        },
    )
}

/// CLI entry for the Linux executable, with resource lookup after validated
/// arguments and no native work for help/version/invalid commands.
pub fn run(argv: &[String]) -> Output {
    dispatch(
        argv,
        || {
            resource_root(Path::new(
                option_env!("GLYPHFALL_DEFAULT_ROOT").unwrap_or("."),
            ))
        },
        glyphwall_capture_native::capture,
        glyphfall_linux_x11_daemon::commands::daemon,
        glyphfall_linux_x11_daemon::commands::client,
    )
}
