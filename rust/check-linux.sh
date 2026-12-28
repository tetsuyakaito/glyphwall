#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/.."
export GLYPHFALL_ROOT="$PWD" GLYPHFALL_FIXTURES="$PWD/examples/media"
export CARGO_TARGET_DIR="$PWD/build-rust-linux/target"
mkdir -p "$CARGO_TARGET_DIR"
scratch=$(mktemp -d "$PWD/build-rust-linux/check.XXXXXXXX")
export XDG_CONFIG_HOME="$scratch/config" XDG_STATE_HOME="$scratch/state"
export XDG_CACHE_HOME="$scratch/cache" XDG_RUNTIME_DIR="$scratch"
export EGL_PLATFORM=surfaceless LIBGL_ALWAYS_SOFTWARE=1
export GLYPHFALL_HD_FIXTURE="$scratch/hd.mp4"
ffmpeg -nostdin -v error -i "$GLYPHFALL_FIXTURES/motion.mp4" -vf scale=1920:1080 \
    -c:v libx264 -threads 3 -pix_fmt yuv420p -an "$GLYPHFALL_HD_FIXTURE"
manifest() { printf 'rust/modules/%s/Cargo.toml' "$1"; }
cargo build --locked --release --manifest-path "$(manifest linux-cli)"
"$CARGO_TARGET_DIR/release/glyphfall" --version
for module in linux-transport client-bridge daemon-control engine linux-cli linux-x11-daemon \
    media-clock media-postprocess atlas motion playlist settings control-wire cli; do
    cargo test --locked --manifest-path "$(manifest "$module")" --lib
done
cargo test --locked --manifest-path "$(manifest linux-cli)" --test routes
cargo test --locked --manifest-path "$(manifest client-bridge)" --test bridge
cargo test --locked --manifest-path "$(manifest offscreen)" --test atlas_bands
cargo test --locked --manifest-path "$(manifest media-postprocess)" --test orientation
cargo test --locked --manifest-path "$(manifest motion)" --test reuse
cargo test --locked --manifest-path "$(manifest media-native)" --test live_worker -- --ignored --test-threads=1
# Run each scenario in its own process with a fresh trace destination.
pbuffer() {
    cargo run --locked --manifest-path "$(manifest linux-x11-daemon)" --example pbuffer_smoke -- "$PWD" "$@"
}
pbuffer
pbuffer "$scratch/resize.csv"
pbuffer --trace-sinks "$scratch"

if [[ "${1:-}" == --desktop ]]; then
    # Use separate servers even when run from an active desktop.
    unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET SWAYSOCK
    binary="$CARGO_TARGET_DIR/release/glyphfall"
    python rust/check-desktop.py sway "$binary"
    for mode in x11 niri; do
        xvfb-run -a -s "-screen 0 1024x768x24 -nolisten tcp" python rust/check-desktop.py "$mode" "$binary"
    done
fi
