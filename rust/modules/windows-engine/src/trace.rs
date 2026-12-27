// SPDX-License-Identifier: GPL-3.0-or-later
//! Opt-in original Windows daemon CSV trace. Does not alter scheduler decisions.
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

const PRIMARY_OUTPUT: &str = "Primary display";
const HEADER: &str = "output,id,seconds,phase,pts,interval_ms,submit_ms,swap_ms,missed";
const EOL: &str = if cfg!(windows) { "\r\n" } else { "\n" };

pub(crate) struct Frame<'a> {
    pub id: u64,
    pub elapsed: f64,
    pub phase: &'a str,
    pub pts: f64,
    pub interval_ms: f64,
    pub submit_ms: f64,
    pub swap_ms: f64,
    pub missed: i32,
}

pub(crate) struct Trace(BufWriter<File>);
impl Trace {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut file = BufWriter::new(
            File::create(path).map_err(|_| "Cannot open GLYPHFALL_TRACE".to_owned())?,
        );
        // Like the reference ofstream, only failure to open is fatal. I/O
        // errors after open must not stop playback.
        let _ = write!(file, "{HEADER}{EOL}");
        Ok(Self(file))
    }

    pub fn frame(&mut self, f: Frame<'_>) {
        let _ = write!(
            self.0,
            "\"{PRIMARY_OUTPUT}\",{},{},{},{},{},{},{},{}{EOL}",
            f.id,
            number(f.elapsed),
            f.phase,
            number(f.pts),
            number(f.interval_ms),
            number(f.submit_ms),
            number(f.swap_ms),
            f.missed,
        );
    }
}

// C++ defaultfloat with setprecision(10): 10 significant digits, zeroes
// stripped, scientific only for rounded exponents below -4 or above 9.
// Starting from the rounded mantissa avoids double rounding at the boundary.
fn number(x: f64) -> String {
    if !x.is_finite() {
        return match (x.is_nan(), x.is_sign_negative()) {
            (true, true) => "-nan",
            (true, false) => "nan",
            (false, true) => "-inf",
            (false, false) => "inf",
        }
        .to_owned();
    }
    let scientific = format!("{:.9e}", x.abs());
    let (mantissa, exponent) = scientific.split_once('e').expect("finite float exponent");
    let exponent = exponent.parse::<i32>().expect("finite float exponent");
    let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
    let sign = if x.is_sign_negative() { "-" } else { "" };
    if !(-4..10).contains(&exponent) {
        return format!("{sign}{mantissa}e{exponent:+03}");
    }
    let digits = mantissa.replace('.', "");
    let pivot = exponent + 1;
    if pivot <= 0 {
        format!("{sign}0.{}{digits}", "0".repeat((-pivot) as usize))
    } else {
        let pivot = pivot as usize;
        if pivot >= digits.len() {
            format!("{sign}{digits}{}", "0".repeat(pivot - digits.len()))
        } else {
            format!("{sign}{}.{}", &digits[..pivot], &digits[pivot..])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn defaults_to_ten_significant_digits_and_switches_at_rounded_exponents() {
        for (input, expected) in [
            (0., "0"),
            (-0., "-0"),
            (1.234567890123, "1.23456789"),
            (0.0001234567890123, "0.000123456789"),
            (0.00001234567890123, "1.23456789e-05"),
            (0.00009999999999999, "0.0001"),
            (1_000_000_000., "1000000000"),
            (9_999_999_999.999, "1e+10"),
            (-1.234567890123e203, "-1.23456789e+203"),
        ] {
            assert_eq!(number(input), expected);
        }
    }
}
