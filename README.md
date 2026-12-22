# Glyphfall

[![Build and tests](https://github.com/tetsuyakaito/glyphwall/actions/workflows/build.yml/badge.svg?branch=main&event=push)](https://github.com/tetsuyakaito/glyphwall/actions/workflows/build.yml?query=branch%3Amain+event%3Apush)

Turn a photo or a looping video into an ASCII wallpaper for **Windows and Linux**. The old image falls away in colored letters. The next one starts with large characters that sharpen into fine detail.

Optional **Mouse Ripple** scatters nearby glyphs into an aspect-corrected shockwave as the cursor moves. It is off by default.

**[Download the Windows 11 x64 preview](https://github.com/tetsuyakaito/glyphwall/releases/download/v1.0.2/Glyphfall-1.0.2-x64-Setup.exe)** (unsigned, primary monitor only) · [Windows quickstart](#windows-x64) · [Linux quickstart](#linux-quickstart) · [Picker guide](#shared-picker-workflow)

[![The Glyphfall picker closes to reveal a blue katana. Falling characters switch to a samurai sword with drifting petals, then back to the blue katana.](docs/assets/windows-swords.webp)](https://github.com/tetsuyakaito/glyphwall/releases/download/v1.0.2/Glyphfall-1.0.2-Windows-Swords.mp4)

[Download the 21-second Windows demo in 1080p](https://github.com/tetsuyakaito/glyphwall/releases/download/v1.0.2/Glyphfall-1.0.2-Windows-Swords.mp4) · [Release notes and checksum](https://github.com/tetsuyakaito/glyphwall/releases/tag/v1.0.2)

### Why the Windows presenter is different

Windows and Linux share the same C++ renderer, but on the tested AMD Windows driver, clicking the desktop could trigger fullscreen graphics mode even when the wallpaper was correctly behind the icons. Glyphfall now renders offscreen and copies the finished frame through a reusable pixel buffer into the desktop layer. That adds one readback per drawn frame, but a settled photo does no continuous copying. [Architecture and trade-offs](docs/architecture.md#shared-engine-and-native-boundaries) · [Desktop click test](tests/desktop-click.py)

[![Magnified crop of individual letters and punctuation forming part of a red fish](docs/assets/fall-glyph-detail.png)](docs/assets/fall-coarse.png)

*Detail from the bundled red-fish fixture, enlarged 2× without smoothing.*

## Windows x64

Glyphfall runs behind the icons on your main monitor. This preview was tested on Windows 11 x64 (build 26300.10075). Windows 10 22H2 x64 still needs testing. Your graphics driver must support desktop OpenGL 4.3.

### Install and choose your first wallpaper

1. **[Download the Windows installer](https://github.com/tetsuyakaito/glyphwall/releases/download/v1.0.2/Glyphfall-1.0.2-x64-Setup.exe)** (66 MB). If you use the release page, pick the **Setup.exe** file under **Assets**.
2. Open **Glyphfall-1.0.2-x64-Setup.exe** from Downloads. Click **Install**, then **Close**. Setup includes the required libraries and installs for your Windows account.
3. Press the **Windows key**, type **Glyphfall**, and open the app.
4. Choose **Open File**, select a photo or video, then click **Apply wallpaper**. **Preview** is optional. When you’re done, **Stop wallpaper** restores your ordinary background.

> The installer is unsigned. Windows may show an unknown publisher warning. Check that you downloaded it from the official release and only continue if you trust the file.

## Linux quickstart

Build from source on Arch Linux with a Wayland compositor that advertises `zwlr_layer_shell_v1` (tested with Niri). See [Linux desktop support](#linux-desktop-support) before trying a different setup; X11 is experimental. If you’re missing build dependencies, follow [Arch setup](#build-from-source-on-arch) and install the [Qt packages for the picker](#optional-linux-picker) first.

```sh
git clone https://github.com/tetsuyakaito/glyphwall.git
cd glyphwall
cmake -S . -B build-gui -G Ninja -DCMAKE_BUILD_TYPE=Release -DGLYPHFALL_BUILD_GUI=ON
cmake --build build-gui -j6
./build-gui/glyphfall-gui examples/media/scarlet.png
```

Click **Apply wallpaper** to put the bundled red fish on the desktop. Closing the picker leaves the wallpaper running. To stop it, run `./build-gui/glyphfall stop` from the repository root (use a second terminal if the picker is still open). Prefer a terminal? [Try your first switch with the CLI](#try-your-first-switch-on-linux).

## Windows controls and troubleshooting

![The Windows picker previewing Blue Katana, with Fall transition settings and the Apply wallpaper button](docs/assets/windows-blue-katana.png)

**Want a slideshow?** Choose **Browse Folder**, select **Use this folder**, pick a thumbnail and click **Apply wallpaper**. With at least two supported files, Glyphfall changes the wallpaper every two minutes. Change **Shuffle** to **Off** for manual switching.

### Control your wallpaper

| To do this | Use this control |
| --- | --- |
| Leave the wallpaper running | Close the picker. To reopen it, use Start or the Glyphfall icon near the clock. |
| Freeze a video or slideshow | Right-click the tray icon and select **Pause**. Select **Resume** to continue. |
| Get your normal Windows background back | Click **Stop wallpaper** in the app. |
| Close everything | Press the Windows key, type **Exit Glyphfall** and press Enter. |
| Start after signing in | Turn on **Start at Windows sign-in** in **Settings**. This is off by default. |
| Update | Run the new installer. It closes the previous version and keeps your settings. |
| Uninstall | Open **Settings → Apps → Installed apps** on Windows 11 or **Apps & features** on Windows 10. Select **Glyphfall → Uninstall**. Settings are kept unless you choose to remove them. |

### If the wallpaper seems stuck

- **Video paused?** Glyphfall pauses by default on battery power or when an app covers the main screen. Check **Settings → Performance** for the reason and change the rule there.
- **Nothing appears?** Right-click the tray icon and choose **Retry desktop attachment** if available. The wallpaper appears only on your main monitor.
- **Can't reach the tray?** Press **Win + R**, enter `"%LOCALAPPDATA%\Programs\Glyphfall\glyphfall-gui.exe" --shutdown` and press Enter.

If the wallpaper still fails, [report a wallpaper problem](https://github.com/tetsuyakaito/glyphwall/issues/new?template=wallpaper-problem.yml). Include your release or commit and whether **Preview** works while **Apply wallpaper** fails.

<details>
<summary>Windows commands, settings files and troubleshooting</summary>

### Windows commands and files

The CLI and picker share the same v1 commands. For example, from PowerShell with a wallpaper active

```powershell
$g = Join-Path $env:LOCALAPPDATA 'Programs\Glyphfall\glyphfall.exe'
& $g status --json
& $g adjust --fps 30
& $g pause
& $g resume
```

A successful Apply confirms that the engine prepared the source. Check `visible`, `host_error`,
`reason` and `gpu` in status. If Explorer is still initializing, use **Retry desktop attachment**
in the tray or run `& $g retry`. A failed attach leaves the ordinary desktop visible. A driver
without desktop GL 4.3 cannot render. Choose the GPU for each executable in Windows Graphics
settings and relaunch to change adapters. Keep both programs beside the packaged DLLs, Qt plugins,
`qml/`, `shaders/` and `fonts/`. Set `GLYPHFALL_ROOT` only for an alternate asset tree.
For command-line troubleshooting run `& $g daemon` in a terminal with the previous instance exited.
Set `GLYPHFALL_TRACE` to a writable CSV path before starting that daemon to record frame timings.

Under `%LOCALAPPDATA%\Glyphfall`, `config.json` contains rendering defaults, `picker.json` remembers
browsing, `playlist.json` tracks folder selection, `session.json` records successful playback state,
and `performance.json` contains power and application rules. Thumbnail caching is in memory.

**Performance** defaults to Keep running for a focused ordinary app and Pause for maximized,
fullscreen, fully covered, battery and battery saver conditions. Pause freezes video and rotation.
Stop releases the decoder and renderer and reveals the Windows background. Restoration resumes at the
last presented sample. Lock, display off and suspend enforce at least Pause. The first matching
executable rule replaces general window rules. Select a file, choose full path or filename, choose
a condition and action, then use Up to raise priority. The strongest remaining power, manual and
window action wins. Manual pause persists through automatic changes. Battery FPS limits submission
without changing media speed. Zero keeps the usual cap.

</details>

### Build and test on Windows

<details>
<summary>Build from source with CMake and MSYS2</summary>

Use PowerShell 7, native x64 Python 3.14+ and MSYS2 UCRT64 GCC on PATH. The tested compiler is
GCC 16.2.0-7. The project-local lockfile pins Qt 6.12.1, FFmpeg 9.1, CMake 4.5.2, Ninja, NSIS 3.13
and their dependencies by archive hash. Preserve downloaded archives for future rebuilds.

```powershell
python packaging/deps.py
python -m pip install --target build-deps/python pefile==2024.8.26 Pillow==13.0.0 psutil==7.2.2
. ./packaging/env.ps1
cmake --preset windows-cli -DGLYPHFALL_DIAGNOSTICS=OFF
cmake --build --preset windows-cli
ctest --preset windows-cli
cmake --preset windows -DGLYPHFALL_DIAGNOSTICS=OFF
cmake --build --preset windows
ctest --preset windows
& $nativePython packaging/package.py
```

Run `build-windows/glyphfall-gui.exe` from the same shell. Setup is written to `build-windows/`.
The CLI build excludes Qt. On a runner without desktop GL use `ctest --preset windows -LE gpu`.
For full validation see [Windows acceptance](docs/windows-acceptance.md).
See [shared effects and controls](docs/architecture.md#add-a-shared-effect-or-control) for the common implementation path. Check the generated
`dependencies.json` and license files before redistribution. The packaged FFmpeg build reports
GPL-3.0-or-later. See [Windows dependency sources](packaging/windows-sources.md). For maintainers: [Build the next Windows preview from its tag](docs/windows-release.md).

</details>

## Linux desktop support

| Desktop | Status |
| --- | --- |
| **Wayland** | Needs `zwlr_layer_shell_v1`. Tested on Arch with Niri and in isolated KWin sessions. Other wallpaper layers may cover Glyphfall. |
| **X11** | Experimental. Tested in isolated Xwayland. A full Xorg desktop still needs testing. |
| **GNOME Wayland** | Requires a compatible layer-shell compositor. |

## Build from source on Arch

The package commands are for machines missing dependencies. They require administrative privileges. A working EGL driver with desktop OpenGL 4.3 is required. The XML protocols are bundled with their notices.

```sh
sudo pacman -S --needed base-devel cmake ninja pkgconf wayland libglvnd libepoxy freetype2 ffmpeg libpng nlohmann-json libx11 libxext libxfixes libxrandr
# For the demo, fixture generation and Python checks
sudo pacman -S --needed python python-pillow
cmake --preset release
cmake --build --preset release
ctest --preset release
./build/glyphfall --help
```

The presets require CMake 3.21 or newer. A conventional build also works with `cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release` and `cmake --build build -j6`. Rebuild after a major FFmpeg or other library upgrade. Build-tree binaries resolve assets from the source tree. Set `GLYPHFALL_ROOT` to the project directory to override this path.

## Optional Linux picker

The default build does not search for Qt. To build the picker, add Qt 6.5 or newer with Quick, Quick Controls 2, Quick Dialogs, Concurrent, SVG and, for the tests, Qt Test. On Arch these come from `qt6-base`, `qt6-declarative` and `qt6-svg`. Include `qt6-wayland` for the native Wayland session. The preview needs surfaceless EGL and desktop OpenGL 4.3, even when the window uses X11.

From the checkout, build both executables in a separate directory, run the tests and launch the picker.

```sh
cmake -S . -B build-gui -G Ninja -DCMAKE_BUILD_TYPE=Release -DGLYPHFALL_BUILD_GUI=ON
cmake --build build-gui -j6
ctest --test-dir build-gui --output-on-failure
./build-gui/glyphfall-gui
```

Launching without an argument reopens the last confirmed folder, even when a different playlist is playing. Glyphfall restores the selected thumbnail, following the active wallpaper when that playlist is in the same folder. If the folder is missing or unreadable, it tries the live playlist and then the saved playlist. A file or folder argument opens that path directly, for example `./build-gui/glyphfall-gui examples/media`.

**Browse Folder** shows subfolders and static image and video thumbnails. Click a subfolder to enter it. Search filters names in the current folder. You can also type a path with Ctrl+L or go up with Alt+Up. Optionally select a thumbnail, then click **Use this folder** to load every supported wallpaper in that folder. Escape or Cancel leaves Sources unchanged. Browsing and reopening leave playback alone.

The picker remembers your folder and selection in `$XDG_STATE_HOME/glyphfall/picker.json` (default `~/.local/state/glyphfall/picker.json`). Opening a single file leaves that history intact.

The Linux picker embeds QML and icons. It looks for the matching `glyphfall` beside itself, and both binaries use the compiled source path for `shaders/` and `fonts/`. If you move the source, rebuild or export `GLYPHFALL_ROOT` as the new checkout path. The resizable window uses app ID `glyphfall-gui`. A tiling compositor can match this ID to float the window. Glyphfall leaves compositor settings alone.

## Shared picker workflow

Windows and Linux share the same renderer and picker. A photo stops redrawing once the transition ends. Videos loop silently at the original playback speed, up to your chosen frame rate.

| Coarse stage | Settled detail |
| :---: | :---: |
| ![Large colored ASCII characters forming a red fish](docs/assets/fall-coarse.png) | ![Smaller, denser characters in the settled wallpaper](docs/assets/fall-settled.png) |

*Two frames rendered by Glyphfall from the bundled samples at 1.45 s and 2.80 s.*

1. **Open File** (Ctrl+O) or **Browse Folder** (Ctrl+Shift+O) selects a candidate. Thumbnails show the original media. **Settings** (Ctrl+,) opens the drawer. Escape closes it. With an active wallpaper, rendering edits apply live to the selected output or all outputs. A short delay groups rapid edits. Only the controls you change are sent to the active wallpaper, so changing the FPS cap does not reset its color, detail, or transition. Valid numbers apply as you type. The **Mouse Ripple** toggle and its **Radius** and **Strength** sliders update live. Editing never selects the file you are browsing.
2. **Apply wallpaper** works immediately after choosing a readable file. **Preview** is optional. It renders locally, holds a still or plays three seconds of video after the transition, then freezes. Cancel stops the preview. Replay runs a completed preview again. An old preview is labeled stale when the selection changes.
3. **Browse Folder** and apply any thumbnail to start from that wallpaper. With at least two supported files, the daemon shuffles the folder **every 2 minutes** by default. Each file plays once per round, and a new round starts with a different file. Change **Shuffle** in the playback row to another whole number of minutes. Set it to **0 (Off)** to keep manual navigation. **Open File** starts with automatic changes off.
4. **Next** advances the active playlist. **Previous** retraces its playback history. After going back, Next goes forward through that history. With no active playlist, the arrows move the candidate selection in the open folder. An **Active** badge identifies the current wallpaper. **Start playlist from folder** starts at the first filename after confirmation.
5. **Pause** freezes the rotation countdown and video. Manual switches still show the chosen file while paused. Resume continues the countdown. A manual switch starts a fresh interval. Closing the picker leaves the daemon and rotation running. Only Apply starts a missing daemon. Use the matching build of both executables for rotation.

**Save defaults** atomically updates the common config, omitting `cols` for Auto. The output target stays local to the window. The picker reports malformed, incompatible or read-only configs without replacing them. Live edits change the active wallpaper and preserve its media clock and pause state. Changing animation settings demonstrates the updated transition when playing. Save defaults persists the settings for future starts. The running daemon retains its startup defaults for later CLI commands that omit options.

The preview renders one named output at native pixel size and scales the result into the window. On Linux other outputs adapt independently. The outgoing picture is an approximation from the daemon's last reported source and media time. If unavailable, the preview labels a neutral background. Preview supports at most 8192 pixels on either side and 16,777,216 pixels total, caps presentation at 60 fps or the chosen lower cap, and queues at most one frame. The desktop keeps the requested FPS cap. Source thumbnails use one decoder and a cache of up to 96 stills.

## Try your first switch on Linux

In a terminal inside your graphical session, run this from the repository root:

```sh
./build/glyphfall daemon
```

In a **second terminal** in the same directory, set the first image, then run the second command to see the falling-letter transition:

```sh
./build/glyphfall set examples/media/landscape.png --transition none
./build/glyphfall set examples/media/scarlet.png --transition fall
```

To try a looping video with a different transition:

```sh
./build/glyphfall set examples/media/motion.mp4 --transition wipe --direction right-to-left
```

When you're done, run `./build/glyphfall stop` or press Ctrl+C in the daemon terminal.

## Controls and configuration

```sh
g=./build/glyphfall
"$g" set "$HOME/Pictures/dusk.jpg" --duration-ms 5000 --start-cols 80 --cols 200
"$g" adjust --cols auto --max-cols 180
"$g" adjust --mouse-ripple --ripple-radius 0.18 --ripple-strength 0.05
"$g" set "$HOME/Videos/ocean.mp4" --fit contain --mono --fps 30
"$g" set "$HOME/Pictures/mist.webp" --output eDP-1 --transition none
"$g" playlist "$HOME/Wallpapers"
"$g" set "$HOME/Wallpapers/dusk.jpg" --interval-minutes 2
"$g" rotation --interval-minutes 5
"$g" rotation --interval-minutes 0
"$g" next
"$g" prev
"$g" pause
"$g" resume
"$g" toggle
```

- Use `status --json` to find actual output names. Omit `--output` for all outputs. Each all-output switch shares one source clock and seed. A returned monitor picks up the last all-output source at steady detail.
- Use `glyphfall adjust` to change settings on the current wallpaper without selecting a new file. Omitted settings are retained. Repeat the same path and settings with `set` for a no-op, or add `--replay`. A failed preparation leaves the current picture visible. A subsequent command can supersede one awaiting its first frame.
- A playlist scans one directory level. `playlist DIRECTORY` starts with the first supported filename and defaults to a two-minute shuffle. `set FILE --interval-minutes N` starts a folder playlist at FILE. A plain CLI `set FILE` stops automatic changes. Use `rotation --interval-minutes N` to change the active timer. Zero disables it. The directory and current entry persist in `$XDG_STATE_HOME/glyphfall/playlist.json`, defaulting to `~/.local/state/glyphfall/playlist.json`. The shuffle history and timer last for the daemon session. After restarting, use next or prev to revisit the saved folder, or start a new playlist.
- Inputs are local PNG, JPEG and static WebP or supported video streams in MP4, MKV and WebM. FFmpeg decodes in software with a bounded four-frame queue. The decoder handles orthogonal orientation, pixel aspect, YUV matrix and range. It rejects non-orthogonal display matrices and frames above 33,554,432 pixels. Playback loops the source as supplied. A cut between the last and first source pictures will remain visible.
- Copy [examples/config.json](examples/config.json) to `$XDG_CONFIG_HOME/glyphfall/config.json` or `~/.config/glyphfall/config.json` if desired. Precedence is client flags, daemon flags, saved JSON, defaults. Restart the daemon after editing. Capture uses its own explicit flags and built-in defaults.

| Setting | Behavior |
|---|---|
| `--transition fall` | Old glyphs and their colors travel down in uneven groups. At the default duration, the new image holds at coarse detail from about 2.23 to 2.77 seconds, refines until 4.82 seconds and settles at 5 seconds. |
| `--transition wipe` | Staggered rows move across the screen. Set `--direction left-to-right` or `right-to-left`. |
| `--duration-ms` | 0–60000, default 5000. Zero or `--transition none` jumps to final detail. Other durations scale the storyboard. |
| `--start-cols`, `--cols` | 8–1024 columns across the full picture. Start defaults to 80 and is capped at the target. Use `--cols auto` to clear a fixed default for each output. Fixed columns override the Auto cap. |
| `--max-cols` | Auto ceiling, 8–1024, default 200. Each output uses its pixel width divided by six, rounded and raised to at least 80, then limited by this ceiling. With defaults, 1920×1080 uses 200 columns and 960×600 uses 160. |
| `--fit cover`, `--fit contain` | Center crop or letterbox, preserving the same composition at every level. |
| `--mono`, `--color`, `--spaces`, `--no-spaces` | Use neutral ink or source colors. Spaces renders blank glyphs. Use `--no-spaces` to restore visible glyphs. |
| `--mouse-ripple`, `--no-mouse-ripple` | Enable or disable the cursor shockwave. Default off. X11 and Windows track the cursor per output; Wayland uses surface pointer focus when available. |
| `--ripple-radius`, `--ripple-strength` | Radius defaults to 0.14 and clamps to 0.04–0.45. Strength defaults to 0.035 and clamps to 0.005–0.12. |
| `--fps`, `--seed` | Default cap 60, range 1–240. Steady playback follows source cadence up to the cap. Default seed 42, range 0–2147483647. |

<details>
<summary>Offscreen captures, troubleshooting, and development</summary>

## Offscreen captures and development

```sh
./demo
./build/glyphfall capture --from demo-out/fixtures/landscape.png \
  --to demo-out/fixtures/scarlet.png --dir build/inspection --size 1920x1080 --seed 42 \
  --times 0,0.36,0.98,1.52,2.24,2.59,3.39,4.02,4.83,5.00,5.70
media/tests/run.sh demo-out/fixtures
python tests/integration/check.py build/glyphfall demo-out/fixtures build/qa
python bench/run.py build/glyphfall demo-out/fixtures build/bench
```

The demo builds if needed, creates original fixtures and writes both directions as raw PNG sequences, a 60 fps movie, a full-frame sheet and 1:1 crops to `demo-out/`. Use a fresh destination, e.g. `./demo /tmp/my-glyphfall-demo`, to keep previous captures. Without `--times`, capture uses inclusive virtual time from zero through `--seconds` (default 5.7) at the selected frame rate. Use `--old-time` to choose the outgoing video frame. Set `GLYPHFALL_REFINE_BLEND=1` for the alternate refinement comparison.

For isolated desktop testing with KWin, D-Bus and Xwayland available, run `tests/isolated.sh wayland build/glyphfall demo-out/fixtures` and the equivalent with `x11`. See [platform notes](platform/README.md) for direct smoke tests. For timing, start the daemon with `GLYPHFALL_TRACE=/tmp/glyphfall.csv` and after stopping it run `python bench/native.py /tmp/glyphfall.csv`.

## Integration and troubleshooting

- Use the same user and private `XDG_RUNTIME_DIR` (0700) in both terminals. A missing socket usually means the daemon has exited. Its terminal prints startup and driver errors.
- A native Wayland compositor must advertise `zwlr_layer_shell_v1`. Check `wayland-info | grep zwlr_layer_shell_v1` if wayland-utils is installed. An Xwayland session inside an incompatible compositor cannot supply a native Wayland background. For X11 use an Xorg session with SHAPE 1.1 and preferably RandR 1.3 or newer. Desktop icon managers can cover lowered windows.
- For automatic startup, add the absolute executable path followed by `daemon` to the session's startup commands. Bind `next`, `prev` and `toggle` through your window manager. [Optional Hyprland Lua example](examples/hyprland.lua) follows the [bind documentation](https://wiki.hypr.land/0.57.0/configuring/core/binds/) and [startup API](https://wiki.hypr.land/configuring/core/autostart/). Use absolute paths there if the binary is outside PATH.
- See the [control protocol](control/README.md), [rendering notes](docs/architecture.md), [visual checklist](visual/README.md), [benchmarks](docs/benchmarks.md), and [third-party notices](THIRD_PARTY_NOTICES.md).

</details>

## License

Glyphfall code is licensed under [GPL-3.0-or-later](LICENSE). See [third-party notices](THIRD_PARTY_NOTICES.md) and [Windows dependency sources](packaging/windows-sources.md). The two wallpapers shown in the demo belong to their respective creators. Bring your own images and videos to use with Glyphfall.
