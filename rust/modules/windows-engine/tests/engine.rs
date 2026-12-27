// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_primary_engine::*;
use std::{cell::Cell, path::Path, rc::Rc};
type Frame = (usize, f64);
struct MockScene {
    stage: f64,
    id: usize,
    effect: Effect,
}
struct Mock {
    opens: Vec<(String, f64)>,
    draws: Vec<(usize, f64)>,
    hand: Vec<(usize, Effect)>,
    fails_restore: bool,
    wait: bool,
    stills: bool,
    fail_gpu: bool,
    draw_cost: Option<(Rc<Cell<Stamp>>, Stamp)>,
}
impl Default for Mock {
    fn default() -> Self {
        Self {
            opens: vec![],
            draws: vec![],
            hand: vec![],
            fails_restore: false,
            wait: false,
            stills: false,
            fail_gpu: false,
            draw_cost: None,
        }
    }
}
impl Backend for Mock {
    type Stream = (usize, f64);
    type Frame = Frame;
    type Scene = MockScene;
    fn open(&mut self, path: &Path, start: f64) -> Result<Self::Stream, String> {
        if self.fails_restore && start > 0. {
            return Err("restore unavailable".into());
        }
        self.opens.push((path.display().to_string(), start));
        Ok((self.opens.len(), start))
    }
    fn frame(&mut self, s: &mut Self::Stream, t: f64) -> Result<Option<Frame>, String> {
        if self.opens[s.0 - 1].0 == "bad" {
            return Err("bad decoder".into());
        }
        let t = if self.stills {
            0.
        } else {
            (t * 8.).floor() / 8.
        };
        if self.wait {
            return Ok(None);
        }
        Ok(Some((s.0, t)))
    }
    fn pts(&self, f: &Frame) -> f64 {
        f.1
    }
    fn same(&self, a: &Frame, b: &Frame) -> bool {
        a == b
    }
    fn still(&self, _: &Self::Stream) -> bool {
        self.stills
    }
    fn fps(&self, _: &Self::Stream) -> f64 {
        8.
    }
    fn scene(&mut self, _: Size, f: &Frame, s: Settings) -> Result<MockScene, String> {
        let mut scene = MockScene {
            stage: 0.,
            id: f.0,
            effect: s.effect,
        };
        self.handoff(&mut scene, f, s)?;
        Ok(scene)
    }
    fn handoff(&mut self, s: &mut MockScene, f: &Frame, set: Settings) -> Result<(), String> {
        if self.fail_gpu {
            return Err("prepare failed".into());
        }
        s.id = f.0;
        s.effect = set.effect;
        self.hand.push((f.0, set.effect));
        Ok(())
    }
    fn stage(&self, s: &MockScene) -> f64 {
        s.stage
    }
    fn phase(&self, s: &MockScene) -> &str {
        if s.stage >= 2.8 {
            "still"
        } else {
            "fall"
        }
    }
    fn draw(&mut self, s: &mut MockScene, f: &Frame, t: f64) -> Result<(), String> {
        s.stage = if s.effect == Effect::None { 3. } else { t };
        self.draws.push((f.0, t));
        if let Some((clock, cost)) = &self.draw_cost {
            clock.set(clock.get() + cost);
        }
        Ok(())
    }
}
struct Sink {
    o: Output,
    submits: Vec<(usize, Size)>,
    hide: usize,
    begin: usize,
    idles: usize,
    retry: usize,
    submit_cost: Option<(Rc<Cell<Stamp>>, Stamp)>,
    present_cost: Option<(Rc<Cell<Stamp>>, Stamp)>,
}
impl Default for Sink {
    fn default() -> Self {
        Self {
            o: Output {
                size: (1920, 1080),
                ready: true,
                generation: 0,
            },
            submits: vec![],
            hide: 0,
            begin: 0,
            idles: 0,
            retry: 0,
            submit_cost: None,
            present_cost: None,
        }
    }
}
impl Display<MockScene> for Sink {
    fn output(&mut self) -> Output {
        self.o
    }
    fn begin(&mut self) {
        self.begin += 1;
    }
    fn submit(&mut self, scene: &MockScene, size: Size) -> Result<(), String> {
        self.submits.push((scene.id, size));
        if let Some((clock, cost)) = &self.submit_cost {
            clock.set(clock.get() + cost);
        }
        Ok(())
    }
    fn present(&mut self) -> f64 {
        if let Some((clock, cost)) = &self.present_cost {
            clock.set(clock.get() + cost);
            *cost as f64 / 1_000_000.
        } else {
            0.
        }
    }
    fn idle(&mut self) {
        self.idles += 1;
    }
    fn hide(&mut self) {
        self.hide += 1;
    }
    fn retry(&mut self) {
        self.retry += 1;
    }
}
fn dec(paused: bool, unload: bool) -> Decision {
    Decision {
        paused,
        unload,
        fps_cap: 0,
        reason: "".into(),
    }
}
fn run() -> Decision {
    dec(false, false)
}
const SEC: i64 = 1_000_000_000;
#[test]
fn first_decode_and_replacement_keep_old_frame_until_success() {
    let mut e = Engine::new(Mock::default(), Sink::default());
    e.set(Path::new("first"), Settings::default()).unwrap();
    e.backend.wait = true;
    assert_eq!(e.tick(|| 0, &run()), Ok(4));
    assert!(e.pending());
    assert_eq!(e.display.begin, 0);
    e.backend.wait = false;
    e.tick(|| SEC, &run()).unwrap();
    assert!(e.active());
    assert_eq!(e.display.submits, [(1, (1920, 1080))]);
    e.set(Path::new("bad"), Settings::default()).unwrap();
    e.tick(|| 2 * SEC, &run()).unwrap();
    assert_eq!(e.last_error, "bad decoder");
    assert_eq!(e.display.submits.last().unwrap().0, 1);
    e.set(Path::new("second"), Settings::default()).unwrap();
    e.backend.fail_gpu = true;
    e.tick(|| 3 * SEC, &run()).unwrap();
    assert_eq!(e.last_error, "prepare failed");
    assert_eq!(e.display.submits.last().unwrap().0, 1);
    e.backend.fail_gpu = false;
    e.set(Path::new("third"), Settings::default()).unwrap();
    e.tick(|| 4 * SEC, &run()).unwrap();
    assert_eq!(e.display.submits.last().unwrap().0, 4);
    assert!(e.last_error.is_empty());
}
#[test]
fn paused_still_and_reconnect_do_not_redraw_without_generation() {
    let mut e = Engine::new(
        Mock {
            stills: true,
            ..Default::default()
        },
        Sink::default(),
    );
    e.set(
        Path::new("still"),
        Settings {
            effect: Effect::None,
            ..Default::default()
        },
    )
    .unwrap();
    e.tick(|| SEC, &run()).unwrap();
    assert_eq!(e.frames, 1);
    e.tick(|| 2 * SEC, &run()).unwrap();
    assert_eq!(e.frames, 1);
    assert!(e.display.idles > 0, "static frames must release readback scratch");
    e.display.o.generation += 1;
    e.display.o.ready = false;
    e.tick(|| 3 * SEC, &dec(true, false)).unwrap();
    assert_eq!(e.frames, 1);
    e.display.o.ready = true;
    e.tick(|| 4 * SEC, &dec(true, false)).unwrap();
    assert_eq!(e.frames, 2);
    e.display.o.size = (2560, 1440);
    e.tick(|| 5 * SEC, &dec(true, false)).unwrap();
    assert_eq!(e.display.submits.last().unwrap().1, (2560, 1440));
    e.stop();
    assert!(!e.active());
    assert_eq!(e.display.hide, 1);
}
#[test]
fn unload_reloads_at_presented_pts_after_backoff_or_retry() {
    let mut e = Engine::new(Mock::default(), Sink::default());
    e.set(Path::new("clip"), Settings::default()).unwrap();
    e.tick(|| SEC, &run()).unwrap();
    e.tick(|| 3 * SEC, &run()).unwrap();
    assert_eq!(e.position(), Some(2.));
    e.tick(|| 4 * SEC, &dec(true, true)).unwrap();
    assert_eq!(e.position(), Some(2.));
    assert_eq!(e.display.hide, 1);
    e.backend.fails_restore = true;
    e.tick(|| 5 * SEC, &run()).unwrap();
    assert_eq!(e.last_error, "restore unavailable");
    e.backend.fails_restore = false;
    e.tick(|| 6 * SEC, &run()).unwrap();
    assert_eq!(e.backend.opens.len(), 1);
    e.retry();
    e.tick(|| 7 * SEC, &run()).unwrap();
    assert_eq!(e.backend.opens.last().unwrap().1, 2.);
    assert_eq!(e.backend.hand.last().unwrap().1, Effect::None);
    assert_eq!(e.position(), Some(2.));
    assert_eq!(e.display.retry, 1);
}
#[test]
fn rejects_unsupported_fps_without_opening() {
    let mut e = Engine::new(Mock::default(), Sink::default());
    for fps in [0., 241., f64::NAN, 30.5] {
        assert!(e
            .set(
                Path::new("first"),
                Settings {
                    fps,
                    ..Default::default()
                }
            )
            .is_err());
    }
    assert!(e.backend.opens.is_empty());
}

