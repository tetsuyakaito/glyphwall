# Glyphfall acceptance guide

Keep each run in a fresh output directory. Save the commit and diff, installer hash, OS build,
GPU and driver, GL version, display bounds, scale, power state and logs with each result.
Use an interactive session with desktop GL 4.3 for hardware checks. The CI workflow covers
builds, software rendering on Linux and non-GPU Windows tests. It cannot validate Explorer.

## Desktop evidence

This table records what was observed, not a support promise. **Pass** means the listed check ran.
**Reported** means the release documents the result, but no full per-case log was reviewed here.
**Not recorded** means the cited evidence does not establish a result. **Not run** means the listed
run did not cover that case. An isolated compositor is not a physical desktop test.

| Evidence and source | OS, session and graphics | Apply / behind icons | Click / input | Stop / restore | Shell restart / monitor changes |
| --- | --- | --- | --- | --- | --- |
| Published Windows preview, built from [`8cc9cd5`](https://github.com/tetsuyakaito/glyphwall/commit/8cc9cd58749113fc948b57a817fffe5af30aebd0) ([release notes](https://github.com/tetsuyakaito/glyphwall/releases/tag/v1.0.2)) | Windows 11 x64 build 26300.10075, interactive, primary display; AMD Radeon 610M, driver not recorded | Reported: wallpaper behind primary desktop icons | Reported: desktop focus no longer triggers fullscreen in this build | Not recorded | Explorer restart not recorded; mixed displays not verified |
| Windows 10 compatibility | Windows 10 22H2 x64; no test host reported | Not run | Not run | Not run | Not run |
| Isolated Wayland rerun, 2026-12-22, [`a59a527`](https://github.com/tetsuyakaito/glyphwall/commit/a59a52783bf155b2a60a14adc03101e26c484284) | Arch x86-64; KWin 6.8.4 virtual 1280×800 output; Mesa 26.3.2 llvmpipe | Pass: still and video, Wayland background layer; no physical desktop icons tested | Pass: empty pointer region and no keyboard interactivity at protocol level | Pass: daemon stopped and removed its socket; no physical wallpaper restore tested | Not run |
| Earlier Linux desktop observations ([prototype verification](benchmarks.md#what-passed)); exact revision not recorded | Nested Niri, virtual KWin and rootful Xwayland; not a physical Xorg desktop | Reported: lower stacking and expected readback | Reported: focus preserved, pointer passthrough checked in nested Niri | Reported: clean daemon shutdown | Reported: virtual resize/scale/reconnect; physical unplug not verified |

An NVIDIA EGL attempt in private KWin with `KWIN_COMPOSE=Q` did not create the Wayland EGL
surface. That attempt did not reach Apply; it is not evidence of a failure on a physical session.
The successful rerun used Mesa software rendering. On Arch with KWin, Mesa's EGL vendor file and
the project prerequisites installed, run the following from the reviewed checkout, using a fresh
CLI-only build and the bundled fixtures:

```sh
LIBGL_ALWAYS_SOFTWARE=1 EGL_PLATFORM=surfaceless \
  __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json \
  bash tests/isolated.sh wayland /path/to/build/glyphfall examples/media
```

The matching [benchmark CSV](benchmarks.md#downloadable-offscreen-trace) is **offscreen**
rendering evidence, not an interactive or presentation result.

### Hosted CI (separate evidence)

The [cross-platform PR run](https://github.com/tetsuyakaito/glyphwall/actions/runs/50993175083)
at `98abbeb` passed the Linux CLI and Windows jobs. The Linux GUI job passed seven of eight
tests; its `gui-window` test failed because the simulated click target was outside the window.
These results are historical. They do not verify this installer, Explorer integration or a
different commit. See current runs in [GitHub Actions](https://github.com/tetsuyakaito/glyphwall/actions).

## Windows repeatable checks

Start at the repository root. Follow the [Release builds](development.md#build-and-test-on-windows)
including the package step. Keep that PowerShell environment. In a fresh shell dot-source
`./packaging/env.ps1` once. Close any previous test daemon before running the diagnostics.

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$out = "build-logs/check-$(Get-Date -Format yyyyMMdd-HHmmss)"
New-Item -ItemType Directory -Path $out | Out-Null
& $nativePython visual/fixtures.py "$out/fixtures"
& $nativePython media/tests/windows.py build-windows/decode.exe "$out/fixtures"
& $nativePython tests/integration/check.py build-windows/glyphfall.exe "$out/fixtures" "$out/integration"
$stage = (Get-ChildItem build-logs -Directory -Filter 'stage-*' | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
& $nativePython tests/staged.py $stage --gpu
& $nativePython tests/parity.py capture build-windows/glyphfall.exe "$out/windows"
& $nativePython tests/parity.py capture "$stage/glyphfall.exe" "$out/packaged"
& $nativePython tests/parity.py compare "$out/windows" "$out/packaged"
cmake --preset windows-cli -B build-timer -DGLYPHFALL_DIAGNOSTICS=ON -DBUILD_TESTING=OFF
cmake --build build-timer -j 6
& $nativePython -u tests/windows.py build-timer/glyphfall.exe
& $nativePython -u tests/windows.py build-timer/glyphfall.exe --rotation
```

The last two commands show a diagnostic window with isolated settings. Check steady and paused
frame counts, source timestamps (PTS), resident memory, threads and handle counts across switches.
Use Task Manager's Details view for the printed daemon PID to record CPU, engine utilization,
dedicated and shared GPU memory during transitions, playback, Pause, Stop and idle. Retain
`trace.csv` in the printed evidence folder. Compare the same fixture and cap at the same resolution.
Test long runs separately from short startup samples.

## Linux baseline and matched rendering

On a real Linux host with the [Arch dependencies](../README.md#build-from-source-on-arch),
Qt 6 Quick, Qt SVG, Ninja, Python and Pillow, transfer the complete working tree with Git history.
Use a fresh path. The script exports the original revision without checking it out over the port.
Both revisions build with and without the picker and run CTest. Use a compatible private desktop
for each smoke test. Run the Wayland and X11 commands in their respective sessions.

```bash
bash tests/baseline.sh build-linux-evidence
python3 visual/fixtures.py build-linux-evidence/fixtures
bash media/tests/run.sh build-linux-evidence/fixtures
python3 tests/integration/check.py build-linux-evidence/current-OFF/glyphfall build-linux-evidence/fixtures build-linux-evidence/integration
bash platform/tests/smoke.sh wayland
bash platform/tests/smoke.sh x11
```

Copy the entire Windows `packaged` capture folder into `build-linux-evidence/windows`.
Use equivalent hardware and matching media, font, shader and library inputs. Run

```bash
python3 tests/parity.py compare build-linux-evidence/current-frames build-linux-evidence/windows
```

The legacy executable lacks grid dumps. Compare its decoded RGB and PTS to current Linux,
then compare both current platforms including the glyph indices, grid layouts and colors.
Keep both manifests, PNGs, grid dumps and each `comparison.json`. Require zero differing
pixels and zero maximum channel error. On divergence inspect the first timestamp, fixture
hashes, decode, font rasterization, GL precision and color path. Do not change thresholds.
Inspect the sheets and full-resolution crops, then watch each pair at full speed through a
loop, a cancelled switch and resume. Check orientation, fit, flicker and unintended replay.

## Interactive Windows checks

Repeat separately on clean Windows 10 22H2 x64 (19045) and Windows 11 x64.
Use a disposable test account with a working graphics driver. Each live run temporarily changes
the desktop or installs software. On a personal account obtain specific permission first.
Explorer restart and sign-in require separate approval. Use a fresh PowerShell process for
the installer test, which changes its process environment. It requires an empty install location.

```powershell
& $nativePython tests/live-windows.py build-windows/glyphfall.exe --change-live-wallpaper
pwsh -NoProfile -File tests/installer.ps1 -Installer build-windows/Glyphfall-1.0.2-x64-Setup.exe -AllowTemporaryInstall
```

The first test stops the test daemon. The second installs, opens the picker, reinstalls the same
version and uninstalls. Both isolate settings. For the checks below install normally in the test
account without `GF_TEST_HOME`. Use the [CLI status command](windows.md#windows-commands-and-files) between steps.

- [ ] Apply a photo, then a video. Inspect the actual window hierarchy, PID, bounds and z-order.
  Record the Progman child layout or separate WorkerW layout. Icons must remain above the surface.
  Test clicks, drag selection, shortcuts, context menu, icons hidden and shown, taskbar auto-hide,
  Win+D, Alt+Tab and virtual desktop switching. Check focus and absence of a wallpaper taskbar entry.
- [ ] Connect two monitors with different scaling (100% and 150% or higher). Place a secondary
  left and above the primary, swap primary, change resolution and unplug/replug. Confirm exact
  primary-only bounds and no distortion. Check unsupported GL and real context loss on test hardware.
- [ ] Use spaces, Unicode, a long path, a moved source and invalid media. Check that selecting,
  previewing, cancelling and closing leave playback unchanged. Apply a good source before a bad one.
  Preserve the good source and unrelated defaults. Test read-only and malformed settings on copies.
- [ ] Test app rules with two simultaneous matches, reorder them and close the winning process.
  Try path and filename matches, missing executable metadata, rapid focus, maximized, borderless
  fullscreen, split coverage, minimized, cloaked and transparent windows and a secondary-only app.
  Check the active reason in picker and tray.
- [ ] Launch a game on battery, toggle saver, reconnect while still covered and verify all
  remaining restrictions. Try a lower battery cap with Keep running and check speed and detail.
  Test lock/unlock, screen off/on and sleep/wake with and without manual Pause. Check PTS,
  decoding, GPU use and memory over repeated Stop and recovery. Check driver clocks if available.

### Desktop click regression (1.0.1)

With explicit live permission and an idle interactive session, use a visible bottom taskbar,
visible icons, and an unobstructed center third on the primary display. The script minimizes
windows, applies bundled test sources, clicks verified empty desktop points and undoes
minimization. It compares the screen in memory. Only the rendered reference and timings are saved.

```powershell
& $nativePython tests/desktop-click.py "$env:LOCALAPPDATA\Programs\Glyphfall\glyphfall.exe" --change-live-wallpaper-and-click
```

Require desktop focus, taskbar hit tests and no fullscreen graphics state after clicking during
Fall, on the settled photo and during video. Require exact center RGB before and after the still
click. In the picker check **Stop wallpaper** and confirm that the picker remains open. Then
start playback again and use **Exit Glyphfall** from Start. Verify both processes close.

### Eight tray and startup checks

1. Verify one tray icon, status and Open Glyphfall after repeated launches.
2. Minimize and restore. Verify focus returns to the existing picker.
3. Close the picker during preview. Check that preview work ends and the active playlist continues.
4. Verify startup is off initially. Enable it, verify one per-user entry, then disable and check removal.
5. With startup enabled in an authorized session, apply a playlist, pause, browse elsewhere,
   sign out and back in. Verify the applied item, settings, playlist and pause. Repeat with missing media.
6. In an authorized session restart Explorer through Task Manager. Check exactly one attachment
   and tray icon, no transition replay and usable Retry on failure. Test a delayed shell startup.
7. Exercise tray Previous, Next, Pause and Resume. Compare picker state and CLI status after each.
8. Exit from the tray. Check no owned processes, locked media, active surface or immediate relaunch.
   In a disposable VM also terminate the test daemon unexpectedly and verify desktop usability.

### Installer and distribution

- [ ] On each clean OS launch the installed picker without developer PATH. Apply and close to tray.
  Upgrade from a distinct previous version while playing. Verify one Installed Apps entry,
  preserved settings, media and startup choice, and no impact on unrelated applications.
- [ ] Test repair after a missing file and failure on a locked destination. Test default uninstall
  and opt-in settings removal separately. Check shortcuts, files, startup, registration and user media.
- [ ] Review staged `dependencies.json`, notices, project licensing and corresponding source
  obligations for the exact shipped dependencies, including GPL FFmpeg. Verify the final signature
  and hash before distribution. Publication is manual.
