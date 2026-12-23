use serde_json::Value;
// nlohmann dumps floating values before integer validation. This is observable in CLI errors.
fn float_text(value: f64) -> String {
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.0"
        } else {
            "0.0"
        }
        .into();
    }
    let (digits, exponent) = crate::grisu::digits(value.abs());
    let len = digits.len() as i32;
    let k = len + exponent;
    let mut out = if value < 0.0 {
        "-".to_owned()
    } else {
        String::new()
    };
    if len <= k && k <= 15 {
        out.push_str(&digits);
        out.extend(std::iter::repeat_n('0', (k - len) as usize));
        out.push_str(".0");
    } else if 0 < k && k <= 15 {
        out.push_str(&digits[..k as usize]);
        out.push('.');
        out.push_str(&digits[k as usize..]);
    } else if -4 < k && k <= 0 {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', (-k) as usize));
        out.push_str(&digits);
    } else {
        out.push_str(&digits[..1]);
        if len > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push_str(&format!("e{:+03}", k - 1));
    }
    out
}
pub fn dump(v: &Value) -> String {
    match v {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                return i.to_string();
            }
            if let Some(u) = n.as_u64() {
                return u.to_string();
            }
            n.as_f64().map(float_text).unwrap_or_else(|| n.to_string())
        }
        Value::Array(a) => format!("[{}]", a.iter().map(dump).collect::<Vec<_>>().join(",")),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}:{}", serde_json::to_string(k).unwrap(), dump(v)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        _ => v.to_string(),
    }
}
