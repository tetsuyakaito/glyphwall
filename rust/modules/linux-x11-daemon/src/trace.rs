// SPDX-License-Identifier: GPL-3.0-or-later
//! The optional trace is an observer. Only failure to open it can stop the daemon.
use std::{fs::File, io::{BufWriter, Write}, path::Path};

pub(super) struct Frame<'a> {
    pub output: &'a str,
    pub id: u64,
    pub elapsed: f64,
    pub phase: &'a str,
    pub pts: f64,
    pub interval_ms: f64,
    pub submit_ms: f64,
    pub swap_ms: f64,
    pub missed: i32,
}

pub(super) struct Trace<W: Write> { writer: Option<BufWriter<W>> }

impl Trace<File> {
    pub fn open(path: &Path) -> Result<Self,String> {
        let file = File::create(path).map_err(|_| "Cannot open GLYPHFALL_TRACE".to_owned())?;
        Ok(Self::new(BufWriter::new(file)))
    }
}

impl<W: Write> Trace<W> {
    fn new(writer: BufWriter<W>) -> Self {
        let mut trace = Self { writer: Some(writer) };
        trace.write(|w| writeln!(w, "output,id,seconds,phase,pts,interval_ms,submit_ms,swap_ms,missed"));
        trace
    }

    fn write(&mut self, emit: impl FnOnce(&mut BufWriter<W>) -> std::io::Result<()>) {
        if self.writer.as_mut().is_some_and(|w| emit(w).is_err()) {
            // std::ofstream latches failure: discard the uncommitted tail without retrying on drop.
            if let Some(writer) = self.writer.take() { let _ = writer.into_parts(); }
        }
    }

    pub fn frame(&mut self, f: Frame<'_>) {
        self.write(|w| {
            // std::quoted escapes only its delimiter and escape character. It does not JSON-encode.
            w.write_all(b"\"")?;
            for part in f.output.split_inclusive(['\\', '"']) {
                if let Some(body) = part.strip_suffix(['\\', '"']) {
                    w.write_all(body.as_bytes())?;
                    w.write_all(b"\\")?;
                    w.write_all(&part.as_bytes()[body.len()..])?;
                } else {
                    w.write_all(part.as_bytes())?;
                }
            }
            writeln!(w, "\",{},{},{},{},{},{},{},{}", f.id, number(f.elapsed), f.phase, number(f.pts),
                     number(f.interval_ms), number(f.submit_ms), number(f.swap_ms), f.missed)
        });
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
    use super::*;
    use std::{cell::Cell, io, rc::Rc};

    fn sample() -> Frame<'static> {
        Frame { output: "newline\n tab\t backslash\\ quote\" 夜", id: 7, elapsed: 1.234567890123,
                phase: "steady", pts: 0.00001234567890123, interval_ms: -0.0, submit_ms: 8.0,
                swap_ms: 9999999999.999, missed: 0 }
    }

    #[test]
    fn header_rows_and_linux_quoting() {
        let mut trace = Trace::new(BufWriter::new(Vec::new()));
        trace.frame(sample());
        let bytes=trace.writer.unwrap().into_inner().unwrap();
        assert_eq!(String::from_utf8(bytes).unwrap(),concat!(
            "output,id,seconds,phase,pts,interval_ms,submit_ms,swap_ms,missed\n",
            "\"newline\n tab\t backslash\\\\ quote\\\" 夜\",7,1.23456789,steady,1.23456789e-05,-0,8,1e+10,0\n"));
    }

    struct FailsAt { calls: Rc<Cell<usize>>, at:usize }
    impl Write for FailsAt {
        fn write(&mut self, bytes:&[u8])->io::Result<usize>{
            let n=self.calls.get()+1; self.calls.set(n);
            if n>=self.at { Err(io::Error::other("full")) } else { Ok(bytes.len()) }
        }
        fn flush(&mut self)->io::Result<()>{Ok(())}
    }

    #[test]
    fn header_or_later_failure_is_nonfatal_and_latched() {
        for at in [1,4] {
            let calls=Rc::new(Cell::new(0));
            let mut t=Trace::new(BufWriter::with_capacity(1,FailsAt{calls:calls.clone(),at}));
            for _ in 0..20 { t.frame(sample()); }
            assert!(t.writer.is_none()); drop(t); assert_eq!(calls.get(),at);
        }
    }
}
