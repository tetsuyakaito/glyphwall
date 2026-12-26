# Glyphfall Rust preview for Linux

Build the command-line client and wallpaper daemon from this directory's crates.
The default CMake build continues to use the C++ engine. The picker components
here include Qt and C++ adapters. The Cargo command below builds the CLI and
daemon only.

## Build and check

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
