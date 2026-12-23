#!/usr/bin/env bash
set -euo pipefail
ref=$(realpath "${1:?path to the pinned C++ checkout}")
[[ "$(git -C "$ref" rev-parse HEAD)" == 0f116dcf5f874911bbeea8f7b94891472deda453 ]]
[[ -z "$(git -C "$ref" status --porcelain)" ]]
cd "$(dirname "$0")/.."
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
c++ -std=c++20 -ffp-contract=off -O2 -I"$ref/include" -I"$ref" tests/oracle.cpp "$ref/motion/timeline.cpp" -o "$tmp/oracle"
"$tmp/oracle" > "$tmp/reference"
CARGO_TARGET_DIR="$tmp/build" cargo run --offline --quiet --release > "$tmp/rust"
diff -q "$tmp/reference" "$tmp/rust"
awk '{n[$1]++} END {printf "Matching stage records: %d; matching column texels: %d\n",n["S"],n["C"]}' "$tmp/reference"
