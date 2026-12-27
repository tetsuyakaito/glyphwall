# Glyphfall Rust Windows Explorer host selection

Port of the `above`, `dimensions`, `covers`, `Shell::valid`, `locate` and
`discover` behavior from `platform/windows.cpp` at
`0f116dcf5f874911bbeea8f7b94891472deda453` in
https://github.com/tetsuyakaito/glyphwall (GPL-3.0-or-later). The Rust library
generates no UI. It determines whether a candidate shell window can safely
host Glyphfall and whether an existing presentation child is still valid.

The `Windows` trait supplies OS observations. On x64 Windows,
`native::Win32` implements it against User32 and Kernel32. Following the
original application lifecycle, call `discover` only after the first wallpaper
frame is ready: it can send Explorer two bounded split requests. The app is
responsible for creating and tracking its own HWND, collecting primary display
bounds, display-change handling, and rendering. This crate doesn't implement
those parts. The mock oracle doesn't create windows or touch anyone's desktop.

## Verification

- `cargo test --locked`
- `python3 tests/differential.py /path/to/pinned/glyphwall` requires a C++20
  compiler, Git, Cargo and Python 3. It extracts original discovery and
  validation function bodies from the pinned Git blob unchanged and compiles
  them with a simulated Win32 window graph. It compares 15 fields byte for byte.
  Cases vary z-order, shell/process identity, missing or stale handles,
  visibility, bounds, class, layered style, bounded walks, and phase outcomes.
- `cargo build --locked --lib --target x86_64-pc-windows-gnu` builds the library
  including the real Win32 adapter for Windows. A target library build does not
  prove linking or running a whole Windows application.

No real Explorer, HWND lifetime races, shell restart, compositor, wallpaper
presentation, frame upload, driver, or installer tests were run. Evidence
covers only this module. Port assumes rectangles with representable signed
32-bit dimensions, as produced on normal displays.
