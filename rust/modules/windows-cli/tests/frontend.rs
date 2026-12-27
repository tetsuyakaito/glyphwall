// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_windows_cli::{client_with, dispatch, CONTROL_TIMEOUT_MS, VERSION};
use glyphwall_cli::{help, CliError, Output, Platform};
use glyphwall_settings::Options;
use serde_json::json;
use std::path::PathBuf;
fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).into()).collect()
}
fn root() -> Result<PathBuf, CliError> {
    Ok(PathBuf::from("assets"))
}

#[test]
fn entry_short_circuits_before_options_and_native_calls() {
    for (a, expected) in [
        (v(&[]), help(Platform::Windows).to_owned()),
        (
            v(&["--version", "ignored"]),
            format!("glyphfall {VERSION}\n"),
        ),
        (
            v(&["--version", "--help"]),
            help(Platform::Windows).to_owned(),
        ),
        (
            v(&["set", "--", "--help"]),
            help(Platform::Windows).to_owned(),
        ),
    ] {
        let got = dispatch(
            &a,
            || panic!("resolved root"),
            |_, _| panic!("capture"),
            |_, _| panic!("daemon"),
            |_| panic!("client"),
        );
        assert_eq!(got, Output::ok(expected));
    }
}

#[test]
fn routes_typed_settings_and_backend_codes() {
    let got = dispatch(
        &v(&["capture", "--to", "C:/壁.png", "--size", "800x600"]),
        root,
        |opt, root| {
            assert_eq!(opt.get("to", ""), "C:/壁.png");
            assert_eq!(opt.get("size", ""), "800x600");
            assert_eq!(root.to_string_lossy(), "assets");
            Ok(Output {
                code: 77,
                stdout: "sample".into(),
                stderr: "diagnostic".into(),
            })
        },
        |_, _| panic!("daemon"),
        |_| panic!("client"),
    );
    assert_eq!(
        (got.code, got.stdout.as_str(), got.stderr.as_str()),
        (77, "sample", "diagnostic")
    );
    let got = dispatch(
        &v(&["daemon", "--restore", "--backend", "windows"]),
        root,
        |_, _| panic!("capture"),
        |o, _| {
            assert!(o.has("restore"));
            Ok(Output::ok(""))
        },
        |_| panic!("client"),
    );
    assert_eq!(got, Output::ok(""));
    let got = dispatch(
        &v(&["daemon", "--backend", "diagnostic"]),
        root,
        |_, _| panic!("capture"),
        |_, _| panic!("unsupported backend opened daemon"),
        |_| panic!("client"),
    );
    assert_eq!(got.code, 2);
    assert_eq!(
        got.stderr,
        "glyphfall: Expected backend auto or windows. See --help\n"
    );
}

#[test]
fn relative_unicode_and_boolean_flags_are_forwarded_before_open() {
    let argv = v(&[
        "set",
        "--output",
        "Primary display",
        "--fps",
        "080",
        "--mono",
        "--replay",
        "壁 papers/甲.png",
    ]);
    let out = dispatch(
        &argv,
        root,
        |_, _| panic!(),
        |_, _| panic!(),
        |opts| {
            client_with(
                opts,
                |p| {
                    assert_eq!(p, "壁 papers/甲.png");
                    Ok(format!("C:/under/{p}"))
                },
                |arguments, timeout| {
                    assert_eq!(timeout, CONTROL_TIMEOUT_MS);
                    assert_eq!(
                        arguments,
                        v(&[
                            "set",
                            "--fps",
                            "080",
                            "--mono",
                            "--output",
                            "Primary display",
                            "--replay",
                            "C:/under/壁 papers/甲.png"
                        ])
                    );
                    Ok(json!({"ok":true}))
                },
            )
        },
    );
    assert_eq!(out, Output::ok(""));
    let options = Options::parse_for(&v(&["set", "filename"]), true).unwrap();
    assert_eq!(
        client_with(
            &options,
            |_| Err(CliError::Runtime("cannot absolutize".into())),
            |_, _| panic!("must not open")
        )
        .unwrap_err(),
        CliError::Runtime("cannot absolutize".into())
    );
}

#[test]
fn status_compact_and_pretty_include_final_newline_and_original_numbers() {
    let data = json!({"输出":["壁",{},[],{"mode":"primary","fps":60.0,"tiny":1e-7}],"a":5});
    for (argv,expected) in [
      (v(&["status","--json"]), "{\"a\":5,\"输出\":[\"壁\",{},[],{\"fps\":60.0,\"mode\":\"primary\",\"tiny\":1e-07}]}\n"),
      (v(&["status"]), "{\n  \"a\": 5,\n  \"输出\": [\n    \"壁\",\n    {},\n    [],\n    {\n      \"fps\": 60.0,\n      \"mode\": \"primary\",\n      \"tiny\": 1e-07\n    }\n  ]\n}\n")
    ] {
        let opts=Options::parse_for(&argv,true).unwrap();
        assert_eq!(client_with(&opts, |_|panic!("absolute"),|a,_|{assert_eq!(a,argv);Ok(data.clone())}).unwrap(),Output::ok(expected));
    }
}

#[test]
fn errors_get_original_exit_classes_without_launch_or_retry() {
    let unknown = dispatch(
        &v(&["nonesuch"]),
        || panic!("root for invalid options"),
        |_, _| panic!(),
        |_, _| panic!(),
        |_| panic!(),
    );
    assert_eq!(
        (unknown.code, unknown.stderr.as_str()),
        (2, "glyphfall: Unknown command nonesuch. See --help\n")
    );
    for (reply, msg) in [
        (Ok(json!({"error":"missing\0suffix"})), "missing"),
        (
            Ok(json!({"error":23})),
            "[json.exception.type_error.302] type must be string, but is number",
        ),
        (
            Err(CliError::Runtime(
                "Invalid Glyphfall control endpoint".into(),
            )),
            "Invalid Glyphfall control endpoint",
        ),
        (
            Err(CliError::Runtime("Connect to Glyphfall daemon".into())),
            "Connect to Glyphfall daemon",
        ),
    ] {
        let got = dispatch(
            &v(&["retry"]),
            root,
            |_, _| panic!(),
            |_, _| panic!(),
            |opts| {
                client_with(
                    opts,
                    |_| panic!(),
                    |a, _| {
                        assert_eq!(a, v(&["retry"]));
                        reply
                    },
                )
            },
        );
        assert_eq!(got.code, 1);
        assert_eq!(got.stderr, format!("glyphfall: {msg}\n"));
    }
}
