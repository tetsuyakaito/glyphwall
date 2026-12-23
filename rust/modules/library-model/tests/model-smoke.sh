#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/.."
ref="$(realpath "${1:?Pinned source}")"
preview="$(realpath "${2:?Existing picker-preview build output}")"
target="${CARGO_TARGET_DIR:?Rust library build target}"
qt="${QT_DEV:?Qt6 headers}"
nlo="${NLOHMANN_INCLUDE:?nlohmann header parent}"
qtlib="${QT_EXTRA_LIB:?Qt6 library parent}"
ffl="${GLYPHFALL_FFMPEG_LIBDIR:?FFmpeg SDK library path}"
flags=(-std=c++20 -O0 -g0 -fPIC -pthread -I"$ref/gui" -I"$ref/include" -I"$qt" -I"$nlo")
for m in Core Gui Qml Quick Concurrent; do flags+=(-I"$qt/Qt$m"); done
c++ "${flags[@]}" -c tests/model-smoke.cpp -o "$target/model-smoke.o"
for model in original rust; do
    if [[ "$model" == original ]]; then objs=("$preview/Library.o");
    else objs=("$target/LibraryRust.o" "$target/release/libglyphfall_library_model.a"); fi
    c++ "$target/model-smoke.o" "$preview/moc_Library.o" "$preview/media.o" "${objs[@]}" \
        -L"$qtlib" -Wl,-rpath,"$qtlib" -L"$ffl" -l:libQt6Quick.so.6 -l:libQt6Qml.so.6 \
        -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -lavformat -lavcodec -lavutil -lswscale -ldl -pthread \
        -o "$target/$model-model"
    "$target/$model-model"
done
