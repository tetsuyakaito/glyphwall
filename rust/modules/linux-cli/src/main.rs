// SPDX-License-Identifier: GPL-3.0-or-later
mod unix_argv;

use std::io::Write;
fn main() {
    let (code, stdout, stderr) = unix_argv::run(std::env::args_os().skip(1).collect());
    if std::io::stdout().lock().write_all(&stdout).is_err()
        || std::io::stderr().lock().write_all(&stderr).is_err() {
        std::process::exit(1);
    }
    std::process::exit(code);
}
