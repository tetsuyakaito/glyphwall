#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/.."
ref="$(realpath "${1:?Pinned original checkout}")"
preview="$(realpath "${2:?Existing picker-preview target}")"
model="$(realpath "${3:?Existing Rust library-model target}")"
model_src="$(realpath "${4:?Existing library-model source}")"
target="${CARGO_TARGET_DIR:?Thumbnail build target}"
qt="${QT_DEV:?Qt include parent}"
qtl="${QT_EXTRA_LIB:?Qt library path}"
ffl="${GLYPHFALL_FFMPEG_LIBDIR:?FFmpeg library path}"
nlo="${NLOHMANN_INCLUDE:?nlohmann include parent}"
cargo build --offline --locked --release
python3 tests/extract.py "$ref" "$target/original-thumbnail.inc"
python3 qt/port_thumbnail.py "$ref/gui/Library.cpp" "$target/LibraryThumbnailRust.cpp" "$model_src/qt/port_library.py"
flags=(-std=c++20 -O0 -g0 -fPIC -pthread -Iqt -I"$model_src/qt" -I"$target" -I"$ref/include" -I"$ref/gui"
       -I"$qt" -I"$nlo")
for m in Core Gui Qml Quick Concurrent; do flags+=(-I"$qt/Qt$m"); done
c++ "${flags[@]}" tests/probe.cpp "$preview/media.o" "$target/release/libglyphfall_thumbnail_decode.a" \
    "$model/release/libglyphfall_library_model.a" -L"$qtl" -Wl,-rpath,"$qtl" -L"$ffl" \
    -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -lavformat -lavcodec -lavutil -lswscale -ldl -o "$target/probe"
python3 tests/fixtures.py "$target/probe" "$ref"
c++ "${flags[@]}" -c "$target/LibraryThumbnailRust.cpp" -o "$target/LibraryThumbnailRust.o"
nm -uC "$target/LibraryThumbnailRust.o" > "$target/library-unresolved.txt"
if grep -q 'gf::Decoder' "$target/library-unresolved.txt"; then
    echo "Unexpected C++ decoder linkage in adapted Library" >&2; exit 1
fi
echo "PASS: combined migrated Library translation unit compiled without any C++ Decoder reference."
# Reuse previously verified GUI-less model harness; do not link C++ media.o.
c++ "$model/model-smoke.o" "$preview/moc_Library.o" "$target/LibraryThumbnailRust.o" \
    "$target/release/libglyphfall_thumbnail_decode.a" "$model/release/libglyphfall_library_model.a" \
    -L"$qtl" -Wl,-rpath,"$qtl" -L"$ffl" -l:libQt6Quick.so.6 -l:libQt6Qml.so.6 \
    -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -lavformat -lavcodec -lavutil -lswscale -ldl -pthread \
    -o "$target/rust-thumbnail-model"
"$target/rust-thumbnail-model"
