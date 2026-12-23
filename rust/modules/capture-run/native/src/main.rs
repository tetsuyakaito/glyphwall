// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional standalone native capture binary.
use glyphwall_capture_native::capture;
use glyphwall_cli::{entry, resources::resource_root, CliError, Platform, Route};
use glyphwall_settings::Options;
use std::path::Path;
fn main() {
    let argv: Vec<_> = std::env::args().skip(1).collect();
    let root = option_env!("GLYPHFALL_CAPTURE_DEFAULT_ROOT").unwrap_or(".");
    let out = entry(
        &argv,
        Platform::native(),
        "1.0.3",
        Options::parse,
        || resource_root(Path::new(root)),
        |route, opts, root| {
            if route != Route::Capture {
                return Err(CliError::Runtime(
                    "This standalone recovery binary only supports capture".into(),
                ));
            }
            capture(&opts, &root)
        },
    );
    print!("{}", out.stdout);
    eprint!("{}", out.stderr);
    std::process::exit(out.code);
}
