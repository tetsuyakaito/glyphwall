// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure planning for the original Glyphfall `capture` command; files, GL and
//! media decoding belong to its caller.
use glyphwall_cli::CliError;
use glyphwall_settings::{integer, number, parse_settings, Effect, Options, Settings};

pub type Result<T> = std::result::Result<T, CliError>;

pub const CSV_HEADER: &str = "index,seconds,phase,a,b,mix,pts,decode_ms,render_ms\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct CapturePlan {
    pub size: Size,
    pub settings: Settings,
    pub times: Vec<f64>,
    pub directory: String,
    pub incoming_path: String,
    pub previous: Option<Previous>,
    pub bench: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Previous {
    /// Open this decoder first; C++ reports open failures before old-time errors.
    pub path: String,
    time: String,
    cols: Option<String>,
    mono: bool,
}
impl Previous {
    /// Call only after the previous decoder has opened successfully.
    pub fn time(&self) -> Result<f64> {
        number(&self.time, 0.0, 86400.0).map_err(CliError::Invalid)
    }
    /// Call only after decoding the previous frame at `time()` succeeded.
    pub fn settings(&self, mut incoming: Settings) -> Result<Settings> {
        incoming.effect = Effect::None;
        if let Some(cols) = &self.cols {
            incoming.cols = integer(cols, 8, 1024).map_err(CliError::Invalid)?;
        }
        if self.mono {
            incoming.mono = true;
        }
        Ok(incoming)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameFiles {
    pub png: String,
    pub grid: Option<String>,
}
impl CapturePlan {
    /// Parse preflight first. No filesystem action and no previous-frame option
    /// validation takes place here. A renderer should then create its output
    /// directory and CSV, create its offscreen scene, and only then work with
    /// `previous` (if provided), in the sequence documented on its methods.
    pub fn preflight(options: &Options) -> Result<Self> {
        let o = options;
        if !o.has("to") || !o.has("dir") || !o.paths.is_empty() {
            return Err(CliError::Runtime(
                "capture requires --to FILE --dir DIRECTORY".to_owned()
            ));
        }

        let (w, h) = o.get("size", "1920x1080")
            .split_once('x')
            .ok_or_else(|| CliError::Runtime("Expected --size WIDTHxHEIGHT".to_owned()))?;
        let size = Size {
            width: integer(w, 64, 8192).map_err(CliError::Invalid)?,
            height: integer(h, 64, 8192).map_err(CliError::Invalid)?,
        };
        if size.width > 4 * size.height || size.height > 4 * size.width {
            return Err(CliError::Runtime("Unsupported aspect ratio".to_owned()));
        }

        let settings = parse_settings(&o.values, Settings::default()).map_err(CliError::Invalid)?;
        let times = if o.has("times") {
            // std::getline does not emit a final empty field after a delimiter.
            let mut times = Vec::new();
            for item in o.get("times", "").split_terminator(',') {
                times.push(number(item, 0.0, 86400.0).map_err(CliError::Invalid)?);
            }
            if times.is_empty() || times.windows(2).any(|s| s[0] > s[1]) {
                return Err(CliError::Runtime(
                    "Use sorted comma-separated --times in seconds".to_owned(),
                ));
            }
            times
        } else {
            let end = number(o.get("seconds", "5.7"), 0.0, 3600.0)
                .map_err(CliError::Invalid)?;
            let stop = ((end * f64::from(settings.fps)) + 1e-6) as usize;
            (0..=stop).map(|i| i as f64 / f64::from(settings.fps)).collect()
        };

        Ok(Self {
            size,
            settings,
            times,
            directory: o.get("dir", "").to_owned(),
            incoming_path: o.get("to", "").to_owned(),
            previous: o.has("from").then(|| Previous {
                path: o.get("from", "").to_owned(),
                time: o.get("old-time", "0").to_owned(),
                cols: o.has("old-cols").then(|| o.get("old-cols", "").to_owned()),
                mono: o.has("old-mono"),
            }),
            bench: o.has("bench"),
        })
    }

    /// Names only. Set `dump_grids` to whether GLYPHFALL_DUMP_GRIDS exists
    /// (the original treats even an empty environment variable as enabled).
    pub fn frame_files(&self, index: usize, dump_grids: bool) -> Option<FrameFiles> {
        if self.bench {
            return None;
        }
        let stem = format!("{index:06}");
        Some(FrameFiles {
            png: format!("{stem}.png"),
            grid: dump_grids.then(|| format!("{stem}.grid")),
        })
    }

    pub fn frame_budget_ms(&self) -> f64 {
        1000.0 / f64::from(self.settings.fps)
    }
}
