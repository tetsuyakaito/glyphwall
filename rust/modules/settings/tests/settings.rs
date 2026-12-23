use glyphwall_settings::*;
use serde_json::json;
fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|s| s.to_string()).collect()
}
#[test]
fn defaults_match_serialized_wire_shape() {
    let defaults = Settings::default();
    let v = serialize_settings(&defaults);
    assert_eq!(
        v,
        json!({"direction":"left-to-right","duration-ms":5000,"fit":"cover","fps":60,"max-cols":200,"mono":false,"seed":42,"spaces":false,"start-cols":80,"transition":"fall"})
    );
    assert_eq!(parse_config(&v), Ok(defaults));
}
#[test]
fn live_overlay_changes_only_supplied_fields() {
    let base=parse_config(&json!({"mono":true,"cols":99,"fit":"contain","direction":"right-to-left","transition":"wipe","spaces":true})).unwrap();
    let mut expected = base;
    expected.fps = 23;
    assert_eq!(
        parse_settings(&json!({"fps":"23","output":"eDP-1"}), base),
        Ok(expected)
    );
    expected.cols = 0;
    expected.spaces = false;
    assert_eq!(
        parse_settings(&json!({"fps":23,"cols":"auto","no-spaces":"true"}), base),
        Ok(expected)
    );
    assert_eq!(parse_config(&serialize_settings(&expected)), Ok(expected));
}
#[test]
fn config_rejects_cli_only_flags_and_explicit_auto() {
    for (obj, e) in [
        (json!({"color":true}), "Unknown config key color"),
        (json!({"no-spaces":true}), "Unknown config key no-spaces"),
        (json!({"cols":"auto"}), "Remove cols for Auto"),
    ] {
        assert_eq!(parse_config(&obj).unwrap_err(), e);
    }
    assert_eq!(
        parse_config(&json!({"fit":"bad","ZZ":0})).unwrap_err(),
        "Unknown config key ZZ"
    );
}
#[test]
fn command_scanning_preserves_literal_paths() {
    let o = Options::parse_for(
        &args(&["set", "--fps", "23", "--", "--literal name"]),
        false,
    )
    .unwrap();
    assert_eq!(o.command, "set");
    assert_eq!(o.paths, vec!["--literal name"]);
    assert_eq!(o.values, json!({"fps":"23"}));
    assert_eq!(o.get("seed", "42"), "42");
}
#[test]
fn windows_whitelist_is_scoped() {
    for a in [args(&["retry"]), args(&["daemon", "--restore"])] {
        assert!(Options::parse_for(&a, true).is_ok());
        assert!(Options::parse_for(&a, false).is_err());
    }
    assert!(Options::parse_for(&args(&["retry", "extra"]), true).is_err());
}
#[test]
fn number_accepts_subnormals_but_not_nonzero_values_rounded_to_zero() {
    assert_eq!(number("5e-324", -1., 1.).unwrap().to_bits(), 1);
    assert_eq!(
        number("-0e-999", -1., 1.).unwrap().to_bits(),
        (-0.0f64).to_bits()
    );
    assert!(number("2e-324", -1., 1.).is_err());
    assert!(number("+0", -1., 1.).is_err());
}
#[test]
fn grisu_numeric_diagnostic_spelling() {
    let v = serde_json::from_str(r#"{"seed":18446744073709551616}"#).unwrap();
    assert_eq!(
        parse_config(&v).unwrap_err(),
        "Expected integer in 0..2147483647, got '1.8446744073709552e+19'"
    );
}
