// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_windows_cli::{client_with, dispatch};
use glyphwall_cli::{absolute_utf8, CliError, Output};
use glyphwall_settings::Options;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn route(mode: &str, opts: &Options, root: &Path, code: i32) -> Result<Output,CliError> {
    Ok(Output { code, stderr: "".into(), stdout: format!("{} {}\n", mode, json!({
        "paths":opts.paths, "root":root, "values":opts.values,
    })) })
}
fn main() {
    let a=std::env::args().skip(1).collect::<Vec<_>>();
    let r=dispatch(&a,|| Ok(PathBuf::from("C:/Glyph assets")),
        |o,p| route("capture",o,p,23), |o,p| route("daemon",o,p,24),
        |o| client_with(o,absolute_utf8,|args,ms| {
            eprintln!("mock: {}",json!({"args":args,"ms":ms}));
            if std::env::var_os("MOCK_FAILURE").is_some() {
                return Err(CliError::Runtime("Invalid Glyphfall control endpoint".into()));
            }
            Ok(serde_json::from_str::<Value>(&std::env::var("MOCK_REPLY").unwrap()).unwrap())
        }),
    );
    print!("{}",r.stdout);
    eprint!("{}",r.stderr);
    std::process::exit(r.code);
}
