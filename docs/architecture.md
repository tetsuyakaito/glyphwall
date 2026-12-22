# Rendering and playback notes

- OpenGL 4.3 calls run on the event thread with a current desktop GL context (EGL on Linux or WGL on Windows). Destroy GPU objects before shutting down the context. Decoder workers pass immutable frames through a bounded queue; capture can decode synchronously for reproducible frame samples.
- The renderer calibrates glyph coverage using `fonts/mono.ttf`. A grid stays valid until its backing storage is reanalyzed, retained or reset. An interrupted switch snapshots the most recent complete composite as its outgoing image.
- Grid coordinates start at the top left. Media and atlas texture row zero is the top, while the output framebuffer starts at the bottom. Snapshot sampling accounts for that difference. Cells are twice as tall as they are wide.
- Wayland uses layer shell. The X11 backend creates a desktop window. The Linux backends share EGL setup. CMake generates Wayland bindings from the vendored XML files.
- Mouse Ripple samples a per-output cursor position and feeds a smoothed velocity impulse with exponential decay into the motion pass. Windows uses `GetCursorPos` against the primary monitor rectangle; X11 uses `XQueryPointer` and RandR output origins (including negative offsets); Wayland listens for `wl_pointer` surface motion and leaves the ripple idle when the click-through background surface has no pointer focus. UV coordinates are top-left-origin, matching the public glyph grid and `pixel()` in `shaders/motion/raster.glsl`.
- See `glyphfall --help` for capture flags, or follow the [offscreen examples](../README.md#offscreen-demo-and-checks). Desktop clients talk to the daemon over the [local control protocol](../control/README.md).

## Shared engine and native boundaries

The CLI, daemon, capture and picker preview use the Qt-free `gf_core` target. The picker links
Qt Quick separately. CMake selects the Linux shell backends, EGL and Unix sockets or the Windows
Explorer host, WGL and local named pipes. The preview worker owns its own offscreen context.
`src/resources.cpp` locates the font and shader tree. `src/scene.cpp` manages the active source
and transitions. `src/daemon.cpp` owns playback and forwards native events to shared logic.

On Windows the daemon owns the tray. The host validates the icon view and wallpaper layer before
showing a non-activating child. A failed attach is recoverable. The real desktop keeps WGL
on its private anchor. It copies the finished GPU framebuffer into a reusable bottom-up BGRA
buffer and sends it to the layered child with SetDIBitsToDevice. A monitor-sized WGL swap
chain entered fullscreen graphics mode on desktop focus on the tested AMD driver even with
correct shell window order. Only the diagnostic host swaps a WGL window. The composed path
adds one readback per drawn frame. A settled photo does no continuous copying. A Stop policy
releases the child, buffer, scene and decoder.

## Add a shared effect or control

1. Define a default and type in `include/glyphfall/core.hpp`. Update parsing, limits and
   serialization in `control/options.cpp`. Test invalid values and omitted defaults.
2. For transitions, define stages in `motion/timeline.cpp` and implement the effect in
   `motion/motion.cpp` and `shaders/motion/`. Keep media clocks independent of frame caps. Mouse
   Ripple state lives in `motion/ripple.cpp`; platform backends provide output-local normalized
   cursor coordinates. The shader receives the cursor UV, decaying energy, radius, strength and
   output aspect ratio, and returns before displacement when disabled or settled.
3. Bind the shared control in `gui/SettingsPanel.qml` and update the changed-key handling in
   `gui/Controller.cpp`. Test preview cancellation, explicit Apply and edits to active keys.
4. Extend the option and motion tests and the cases in `tests/parity.py`. Run both CLI and
   GUI builds on each OS as described in the [acceptance guide](windows-acceptance.md).
