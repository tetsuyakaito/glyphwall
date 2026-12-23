// SPDX-License-Identifier: GPL-3.0-or-later
use glyphwall_settings::{serialize_settings, Settings};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Stage {
    pub a: i32,
    pub b: i32,
    pub mix: f32,
    pub t: f64,
    pub phase: String,
}
#[derive(Clone, Debug)]
pub struct Playback {
    pub source: String,
    pub id: u64,
    pub settings: Settings,
    /// None denotes a source without an active stream.
    pub still: Option<bool>,
}
#[derive(Clone, Debug, Default)]
pub struct Screen {
    pub size: [i32; 2],
    pub playback: Option<Playback>,
    pub stage: Option<Stage>,
    pub fps: f64,
    pub frames: u64,
    pub late: u64,
    pub present_ms: f64,
    pub picture_pts: Option<f64>,
    pub position: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub screens: BTreeMap<String, Screen>,
    pub backend: String,
    pub gpu: Option<String>,
    pub paused: bool,
    pub manual_paused: bool,
    pub reason: String,
    pub unloaded: bool,
    pub fps_cap: i32,
    pub pending: String,
    pub request_id: u64,
    pub last_error: String,
    pub playlist: String,
    pub playlist_count: usize,
    pub playlist_active: bool,
    pub playlist_index: usize,
    pub playlist_output: String,
    pub interval_minutes: i32,
}
impl Status {
    pub fn snapshot(&self) -> Value {
        let default_stage = Stage::default();
        let outputs = self.screens.iter().map(|(name, s)| {
            let stage = s.stage.as_ref().unwrap_or(&default_stage);
            let width = (f64::from(stage.a).powf(1. - f64::from(stage.mix))
                * f64::from(stage.b).powf(f64::from(stage.mix))).round() as i32;
            let playback = s.playback.as_ref();
            let stream = playback.and_then(|p| p.still);
            let fps = if self.paused || stream.is_none() || (stream == Some(true) && stage.t >= 2.8) {0.} else {s.fps};
            let phase = match (playback, &s.stage) {
                (None, _) => "empty",
                (Some(_), None) => "stopped",
                (Some(_), Some(stage)) => &stage.phase,
            };
            let mut item = json!({
                "output": name, "size":s.size, "source":playback.map_or("", |p|p.source.as_str()),
                "phase":phase,"width":width,"fps":fps, "frames":s.frames,
                "missed_intervals":s.late, "present_ms":s.present_ms,
                "pts":s.picture_pts.unwrap_or(s.position), "id":playback.map_or(0,|p|p.id),
            });
            if let Some(playback) = playback {
                item["settings"] = serialize_settings(&playback.settings);
            }
            item
        }).collect::<Vec<_>>();
        json!({
            "outputs": outputs, "explicit_overrides": true, "live_settings":true,
            "backend":self.backend, "gpu":self.gpu, "paused":self.paused,
            "manual_paused":self.manual_paused, "reason":self.reason, "unloaded":self.unloaded,
            "fps_cap":self.fps_cap,"pending":self.pending,"request_id":self.request_id,
            "last_error":self.last_error,"playlist":self.playlist,"playlist_count":self.playlist_count,
            "playlist_active":self.playlist_active,"playlist_index":self.playlist_index,
            "playlist_output":self.playlist_output, "interval_minutes":self.interval_minutes,
        })
    }
}
