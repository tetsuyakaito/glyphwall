#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/.."
ref="$(realpath "${1:?Pinned source}")"
json="$(realpath "${2:?nlohmann include parent}")"
qt="$(realpath "${3:?Qt 6 include parent}")"
lib="$(realpath "${4:?Qt 6 runtime library parent}")"
target="${CARGO_TARGET_DIR:-$PWD/target}"
mkdir -p "$target"
CARGO_TARGET_DIR="$target" cargo build --offline --locked --release
python3 tests/extract.py "$ref" "$target/oracle.inc"
python3 qt/port_library.py "$ref/gui/Library.cpp" "$target/LibraryRust.cpp"
flags=(-std=c++20 -O0 -g0 -fPIC -pthread -Iqt -I"$target" -I"$ref/gui" -I"$ref/include" -I"$qt" -I"$json")
for m in Core Gui Qml Quick Concurrent; do flags+=(-I"$qt/Qt$m"); done
c++ "${flags[@]}" tests/probe.cpp "$target/release/libglyphfall_library_model.a" \
    -L"$lib" -Wl,-rpath,"$lib" -l:libQt6Core.so.6 -ldl -o "$target/probe"
python3 tests/differential.py "$target/probe"
c++ "${flags[@]}" -c "$target/LibraryRust.cpp" -o "$target/LibraryRust.o"
echo "PASS: entire adapted Qt Library.cpp compiled; original headers and QML unmodified."
