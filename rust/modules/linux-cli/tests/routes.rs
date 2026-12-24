// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_linux_cli::{dispatch, run};
use glyphwall_cli::{CliError, Output};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
};
fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|a| a.to_string()).collect()
}
#[test]
fn native_routes_receive_parsed_options_and_resource_root() {
    let examples = [
        (
            vec!["capture", "--to", "a.png", "--dir", "fixture"],
            "capture",
        ),
        (vec!["daemon", "--backend", "wayland"], "daemon"),
        (vec!["daemon", "--backend", "x11"], "daemon"),
        (vec!["daemon"], "daemon"),
        (vec!["status", "--json"], "client"),
        (vec!["set", "a.png"], "client"),
        (
            vec!["playlist", "wallpapers", "--interval-minutes", "2"],
            "client",
        ),
        (vec!["rotation", "--interval-minutes", "0"], "client"),
        (vec!["prev"], "client"),
        (vec!["pause"], "client"),
        (vec!["stop"], "client"),
    ];
    for (argv, expected) in examples {
        let calls = Cell::new(0);
        let root = Path::new("/fixture/resources");
        let out = dispatch(
            &args(&argv),
            || Ok(root.into()),
            |opts, r| {
                assert_eq!(opts.command, "capture");
                assert_eq!(r, root);
                calls.set(calls.get() + 1);
                Ok(Output::ok("capture"))
            },
            |opts, r| {
                assert_eq!(opts.command, "daemon");
                assert_eq!(r, root);
                calls.set(calls.get() + 1);
                Ok(Output::ok("daemon"))
            },
            |opts| {
                assert_eq!(opts.command, argv[0]);
                calls.set(calls.get() + 1);
                Ok(Output::ok("client"))
            },
        );
        assert_eq!(out, Output::ok(expected), "{argv:?}");
        assert_eq!(calls.get(), 1);
    }
}
#[test]
fn help_version_and_invalid_arguments_never_access_resources_or_dispatch() {
    let examples = [
        (vec![], "glyphfall", 0),
        (vec!["--version"], "glyphfall 1.0.3\n", 0),
        (vec!["nonsense", "--", "--help"], "glyphfall", 0),
        (vec!["--version", "--help"], "glyphfall", 0),
        (vec!["nonsense"], "", 2),
    ];
    for (argv, text, code) in examples {
        let args = args(&argv);
        let tested = dispatch(
            &args,
            || panic!("looked up resources for {argv:?}"),
            |_, _| panic!("unexpected capture"),
            |_, _| panic!("unexpected daemon"),
            |_| panic!("unexpected client"),
        );
        assert_eq!(tested.code, code);
        assert!(tested.stdout.contains(text));
        assert_eq!(tested, run(&args));
    }
}
#[test]
fn distinct_lookup_and_backend_failures_propagate() {
    let argv = args(&["status"]);
    let missing = dispatch(
        &argv,
        || Err(CliError::Runtime("resource fixture error".into())),
        |_, _| unreachable!(),
        |_, _| unreachable!(),
        |_| panic!("ran client without resources"),
    );
    assert_eq!(missing.code, 1);
    assert_eq!(missing.stderr, "glyphfall: resource fixture error\n");
    let backend = dispatch(
        &argv,
        || Ok(PathBuf::from("/root")),
        |_, _| unreachable!(),
        |_, _| unreachable!(),
        |_| Err(CliError::Runtime("fixture backend offline".into())),
    );
    assert_eq!(backend.code, 1);
    assert_eq!(backend.stderr, "glyphfall: fixture backend offline\n");
}