#[test]
fn display_resize_rebuilds_last_source_before_new_transition() {
    let mut e = Engine::new(Mock::default(), Sink::default());
    e.set(Path::new("old"), Settings::default()).unwrap();
    e.tick(|| SEC, &run()).unwrap();
    e.set(Path::new("new"), Settings::default()).unwrap();
    e.display.o.size = (2560, 1440);
    e.display.o.generation += 1;
    e.tick(|| 2 * SEC, &run()).unwrap();
    assert_eq!(
        e.backend.hand,
        [(1, Effect::Fall), (1, Effect::None), (2, Effect::Fall)]
    );
    assert_eq!(e.display.submits.last(), Some(&(2, (2560, 1440))));
}

#[test]
fn frame_wait_subtracts_time_spent_in_draw_and_present() {
    let ms = 1_000_000;
    for (draw_cost, present_cost, expected) in
        [(0, 0, 17), (10, 5, 2), (17, 1, 0), (0, 17, 0), (16, 0, 1)]
    {
        let clock = Rc::new(Cell::new(SEC));
        let backend = Mock {
            draw_cost: Some((clock.clone(), draw_cost * ms)),
            ..Default::default()
        };
        let display = Sink {
            present_cost: Some((clock.clone(), present_cost * ms)),
            ..Default::default()
        };
        let mut e = Engine::new(backend, display);
        e.set(Path::new("clock-test"), Settings::default()).unwrap();
        assert_eq!(
            e.tick(|| clock.get(), &run()),
            Ok(expected),
            "draw={draw_cost}ms present={present_cost}ms"
        );
        assert_eq!(clock.get(), SEC + (draw_cost + present_cost) * ms);
        assert_eq!(e.frames, 1);
    }
}

