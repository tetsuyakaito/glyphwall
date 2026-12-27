# Glyphfall Windows x64 presentation component

Rust recovery of the Windows wallpaper presentation lifecycle in
`platform/windows.cpp` at Glyphfall commit
`0f116dcf5f874911bbeea8f7b94891472deda453`, licensed GPL-3.0-or-later.
The checked-in `../windows-host` dependency is the already tested Explorer
host discovery checkpoint.

`Presentation` handles lazy attach, primary monitor size, first frame
visibility, window invalidation, Explorer/display notifications, exponential
retry, explicit reset, unload/hide, and dispatch deadlines. Its x64 Windows
adapter creates only a non-activating, disabled, layered child for wallpaper
presentation. It uses a private message receiver and allocates one reusable,
positive-height BGRA DIB per active surface. As in the reference, OpenGL
should stay on the separate private WGL drawable.

`BgraFrame::Readback` can read a completed frame into the persistent DIB
buffer. Use OpenGL BGRA/unsigned byte with bottom-up rows; the buffer length
is exactly `width * height * 4`. Follow the reference daemon order:
refresh/output size, begin, render, submit, present. Unload with `hide()`. The
Windows adapter is thread-bound and does not run a native diagnostic window;
the diagnostic decision logic is covered only by portable simulation. Window
notifications are synchronized to the lifecycle after message dispatch; the
native ABI/link check does not verify reentrancy or message timing.

## Verification

- `cargo test --locked` checks DIB sizing and layout.
- `python3 tests/differential.py /path/to/pinned/glyphwall` builds the original
  lifecycle functions unmodified with mock OS and renderer operations, then
  compares the Rust outputs and side-effect call trace on the same sequence.
  The data covers six distinct errors, surface destruction, resize and shell
  change, pre/post-show validation, explicit and exponential retry, and all
  exercised error recovery paths.
- The x64 MinGW C ABI assertions in `tests/native-abi.c` validate Windows
  headers and flags. Rust const assertions check the corresponding layouts.
- `cargo build --release --locked --target x86_64-pc-windows-gnu --bin
  presentation-native-link` links the Windows wallpaper path and exposes its
  expected imports. The probe without arguments does not request wallpaper;
  do not run it with arguments on a desktop without an explicit test plan
  because it attempts to show black wallpaper until the probe exits.

Evidence here includes portable differential tests and Windows x64 link
verification only. Explorer restart on a real Windows desktop, correct visual
layering behind icons, Win32 timing, WGL-backed pixels, display changes,
native diagnostic mode, daemon and picker wiring, and installer behavior are
not established by these tests.
