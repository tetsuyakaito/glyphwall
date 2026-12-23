#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
reference="$(realpath "${1:?Pass the pinned C++ checkout}")"
cd "$(dirname "$0")/.."
test "$(git -C "$reference" rev-parse HEAD)" = 0f116dcf5f874911bbeea8f7b94891472deda453
git -C "$reference" diff --quiet HEAD -- gui/FolderState.cpp
temporary="$(mktemp -d)"
trap 'rm -f "$temporary/oracle" "$temporary/original-history.inc"; rmdir "$temporary"' EXIT
sed -n '/^FolderState FolderState::load/,/^\/\/ Browser history/{ /^\/\/ Browser history/d; p; }' \
  "$reference/gui/FolderState.cpp" > "$temporary/original-history.inc"
"${CXX:-c++}" -std=c++20 -fPIC -O1 -I"$temporary" ${QT_CFLAGS:-$(pkg-config --cflags Qt6Core)} \
  tests/oracle.cpp ${QT_LIBS:-$(pkg-config --libs Qt6Core)} -o "$temporary/oracle"
target="${CARGO_TARGET_DIR:-$PWD/target}"
"${CARGO:-cargo}" build --locked
python3 tests/parity.py "$temporary/oracle" "$target/debug/glyphfall-folder-state"