#[test]
fn settings_edit_is_transactional_and_retains_decoder_clock_and_generation() {
    let mut e = Engine::new(Mock::default(), Sink::default());
    let old = Settings {
        effect: Effect::Wipe,
        cols: 144,
        mono: true,
        contain: true,
        ..Default::default()
    };
    assert_eq!(
        e.adjust(old, &mut || SEC),
        Err("No active wallpaper on the selected output.".into())
    );
    e.set(Path::new("clip"), old).unwrap();
    assert_eq!(
        e.adjust(old, &mut || SEC),
        Err("Wallpaper switch pending. Wait for it to finish and edit again.".into())
    );
    e.tick(|| SEC, &run()).unwrap();
    e.tick(|| 2 * SEC, &run()).unwrap();
    let selection = e.selection_revision();
    let next = Settings { fps: 27., ..old };
    e.adjust(next, &mut || 2 * SEC + 1).unwrap();
    assert_eq!(e.current_settings(), Some(next));
    assert_eq!(e.backend.hand.last().unwrap(), &(1, Effect::None));
    assert_eq!(e.selection_revision(), selection);
    assert_eq!(e.backend.opens.len(), 1);
    e.tick(|| 3 * SEC, &run()).unwrap();
    assert_eq!(e.position(), Some(2.));
    e.backend.fail_gpu = true;
    assert_eq!(
        e.adjust(Settings { cols: 96, ..next }, &mut || 3 * SEC),
        Err("prepare failed".into())
    );
    assert_eq!(e.current_settings(), Some(next));
    e.backend.fail_gpu = false;
    let handoffs = e.backend.hand.len();
    e.adjust(next, &mut || panic!("no-op shouldn't read clock"))
        .unwrap();
    assert_eq!(e.backend.hand.len(), handoffs);
    let anim = Settings {
        duration_ms: 4231,
        ..next
    };
    e.adjust(anim, &mut || 4 * SEC).unwrap();
    assert_eq!(e.backend.hand.last().unwrap(), &(1, Effect::Wipe));
    e.tick(|| 4 * SEC + 1, &dec(true, false)).unwrap();
    let frozen = e.position();
    e.adjust(Settings { seed: 31, ..anim }, &mut || {
        panic!("paused clock must remain frozen")
    })
    .unwrap();
    assert_eq!(e.backend.hand.last().unwrap(), &(1, Effect::None));
    e.tick(|| 5 * SEC, &dec(true, false)).unwrap();
    assert_eq!(e.position(), frozen);
    assert_eq!(e.selection_revision(), selection);
    assert_eq!(e.backend.opens.len(), 1);
}

