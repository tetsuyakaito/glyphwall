# Picker guide

Windows and Linux share the same renderer and picker. A photo stops redrawing once the transition ends. Videos loop silently at the original playback speed, up to your chosen frame rate.

| Coarse stage | Settled detail |
| :---: | :---: |
| ![Large colored ASCII characters forming a red fish](assets/fall-coarse.png) | ![Smaller, denser characters in the settled wallpaper](assets/fall-settled.png) |

*Two frames rendered by Glyphfall from the bundled samples at 1.45 s and 2.80 s.*

1. **Open File** (Ctrl+O) or **Browse Folder** (Ctrl+Shift+O) selects a candidate. Thumbnails show the original media. **Settings** (Ctrl+,) opens the drawer. Escape closes it. With an active wallpaper, rendering edits apply live to the selected output or all outputs. A short delay groups rapid edits. Only the controls you change are sent to the active wallpaper, so changing the FPS cap does not reset its color, detail, or transition. Valid numbers apply as you type. Editing never selects the file you are browsing.
2. **Apply wallpaper** works immediately after choosing a readable file. **Preview** is optional. It renders locally, holds a still or plays three seconds of video after the transition, then freezes. Cancel stops the preview. Replay runs a completed preview again. An old preview is labeled stale when the selection changes.
3. **Browse Folder** and apply any thumbnail to start from that wallpaper. With at least two supported files, the daemon shuffles the folder **every 2 minutes** by default. Each file plays once per round, and a new round starts with a different file. Change **Shuffle** in the playback row to another whole number of minutes. Set it to **0 (Off)** to keep manual navigation. **Open File** starts with automatic changes off.
4. **Next** advances the active playlist. **Previous** retraces its playback history. After going back, Next goes forward through that history. With no active playlist, the arrows move the candidate selection in the open folder. An **Active** badge identifies the current wallpaper. **Start playlist from folder** starts at the first filename after confirmation.
5. **Pause** freezes the rotation countdown and video. Manual switches still show the chosen file while paused. Resume continues the countdown. A manual switch starts a fresh interval. Closing the picker leaves the daemon and rotation running. Only Apply starts a missing daemon. Use the matching build of both executables for rotation.

**Save defaults** atomically updates the common config, omitting `cols` for Auto. The output target stays local to the window. The picker reports malformed, incompatible or read-only configs without replacing them. Live edits change the active wallpaper and preserve its media clock and pause state. Changing animation settings demonstrates the updated transition when playing. Save defaults persists the settings for future starts. The running daemon retains its startup defaults for later CLI commands that omit options.

The preview renders one named output at native pixel size and scales the result into the window. On Linux other outputs adapt independently. The outgoing picture is an approximation from the daemon's last reported source and media time. If unavailable, the preview labels a neutral background. Preview supports at most 8192 pixels on either side and 16,777,216 pixels total, caps presentation at 60 fps or the chosen lower cap, and queues at most one frame. The desktop keeps the requested FPS cap. Source thumbnails use one decoder and a cache of up to 96 stills.

## Linux picker details

The default build does not search for Qt. To build the picker, add Qt 6.5 or newer with Quick, Quick Controls 2, Quick Dialogs, Concurrent, SVG and, for the tests, Qt Test. On Arch these come from `qt6-base`, `qt6-declarative` and `qt6-svg`. Include `qt6-wayland` for the native Wayland session. The preview needs surfaceless EGL and desktop OpenGL 4.3, even when the window uses X11.

Launching without an argument reopens the last confirmed folder, even when a different playlist is playing. Glyphfall restores the selected thumbnail, following the active wallpaper when that playlist is in the same folder. If the folder is missing or unreadable, it tries the live playlist and then the saved playlist. A file or folder argument opens that path directly, for example `./build-gui/glyphfall-gui examples/media`.

**Browse Folder** shows subfolders and static image and video thumbnails. Click a subfolder to enter it. Search filters names in the current folder. You can also type a path with Ctrl+L or go up with Alt+Up. Optionally select a thumbnail, then click **Use this folder** to load every supported wallpaper in that folder. Escape or Cancel leaves Sources unchanged. Browsing and reopening leave playback alone.

The picker remembers your folder and selection in `$XDG_STATE_HOME/glyphfall/picker.json` (default `~/.local/state/glyphfall/picker.json`). Opening a single file leaves that history intact.

The Linux picker embeds QML and icons. It looks for the matching `glyphfall` beside itself, and both binaries use the compiled source path for `shaders/` and `fonts/`. If you move the source, rebuild or export `GLYPHFALL_ROOT` as the new checkout path. The resizable window uses app ID `glyphfall-gui`. A tiling compositor can match this ID to float the window. Glyphfall leaves compositor settings alone.
