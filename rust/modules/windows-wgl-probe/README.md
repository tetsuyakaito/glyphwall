# Glyphfall WGL desktop readback integration

This source delta connects corrected Glyphwall Rust **Bundle 10**'s private
WGL renderer to the recovered native Windows desktop presentation component.
The renderer emits positive-height (bottom-up) BGRA bytes directly into the
reusable Windows DIB buffer, without an intermediate RGBA-to-BGRA CPU copy
or a desktop-sized swap chain. The original WGL private drawable remains
separate from Explorer. Upper layers continue to handle daemon, picker,
user settings, playlists, CLI protocol, and session lifetime.

## Source and reproduction

- Pinned original C++: `0f116dcf5f874911bbeea8f7b94891472deda453`.
- Corrected Bundle 10 source SHA-256:
  `a821fd307a41a19dd4f675f660d267db6bd574da29ac850345855bb564878581`.
- The probe links the shared renderer and Windows presentation crate.

From the repository root, with the Windows SDK dependencies in the Rust README, run

```sh
cargo build --locked --manifest-path rust/modules/windows-wgl-probe/Cargo.toml --target x86_64-pc-windows-gnu
```

The asset root must contain the original shaders and font. By default the
probe opens only an offscreen context and asserts exact output bytes; it
does **not** attach to the Windows desktop. On an authorized dedicated
Windows desktop test host, adding `--present` after the asset root selects
an explicit four-second wallpaper test with a synthetic gradient. It then
detaches. This mode is **not executed or verified** in the current evidence,
and the probe intentionally aborts if the monitor size changes during this
brief real-desktop test. Do not pass that flag on a user's machine without
authorization.

## Actual evidence

- Linux headless EGL/llvmpipe: repeated offscreen native GL BGRA output
  matched channel-swizzled reference RGBA output at all 2,662,155 pixels,
  across 45 frames spanning all three transitions and three output sizes.
- Linux CLI regression: 19 PNGs, 19 grid dumps and 32 deterministic CSV
  rows matched the pre-patch binary; all four fixture transcript digests
  also matched the recorded C++ comparison in Bundle 10. Wall-time and RSS
  values are not a byte-equivalence claim.
- Windows x64 MinGW: executable cross-link imported native WGL, GDI DIB
  upload, Win32 child-window and Explorer request methods. The executable
  itself is not included in this source delta. No Windows runtime, actual
  desktop behavior, Explorer recovery, installer, or complete app claim.
