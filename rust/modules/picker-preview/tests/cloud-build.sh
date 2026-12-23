#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/.."
ref="$(realpath "${1:?pinned checkout required}")"
qt="${QT_DEV:?Qt6 include parent}/"
tools="${QT_TOOLS:?moc/rcc parent}"
build="${CARGO_TARGET_DIR:?test target directory}"
ffmpeg="${GLYPHFALL_FFMPEG_INCLUDE:?FFmpeg SDK include path}"
fflib="${GLYPHFALL_FFMPEG_LIBDIR:?FFmpeg SDK library path}"
json="${NLOHMANN_INCLUDE:?nlohmann single header parent}"
qtlink="${QT_EXTRA_LIB:?Qt6 complete runtime library path}"
mod="$(realpath ..)"
mkdir -p "$build"
cargo build --release --locked --offline
python3 "$mod/picker-settings/qt/port_controller.py" "$ref/gui/Controller.cpp" "$build/controller-rust.cpp"
python3 tests/ui_qrc.py "$ref" "$build/ui.qrc"
"$tools/rcc" --binary "$build/ui.qrc" -o "$build/ui.rcc"
"$tools/rcc" -name glyphfall_ui "$build/ui.qrc" -o "$build/ui_resource.cpp"
c++ -std=c++20 -O0 -g0 -fPIC -c "$build/ui_resource.cpp" -o "$build/ui_resource.o"
for h in Preview Controller Library; do "$tools/moc" "$ref/gui/$h.hpp" -o "$build/moc_$h.cpp"; done
flags=(-std=c++20 -O0 -g0 -fPIC -pthread -DQT_NO_DEBUG "-DGF_ROOT=\"$ref\""
       -I"$ref/include" -I"$ref/gui" -I"$qt" -I"$json" -I"$ffmpeg" -I"$mod/picker-settings/qt"
       -include "$mod/media-native/tests/swscale7_compat.hpp")
for q in Core Gui Qml Quick QuickControls2 Concurrent; do flags+=(-I"$qt/Qt$q"); done
entries=("controller-rust:$build/controller-rust.cpp" "PreviewRust:qt/PreviewRust.cpp" "OfflineBridge:qt/OfflineBridge.cpp"
         "Library:$ref/gui/Library.cpp" "FolderState:$ref/gui/FolderState.cpp" "media:$ref/media/media.cpp"
         "resources:$ref/src/resources.cpp" "timeline:$ref/motion/timeline.cpp" "options:$ref/control/options.cpp"
         "smoke:tests/smoke.cpp" "main:$ref/gui/main.cpp")
for h in Preview Controller Library; do entries+=("moc_$h:$build/moc_$h.cpp"); done
common=() pids=()
for entry in "${entries[@]}"; do
    tag="${entry%%:*}"; source="${entry#*:}"; out="$build/$tag.o";
    c++ "${flags[@]}" -c "$source" -o "$out" &
    pids+=("$!")
    if (("${#pids[@]}"==3)); then for pid in "${pids[@]}"; do wait "$pid"; done; pids=(); fi
    if [[ "$tag" != smoke && "$tag" != main ]]; then common+=("$out"); fi
done
for pid in "${pids[@]}"; do wait "$pid"; done
libs=(-L"$qtlink" -Wl,-rpath,"$qtlink" -L"$fflib" -l:libQt6QuickControls2.so.6 -l:libQt6Quick.so.6
      -l:libQt6Qml.so.6 -l:libQt6Gui.so.6 -l:libQt6Core.so.6
      -lavformat -lavcodec -lavutil -lswscale -l:libGL.so.1 -l:libEGL.so.1 -l:libfreetype.so.6 -ldl -pthread)
for main in smoke main; do
    extra=(); if [[ "$main" == main ]]; then extra+=("$build/ui_resource.o"); fi
    c++ "${common[@]}" "${extra[@]}" "$build/$main.o" "$build/release/libglyphfall_picker_preview.a" "${libs[@]}" -o "$build/picker-$main"
done
