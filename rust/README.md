# Glyphfall Rust preview for Linux and Windows

Both platforms share the media clock, decoding, pixel transforms, motion,
font atlas, rendering, settings and playlist code. The default CMake build
continues to use C++. The Cargo builds cover the CLI and daemon. The picker
still uses Qt and C++ adapters and needs separate desktop validation.

## Windows x64

Use Rust 1.88 or later with the x86_64-pc-windows-gnu toolchain, Python 3,
and a matching MSYS2 UCRT64 compiler, FreeType and FFmpeg development files.
Put the compiler and runtime DLLs on PATH. When using a separate SDK, set
GLYPHFALL_FFMPEG_INCLUDE and GLYPHFALL_FFMPEG_LIBDIR to its include and lib
directories and add the library directory to RUSTFLAGS with -L native=PATH.

From the repository root in PowerShell, run

```powershell
./rust/check-windows.ps1
```

The script builds `build-integration/debug/glyphfall.exe`, checks the WGL
probe, runs component tests and checks the private stage verifier. It uses
temporary test settings and does not start a wallpaper daemon. To check the
binary version, run `./build-integration/debug/glyphfall.exe --version`.

### Integration checkpoint

The Windows modules come from the December 24 RAM and desktop resume
candidate. The primary-display policy ignores windows verified to be behind
the foreground Explorer desktop. Manual pause and explicit rules still apply.
The shared renderer uploads six font bands using one scratch buffer. The
decoder reuses RGBA storage for flips, half turns and square quarter turns.
Rectangular axis swaps keep their separate output buffer.

Edit the top-level crates under `rust/modules` for atlas, motion, media-clock
and media-postprocess. Nested Cargo manifests point at those same library
sources so existing build commands continue to work. Component notes on
older recovery bundles describe earlier experiments. Use this guide for
the integrated tree.

Before release, verify native Linux playback, Windows Explorer ordering,
game-to-desktop resume, the live picker Apply flow and installation. A
successful capture does not exercise desktop placement or the live tray.

### Extended Windows checks

Run `./rust/check-windows.ps1 -HD` with an FFmpeg executable that provides
libx264 to compare decoded pixels, timestamps and durations for 210 frames
across playback loops. Add `-GPU` on an OpenGL 4.3 machine to check offscreen
WGL readback. Neither option attaches a window to Explorer.

## Linux build and check

Run `bash rust/check-linux.sh` from the repository root on x86-64 Linux for
the automated suite. It needs Rust, the Linux build dependencies, FFmpeg
with libx264 and Mesa software EGL. It uses private XDG paths under
`build-rust-linux`, tests real sequence-packet sockets and checks playback,
resize timing and trace errors on offscreen surfaces.

Use `bash rust/check-linux.sh --desktop` as an ordinary user to also test
X11 on Xvfb, headless Sway and Niri nested on Xvfb. This needs Python,
xorg-server-xvfb, xorg-xauth, sway, niri and libxkbcommon-x11 on Arch.
These virtual displays leave your current desktop alone.

The [CI workflow](../.github/workflows/rust.yml) runs the Linux suite and
the Windows HD checks. It does not install the app or change a wallpaper.

Use the [Linux build dependencies](../README.md#linux-quickstart) plus a current
stable Rust toolchain and Cargo. Run these commands from the repository root.

```sh
export GLYPHFALL_ROOT="$PWD"
export CARGO_TARGET_DIR="$PWD/rust/target"
cargo build --locked --release --manifest-path rust/modules/linux-cli/Cargo.toml
rust/target/release/glyphfall --version
cargo test --locked --manifest-path rust/modules/linux-cli/Cargo.toml
cargo test --locked --manifest-path rust/modules/media-native/media-clock/Cargo.toml
```

Keep GLYPHFALL_ROOT set so the renderer can find the shared shaders and fonts.
The preview uses the same control socket as the default build. Stop any existing
Glyphfall daemon before trying the preview on your desktop.

## Check HD video playback

The streaming worker keeps one future picture for frames at least as large as
1920 × 1080 RGBA. This limits decoded pictures in the queue. Total process
memory also depends on the codec, graphics driver and display setup.

The following test compares each decoded picture, timestamp and duration
against the synchronous decoder across loop boundaries. It uses FFmpeg with
libx264 and writes the fixture under the ignored build directory.

```sh
mkdir -p rust/target
export GLYPHFALL_FIXTURES="$PWD/examples/media"
export GLYPHFALL_HD_FIXTURE="$PWD/rust/target/motion-hd.mp4"
ffmpeg -y -v error -i "$GLYPHFALL_FIXTURES/motion.mp4" -vf scale=1920:1080 \
  -c:v libx264 -threads 3 -pix_fmt yuv420p -an "$GLYPHFALL_HD_FIXTURE"
cargo test --locked --manifest-path rust/modules/media-native/Cargo.toml \
  --test live_worker -- --ignored --test-threads=1
```

Some differential test scripts require a separate clean C++ checkout at
`0f116dcf5f874911bbeea8f7b94891472deda453`. They verify the reference revision
before comparing results.
