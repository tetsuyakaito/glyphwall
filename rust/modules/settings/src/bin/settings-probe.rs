use glyphwall_settings::*;
use serde_json::{json, Value};
use std::io::{self, BufRead};
fn run(data: &Value) -> Result<Value> {
    Ok(match data[0].as_str().unwrap_or("") {
        "config" => serialize_settings(&parse_config(&data[1])?),
        "overlay" => serialize_settings(&parse_settings(&data[2], parse_config(&data[1])?)?),
        "args" | "windows" => {
            let a: Vec<_> = data[1]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            let o = Options::parse_for(&a, data[0] == "windows")?;
            json!({"command":o.command,"paths":o.paths,"values":o.values,"settings":serialize_settings(&parse_settings(&o.values,Settings::default())?)})
        }
        "number" => {
            let v = number(
                data[1].as_str().unwrap(),
                data[2].as_f64().unwrap(),
                data[3].as_f64().unwrap(),
            )?;
            json!(v.to_bits())
        }
        "integer" => json!(integer(
            data[1].as_str().unwrap(),
            data[2].as_i64().unwrap() as i32,
            data[3].as_i64().unwrap() as i32
        )?),
        _ => return Err("Invalid probe case".into()),
    })
}
fn main() {
    for line in io::stdin()
        .lock()
        .lines()
        .map_while(std::result::Result::ok)
    {
        let data: Value = serde_json::from_str(&line).unwrap();
        println!(
            "{}",
            match run(&data) {
                Ok(v) => json!({"ok":v}),
                Err(e) => json!({"error":e}),
            }
        );
    }
}
