# Glyphfall Windows primary-output media controller

A bounded Rust wallpaper engine slice around the previously recovered x64
Windows platform. It connects native FFmpeg with descriptor-only input, the
private WGL scene, direct BGRA readback, and the existing Explorer window
host/lifecycle. The same controller and native media/renderer are exercised
on headless Linux. It is **not** a replacement Glyphwall daemon, picker,
installer, release, or proof of Windows desktop behavior.

## Build and run

Run from the repository root with the dependencies in the Rust README.

```sh
cargo test --locked --manifest-path rust/modules/windows-engine/Cargo.toml
```

Linux needs compatible FFmpeg/EGL/OpenGL/FreeType development libraries.
Windows needs the x64 MinGW Rust target and compatible import libraries and
runtime DLLs. The tested cross-link used FFmpeg 9.1. The Linux run used FFmpeg
7.1 and Mesa llvmpipe. To run an **offscreen** smoke, use `--headless` on
either OS. To request the actual wallpaper behind icons, `--present` is
Windows x64 only; it must be invoked on an explicitly authorized test
desktop. It runs for 1–60 seconds, then detaches. Only cross-link evidence
exists for that path. No host sessions or wallpapers were touched while
creating this delta.

## Behavior and omissions

- Selection is two-phase: a valid frame and renderer are required before
  replacing the old source. The old source survives a failed decoder or
  transition prepare.
- A native output generation change redraws even an otherwise idle still or
  paused source. Size changes rebuild the frame at current playback time,
  and a new requested transition commits afterward. The private drawable
  remains separate from Explorer; only the native GDI DIB path publishes.
- The caller may supply a policy `Decision` with pause, unload and battery
  FPS cap. Unloading drops the stream and scene, remembers last presented
  frame PTS, and stops the host. Restore opens at that position and does not
  replay the transition. Failed restore backs off; manual retry resets it.
  The bounded launcher uses Run, not Windows system power listeners.
- Frame scheduler uses the pinned daemon's dirty, paused, settling and
  duplicate-picture logic. The original absolute-time expression is
  verified against pinned fragments. The final wait samples the monotonic
  clock again after draw and presentation, as in the C++ tick: a 15 ms
  draw and submit at 60 FPS leaves a 2 ms wait, not 17 ms. Render-time metrics and native
  late/drop behavior are not inferred from headless runs.
- This slice does not implement the Windows named-pipe server, session/file
  persistence, live option edits, playlists, tray, diagnostic output,
  multi-monitor features, or installer. Native wait/reentrant window
  timings and driver behavior remain unverified. It intentionally skips
  invalid/empty monitor sizes instead of allocating a zero-area scene.

## Tests and evidence

- `cargo test --release --locked --manifest-path engine/Cargo.toml`: six
  fake media/display tests covering two-phase transactions,
  still/paused redraw, resize ordering, settings guardrails, unload/retry,
  and the measured-cost frame-wait regression.
- `python3 engine/tests/cadence_diff.py /path/to/pinned/glyphwall`: 25,932
  exact cases and six fields per case, using original frame age, period,
  skip and deadline expressions from the pinned Git blob, with an independently advanced post-present clock.
- Headless still and video use actual native FFmpeg, shaders and bottom-up
  BGRA readback, and a missing media path was rejected. Frame counts and
  transcript checksums are wall-clock-dependent smoke results, not golden
  differential claims.
- Windows x64 PE32+ linked FFmpeg decoding and custom AVIO, UTF-16 file
  opening, WGL and the Win32/GDI presentation APIs. The source contains no
  binaries or proprietary assets.

## Presentation timing

The scheduler callback must read a
monotonic clock in one epoch. It may be invoked twice in one tick. The second
read happens after a presentation and is used only for the remaining wait,
not for the frame's media/animation sampling timestamp.


## Live edits

A committed primary wallpaper accepts a validated settings overlay through the
separate Windows daemon. The engine reuses its decoder, current frame, media
clock and selection revision. Animator edits demonstrate the requested
transition only when running; FPS, color, fit and density changes are applied
directly. Edits never clear unrelated controls or save new defaults. Render
preparation is transactional, and the transition timestamp is taken after
preparation and before the render commit on the native adapter. The pending
replacement guard does not mutate a deferred request. The differential runner
in `tests/adjust_diff.py` compares against the pinned original adjust handler
with mock rendering.


Saved startup requests use the same deferred media preparation as every
other selection, but draw the first frame without replaying a transition.
The chosen effect remains in the effective wallpaper settings. State files
are handled by the separate Windows daemon only.