#[test]
fn startup_restore_prepares_without_transition_and_retains_user_effect() {
    let mut e = Engine::new(Mock::default(), Sink::default());
    let original = Settings {
        effect: Effect::Wipe,
        cols: 91,
        mono: true,
        ..Settings::default()
    };
    e.set_restoring(Path::new("restore"), original).unwrap();
    e.tick(|| SEC, &run()).unwrap();
    assert_eq!(e.current_settings(), Some(original));
    assert_eq!(e.backend.hand.last(), Some(&(1, Effect::None)));
    assert_eq!(e.backend.opens[0].1, 0.);
    assert_eq!(e.frames, 1);
}

#[test]
fn trace_uses_committed_ids_and_only_drawn_frame_timings() {
    use std::{fs, path::PathBuf};
    struct PrivateDir(PathBuf);
    impl Drop for PrivateDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let dir = std::env::temp_dir().join(format!("glyphfall-trace-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = PrivateDir(dir);
    let path = dir.0.join("trace.csv");

    let clock = Rc::new(Cell::new(SEC));
    let m = Mock {
        draw_cost: Some((clock.clone(), 234_567)),
        ..Default::default()
    };
    let d = Sink {
        submit_cost: Some((clock.clone(), 1_000_000)),
        present_cost: Some((clock.clone(), 3_125_000)),
        ..Default::default()
    };
    let mut e = Engine::new(m, d);
    let opts = Settings {
        fps: 16.,
        ..Default::default()
    };
    assert_eq!(
        e.open_trace(&dir.0.join("missing").join("trace")).unwrap_err(),
        "Cannot open GLYPHFALL_TRACE",
    );
    assert_eq!(e.open_trace(&dir.0).unwrap_err(), "Cannot open GLYPHFALL_TRACE");
    fs::write(&path, "old trace contents").unwrap();
    e.open_trace(&path).unwrap();
    e.set_request(Path::new("a"), opts, false, 19).unwrap();
    e.tick(|| clock.get(), &run()).unwrap();
    clock.set(1_250_000_000);
    e.tick(|| clock.get(), &run()).unwrap();

    // No row for an unavailable output, a paused tick, or a rejected replacement.
    e.display.o.ready = false;
    clock.set(1_300_000_000);
    e.tick(|| clock.get(), &run()).unwrap();
    e.display.o.ready = true;
    clock.set(1_500_000_000);
    e.tick(|| clock.get(), &dec(true, false)).unwrap();
    e.set_request(Path::new("bad"), opts, false, 20).unwrap();
    clock.set(2_500_000_000);
    e.tick(|| clock.get(), &run()).unwrap();
    assert_eq!(e.last_error, "bad decoder");

    // A saved selection uses its own request ID and the direct-render phase.
    e.backend.stills = true;
    e.set_request(Path::new("saved"), opts, true, 25).unwrap();
    clock.set(3_125_000_000);
    e.tick(|| clock.get(), &run()).unwrap();
    clock.set(4_000_000_000);
    e.tick(|| clock.get(), &run()).unwrap();
    assert_eq!(e.frames, 4);
    assert_eq!(e.late, 6);
    drop(e); // Flush the trace just as the reference's ofstream destructor does.
    let contents = fs::read_to_string(path).unwrap();
    assert_eq!(
        contents.lines().collect::<Vec<_>>(),
        [
            "output,id,seconds,phase,pts,interval_ms,submit_ms,swap_ms,missed",
            "\"Primary display\",19,0,fall,0,0,1.234567,3.125,0",
            "\"Primary display\",19,0.25,fall,0.25,250,1.234567,3.125,3",
            "\"Primary display\",19,0.5,fall,0.5,250,1.234567,3.125,3",
            "\"Primary display\",25,0,still,0,0,1.234567,3.125,0",
        ]
    );
    print!("TRACE_BEGIN\n{contents}TRACE_END\n");
}
