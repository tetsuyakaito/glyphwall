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
## Opt-in Windows GPU paths

The default Windows daemon uses the software decoder and a BGRA desktop copy.
Two build options on the Windows CLI allow separate tests of presentation and
decoding. Set the corresponding environment variables on the daemon process
before startup. Changing the caller's environment cannot affect a running daemon.

| Cargo feature | Process environment | Behavior |
| --- | --- | --- |
| direct-wgl | GLYPHFALL_DIRECT=1 | Use the scene framebuffer and swap the existing Explorer child directly. |
| experimental-d3d11 | GLYPHFALL_D3D11=1 | Try a hardware NV12 stream for MP4. Includes direct-wgl support, activated separately. |

Direct presentation binds the renderer's pixel format on the owned child and
restores the private drawable after each blit. Binding failure disables direct
presentation and uses the BGRA callback. A failed swap follows the existing
surface retry path with direct presentation disabled. Existing shell validation,
stacking and input rules still apply.

The optional D3D11VA path needs a compatible hardware decoder and WGL interop
on the same GPU. It selects supported progressive limited-range H.264 sources
with no display transform. It uses a device-local NV12 copy, compute conversion,
WGL texture sharing and a device-local RGBA copy into the shared mipmap chain.
The renderer compares its scene history on the GPU. This removes CPU frame
transfers during supported playback. GPU copies and the decoder pool still
consume memory. Unsupported inputs or bridge initialization failures return to
software. An upload failure flags the stream for software reopening at the next
frame request. Hardware decoding increased memory in the initial Windows trial.
Keep it experimental.

For the hardware regression set GLYPHFALL_FIXTURES to the absolute examples/media
directory and run from the repository root with the normal Windows build SDK.

    cargo test --release --locked --manifest-path rust/modules/windows-engine/Cargo.toml --features experimental-d3d11 --lib compare_fall_grids_loop_and_device_fallback -- --ignored
    cargo test --release --locked --manifest-path rust/modules/offscreen/Cargo.toml --lib external_cut -- --ignored
    cargo test --release --locked --manifest-path rust/modules/windows-presentation/Cargo.toml --features direct-wgl --lib

These checks use private contexts. They do not attach to Explorer. Keep live
desktop tests isolated and separately authorized.
