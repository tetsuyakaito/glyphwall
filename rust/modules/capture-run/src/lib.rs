// SPDX-License-Identifier: GPL-3.0-or-later
//! Run Glyphfall offscreen capture with an injected decoder/renderer backend.
mod png;
mod process;
use glyphwall_capture::{CapturePlan, Size, CSV_HEADER};
use glyphwall_cli::{CliError, Output};
use glyphwall_settings::{Options, Settings};
use serde_json::json;
use std::{
    env, fs,
    io::{BufWriter, Write},
    path::Path,
    time::Instant,
};

pub type Result<T> = std::result::Result<T, CliError>;

pub struct Stage {
    pub phase: String,
    pub a: i32,
    pub b: i32,
    pub mix: f32,
}

pub struct Graphics {
    pub backend: &'static str,
    pub gpu: String,
    pub gl: String,
}

/// Every read frame owns or references its decoded storage. Reuse the same
/// picture identity across hold intervals so render analysis can reuse caches.
pub trait Backend {
    type Decoder;
    type Frame;
    fn open_decoder(&mut self, path: &Path) -> Result<Self::Decoder>;
    fn at(&mut self, decoder: &mut Self::Decoder, seconds: f64) -> Result<Self::Frame>;
    fn presentation_seconds(frame: &Self::Frame) -> f64;
    fn handoff(&mut self, frame: &Self::Frame, settings: Settings) -> Result<()>;
    fn draw(&mut self, frame: &Self::Frame, elapsed: f64) -> Result<()>;
    fn finish(&mut self);
    fn stage(&self) -> Stage;
    fn graphics(&self) -> Graphics;
    /// Straight RGBA8 in top-down order, since the staging surface's raw GL
    /// readback is bottom-up and is not directly suitable for this encoder.
    fn read_rgba(&mut self) -> Result<Vec<u8>>;
    /// Native-endian i32 dimensions and optional RGBA32F bytes for each of
    /// the old/a/b grids, in that order, as in the C++ diagnostic.
    fn read_grids(&mut self) -> Result<Vec<u8>>;
}

pub fn runtime_error(e: impl std::fmt::Display) -> CliError {
    CliError::Runtime(e.to_string())
}

fn milliseconds(since: Instant, until: Instant) -> f64 {
    until.duration_since(since).as_secs_f64() * 1000.0
}

fn nearest_rank(values: &[f64], percentile: f64) -> f64 {
    values[(values.len() as f64 * percentile).ceil() as usize - 1]
}

fn write_artifact(path: &Path, b: &[u8]) -> Result<()> {
    fs::write(path, b).map_err(|e| runtime_error(format!("{}: {e}",path.display())))
}

/// Run from a parsed command. This does not print unconditionally; pass its
/// output back to the same CLI dispatcher that prints errors and exit codes.
pub fn capture<B: Backend>(
    options: &Options,
    root: &Path,
    setup: impl FnOnce(&Path, Size) -> Result<B>,
) -> Result<Output> {
    capture_to(options, root, None, setup)
}

/// Preserve a native Unix output path when its OS spelling cannot fit in a String.
pub fn capture_to<B: Backend>(
    options: &Options,
    root: &Path,
    native_directory: Option<&Path>,
    setup: impl FnOnce(&Path, Size) -> Result<B>,
) -> Result<Output> {
    let plan = CapturePlan::preflight(options)?;
    let dir = native_directory.unwrap_or_else(|| Path::new(&plan.directory));
    fs::create_dir_all(dir).map_err(runtime_error)?;
    let mut csv = BufWriter::new(fs::File::create(dir.join("frames.csv")).map_err(runtime_error)?);
    csv.write_all(CSV_HEADER.as_bytes()).map_err(runtime_error)?;

    let mut backend = setup(root, plan.size)?;
    if let Some(previous) = &plan.previous {
        let mut decoder = backend.open_decoder(Path::new(&previous.path))?;
        let frame = backend.at(&mut decoder, previous.time()?)?;
        let settings = previous.settings(plan.settings)?;
        backend.handoff(&frame, settings)?;
        backend.draw(&frame, 0.0)?;
    }
    let mut decoder = backend.open_decoder(Path::new(&plan.incoming_path))?;
    let first = backend.at(&mut decoder, 0.0)?;
    backend.handoff(&first, plan.settings)?;
    // The scene and decoder own what they need. Do not pin the first
    // video's RGBA allocation for the rest of the capture.
    drop(first);
    backend.finish();

    let mut costs = Vec::with_capacity(plan.times.len());
    let mut decodes = Vec::with_capacity(plan.times.len());
    let mut missed = 0;
    let start = Instant::now();
    let cpu = process::cpu_seconds()?;
    for (i, &seconds) in plan.times.iter().enumerate() {
        let t0 = Instant::now();
        let frame = backend.at(&mut decoder, seconds)?;
        let t1 = Instant::now();
        backend.draw(&frame, seconds)?;
        backend.finish();
        let t2 = Instant::now();

        let (decode, render) = (milliseconds(t0,t1), milliseconds(t1,t2));
        costs.push(render);
        decodes.push(decode);
        if milliseconds(t0,t2) > plan.frame_budget_ms() {
            missed += 1;
        }
        let st = backend.stage();
        let pts = B::presentation_seconds(&frame);
        writeln!(csv, "{i},{},{},{},{},{},{},{},{}",
            process::number(seconds), st.phase, st.a, st.b,
            process::number(f64::from(st.mix)),process::number(pts),
            process::number(decode),process::number(render)).map_err(runtime_error)?;

        if let Some(files) = plan.frame_files(i, env::var_os("GLYPHFALL_DUMP_GRIDS").is_some()) {
            let png_path = dir.join(files.png);
            let data = backend.read_rgba()?;
            let png = png::encode(plan.size,&data)
                .map_err(|e| runtime_error(format!("{}: {e}",png_path.display())))?;
            write_artifact(&png_path,&png)?;
            if let Some(name) = files.grid {
                write_artifact(&dir.join(name),&backend.read_grids()?)?;
            }
        }
    }

    let wall = milliseconds(start,Instant::now());
    costs.sort_unstable_by(f64::total_cmp);
    decodes.sort_unstable_by(f64::total_cmp);
    let gfx = backend.graphics();
    let cpu_delta = process::cpu_seconds()? - cpu;
    let rss = process::peak_kib()?;
    let result = json!({
        "backend":gfx.backend, "gpu":gfx.gpu, "gl":gfx.gl,
        "samples":plan.times.len(), "cpu_percent":100000.0 * cpu_delta / wall, "wall_ms":wall,
        "max_rss_kib":rss, "over_budget":missed,
        "render_p50_ms":nearest_rank(&costs,0.5), "render_p95_ms":nearest_rank(&costs,0.95),
        "decode_p50_ms":nearest_rank(&decodes,0.5), "decode_p95_ms":nearest_rank(&decodes,0.95),
        "png":!plan.bench
    });
    let stdout = format!("{}\n",serde_json::to_string_pretty(&result).map_err(runtime_error)?);
    // The original metrics ofstream deliberately has no exceptions enabled.
    let _ = fs::write(dir.join("metrics.json"),stdout.as_bytes());
    csv.flush().map_err(runtime_error)?;
    Ok(Output::ok(stdout))
}
