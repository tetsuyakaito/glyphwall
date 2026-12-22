# Linux guide

## Linux desktop support

| Desktop | Status |
| --- | --- |
| **Wayland** | Needs `zwlr_layer_shell_v1`. Tested on Arch with Niri and in isolated KWin sessions. Other wallpaper layers may cover Glyphfall. |
| **X11** | Experimental. Tested in isolated Xwayland. A full Xorg desktop still needs testing. |
| **GNOME Wayland** | Requires a compatible layer-shell compositor. |

See the [Arch setup and Linux quickstart](../README.md#build-from-source-on-arch) for dependencies and the first run.

The presets require CMake 3.21 or newer. A conventional build also works with `cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release` and `cmake --build build -j6`. Rebuild after a major FFmpeg or other library upgrade. Build-tree binaries resolve assets from the source tree. Set `GLYPHFALL_ROOT` to the project directory to override this path.

## Controls and configuration

```sh
g=./build/glyphfall
"$g" set "$HOME/Pictures/dusk.jpg" --duration-ms 5000 --start-cols 80 --cols 200
"$g" adjust --cols auto --max-cols 180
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
- Copy [examples/config.json](../examples/config.json) to `$XDG_CONFIG_HOME/glyphfall/config.json` or `~/.config/glyphfall/config.json` if desired. Precedence is client flags, daemon flags, saved JSON, defaults. Restart the daemon after editing. Capture uses its own explicit flags and built-in defaults.

| Setting | Behavior |
|---|---|
| `--transition fall` | Old glyphs and their colors travel down in uneven groups. At the default duration, the new image holds at coarse detail from about 2.23 to 2.77 seconds, refines until 4.82 seconds and settles at 5 seconds. |
| `--transition wipe` | Staggered rows move across the screen. Set `--direction left-to-right` or `right-to-left`. |
| `--duration-ms` | 0–60000, default 5000. Zero or `--transition none` jumps to final detail. Other durations scale the storyboard. |
| `--start-cols`, `--cols` | 8–1024 columns across the full picture. Start defaults to 80 and is capped at the target. Use `--cols auto` to clear a fixed default for each output. Fixed columns override the Auto cap. |
| `--max-cols` | Auto ceiling, 8–1024, default 200. Each output uses its pixel width divided by six, rounded and raised to at least 80, then limited by this ceiling. With defaults, 1920×1080 uses 200 columns and 960×600 uses 160. |
| `--fit cover`, `--fit contain` | Center crop or letterbox, preserving the same composition at every level. |
| `--mono`, `--color`, `--spaces`, `--no-spaces` | Use neutral ink or source colors. Spaces renders blank glyphs. Use `--no-spaces` to restore visible glyphs. |
| `--fps`, `--seed` | Default cap 60, range 1–240. Steady playback follows source cadence up to the cap. Default seed 42, range 0–2147483647. |

## Integration and troubleshooting

- Use the same user and private `XDG_RUNTIME_DIR` (0700) in both terminals. A missing socket usually means the daemon has exited. Its terminal prints startup and driver errors.
- A native Wayland compositor must advertise `zwlr_layer_shell_v1`. Check `wayland-info | grep zwlr_layer_shell_v1` if wayland-utils is installed. An Xwayland session inside an incompatible compositor cannot supply a native Wayland background. For X11 use an Xorg session with SHAPE 1.1 and preferably RandR 1.3 or newer. Desktop icon managers can cover lowered windows.
- For automatic startup, add the absolute executable path followed by `daemon` to the session's startup commands. Bind `next`, `prev` and `toggle` through your window manager. [Optional Hyprland Lua example](../examples/hyprland.lua) follows the [bind documentation](https://wiki.hypr.land/0.57.0/configuring/core/binds/) and [startup API](https://wiki.hypr.land/configuring/core/autostart/). Use absolute paths there if the binary is outside PATH.
