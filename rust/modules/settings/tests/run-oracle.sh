#!/bin/sh
set -eu
reference=${1:?Usage: tests/run-oracle.sh /path/to/pinned/glyphwall [nlohmann-include-dir]}
include=${2:-/usr/include}
case "$reference" in /*) ;; *) reference=$(cd "$reference" && pwd);; esac
case "$include" in /*) ;; *) include=$(cd "$include" && pwd);; esac
[ "$(git -C "$reference" rev-parse HEAD)" = 0f116dcf5f874911bbeea8f7b94891472deda453 ] || { echo "unexpected Glyphwall commit" >&2; exit 1; }
git -C "$reference" diff --quiet HEAD -- control/options.cpp include/glyphfall/app.hpp include/glyphfall/core.hpp || { echo "reference files were edited" >&2; exit 1; }
cd "$(dirname "$0")/.."
mkdir -p target/oracle
c++ -std=c++20 -O1 -I"$reference/include" -I"$reference" -I"$include" oracle/options.cpp -o target/oracle/linux
c++ -std=c++20 -O1 -DGLYPH_TEST_WINDOWS_WHITELIST -I"$reference/include" -I"$reference" -I"$include" oracle/options.cpp -o target/oracle/windows-whitelist
cargo test --locked
cargo build --locked --bin settings-probe
python3 tests/differential.py target/oracle/linux target/oracle/windows-whitelist target/debug/settings-probe --stress
