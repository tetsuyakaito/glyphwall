// SPDX-License-Identifier: GPL-3.0-or-later
#[cfg(all(windows, target_arch = "x86_64"))]
fn main() {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect::<Result<Vec<_>, _>>();
    let result = match args {
        Ok(args) => glyphfall_windows_cli::run(&args),
        Err(_) => glyphwall_cli::Output::from_error(glyphwall_cli::CliError::Runtime(
            "Expected Unicode arguments".into(),
        )),
    };
    print!("{}", result.stdout);
    eprint!("{}", result.stderr);
    std::process::exit(result.code);
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn main() {
    eprintln!("The native Glyphfall Windows CLI requires Windows x64.");
    std::process::exit(1);
}
