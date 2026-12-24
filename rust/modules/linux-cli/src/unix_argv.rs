// SPDX-License-Identifier: GPL-3.0-or-later
//! POSIX argv is bytes. Preserve unrepresentable octets through the existing
//! ASCII option grammar without ever using a replacement-character filename.
//! Entirely UTF-8 invocations still take the original route without projection.
use glyphwall_cli::{resources::resource_root, CliError, Output};
use glyphwall_settings::Options;
use std::{ffi::{OsStr, OsString}, os::unix::ffi::{OsStrExt, OsStringExt}, path::{Path, PathBuf}};

const ESC: char = '\u{e000}';
const FIRST: u32 = 0xe100;

/// Invalid octets become ESC + a private scalar; escape a literal ESC by
/// doubling it. Valid text otherwise survives unchanged, including U+FFFD.
/// Thus option prefixes, numeric grammar and '--' retain their native meaning.
fn project(s: &OsStr) -> String {
    let mut text = String::new();
    for chunk in s.as_bytes().utf8_chunks() {
        for c in chunk.valid().chars() {
            text.push(c);
            if c == ESC { text.push(ESC); }
        }
        for &b in chunk.invalid() {
            text.push(ESC);
            text.push(char::from_u32(FIRST + u32::from(b)).unwrap());
        }
    }
    text
}

fn bytes(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ESC {
            if chars.peek() == Some(&ESC) { chars.next(); }
            else if let Some(n) = chars.peek().map(|v| *v as u32) {
                if (FIRST..FIRST+256).contains(&n) {
                    chars.next(); out.push((n-FIRST) as u8); continue;
                }
            }
        }
        out.extend_from_slice(c.encode_utf8(&mut [0;4]).as_bytes());
    }
    out
}

// Called only with projected option strings returned by CapturePlan.
fn native_path(p: &Path) -> PathBuf {
    PathBuf::from(OsString::from_vec(bytes(p.to_str().expect("projected CLI option"))))
}

#[path = "unix_json.rs"]
mod unix_json;

// The original Linux Peer::reply calls JSON dump(error_handler_t::replace)
// for requests as well as replies. This lossy conversion is intentional ONLY
// at its existing JSON wire boundary, never for a local file operation.
fn client(o: &Options) -> Result<Output,CliError> {
    let mut wire = o.clone();
    for value in wire.values.as_object_mut().expect("parsed options").values_mut() {
        if let Some(text) = value.as_str() {
            *value = unix_json::wire_text(&bytes(text)).into();
        }
    }
    for text in &mut wire.paths {
        let mut path = native_path(Path::new(text));
        // The pinned implementation converts the absolute native path to JSON,
        // not an already-lossy cwd. Leave normal path lookup and socket errors
        // to the existing client when the cwd is valid or unavailable.
        if path.is_relative() && !path.as_os_str().is_empty() {
            if let Ok(cwd) = std::env::current_dir() {
                if cwd.to_str().is_none() { path = cwd.join(path); }
            }
        }
        *text = unix_json::wire_text(path.as_os_str().as_bytes());
    }
    glyphfall_linux_x11_daemon::commands::client(&wire)
}

pub(super) fn run(args: Vec<OsString>) -> (i32, Vec<u8>, Vec<u8>) {
    if args.iter().all(|a| a.to_str().is_some()) {
        let utf8 = args.into_iter().map(|a| a.into_string().unwrap()).collect::<Vec<_>>();
        let o = glyphfall_linux_cli::run(&utf8);
        return (o.code, o.stdout.into_bytes(), o.stderr.into_bytes());
    }
    let tokens = args.iter().map(|v| project(v)).collect::<Vec<_>>();
    let o = glyphfall_linux_cli::dispatch(&tokens,
        || resource_root(Path::new(option_env!("GLYPHFALL_DEFAULT_ROOT").unwrap_or("."))),
        |opts,root| glyphwall_capture_native::capture_with_native_paths(opts, root, Some(native_path)),
        glyphfall_linux_x11_daemon::commands::daemon,
        client);
    (o.code, o.stdout.into_bytes(), bytes(&o.stderr))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reversible_even_with_literal_escape_replacement_and_all_nonzero_octets() {
        let mut input = format!("{ESC}{}�/夜{ESC}{ESC}",char::from_u32(FIRST+0xff).unwrap()).into_bytes();
        input.extend(1..=255u8);
        assert_eq!(bytes(&project(OsStr::from_bytes(&input))), input);
    }
}
