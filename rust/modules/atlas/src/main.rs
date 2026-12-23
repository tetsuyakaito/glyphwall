// Verification binary that calls the same public library functions as the renderer.
use glyphfall_atlas::{abi_probe, make_atlas, strike_width, Typeface};
use std::io::{self, BufWriter, Write};
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("abi") {
        for n in abi_probe() {
            print!("{n} ")
        }
        return Ok(());
    }
    if args.get(1).map(String::as_str) == Some("strike") {
        let mut out = BufWriter::new(io::stdout().lock());
        for w in 1..=8193 {
            for c in [
                1, 2, 3, 7, 11, 16, 31, 32, 64, 80, 96, 100, 143, 192, 200, 256, 511, 640, 8192,
            ] {
                out.write_all(&strike_width(w, c).unwrap().to_le_bytes())
                    .map_err(|e| e.to_string())?;
            }
        }
        return out.flush().map_err(|e| e.to_string());
    }
    let a = make_atlas(
        std::path::Path::new(&args[1]),
        args[2].parse().map_err(|_| "invalid width")?,
    )?;
    let t = Typeface::new(&a);
    let mut out = BufWriter::new(io::stdout().lock());
    fn write(w: &mut impl Write, data: &[u8]) -> Result<(), String> {
        w.write_all(data).map_err(|e| e.to_string())
    }
    for v in [a.cw, a.ch, a.pad] {
        write(&mut out, &(v as u32).to_le_bytes())?;
    }
    write(&mut out, &a.pixels)?;
    for g in a.glyphs {
        for v in [g.ink, g.cx, g.cy].into_iter().chain(g.mask) {
            write(&mut out, &v.to_le_bytes())?
        }
    }
    for row in t.metric {
        for v in row {
            write(&mut out, &v.to_le_bytes())?
        }
    }
    for row in t.shape {
        for v in row {
            write(&mut out, &v.to_le_bytes())?
        }
    }
    for row in t.lookup {
        for v in row {
            write(&mut out, &v.to_le_bytes())?
        }
    }
    out.flush().map_err(|e| e.to_string())
}
