#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Run after cloud-build.sh. Both tests intentionally use the same offline Bridge.
set -euo pipefail
cd "$(dirname "$0")/.."
ref="$(realpath "${1:?Pinned reference required}")"
qt="${QT_DEV:?Qt6 include parent}"; build="${CARGO_TARGET_DIR:?Build dir}"
qtl="${QT_EXTRA_LIB:?Qt6 supplemental runtime lib dir}"; ffl="${GLYPHFALL_FFMPEG_LIBDIR:?FFmpeg library dir}"
ffi="${GLYPHFALL_FFMPEG_INCLUDE:?FFmpeg SDK headers}"
json="${NLOHMANN_INCLUDE:?nlohmann parent dir}"
mod="$(realpath ..)"
# Caller may use pkg-config or supply ABI-equivalent SDK header directories.
read -r -a render <<< "${CPP_RENDER_CFLAGS:-}"
read -r -a oracle_libs <<< "${CPP_RENDER_LIBS:--lepoxy -lEGL -lGL -lfreetype -lpng16}"
flags=(-std=c++20 -O0 -g0 -fPIC -pthread -DQT_NO_DEBUG -I"$ref/include" -I"$ref/gui" -I"$qt" -I"$json"
       -I"$ffi" -include "$mod/media-native/tests/swscale7_compat.hpp" "${render[@]}")
for q in Core Gui Qml Quick QuickControls2 Concurrent; do flags+=(-I"$qt/Qt$q"); done
original=() pids=()
for path in gui/Preview.cpp gui/Controller.cpp src/scene.cpp visual/atlas.cpp render/renderer.cpp motion/motion.cpp platform/egl.cpp; do
    out="$build/oracle-${path##*/}.o"
    c++ "${flags[@]}" -c "$ref/$path" -o "$out" &
    pids+=("$!"); original+=("$out")
    if (("${#pids[@]}"==3)); then for pid in "${pids[@]}"; do wait "$pid"; done; pids=(); fi
done
for pid in "${pids[@]}"; do wait "$pid"; done
common=()
for name in OfflineBridge Library FolderState media resources timeline options smoke moc_Preview moc_Controller moc_Library; do
    common+=("$build/$name.o")
done
c++ "${common[@]}" "${original[@]}" -L"$qtl" -Wl,-rpath,"$qtl" -L"$ffl" \
    -l:libQt6QuickControls2.so.6 -l:libQt6Quick.so.6 -l:libQt6Qml.so.6 -l:libQt6Gui.so.6 -l:libQt6Core.so.6 \
    -lavformat -lavcodec -lavutil -lswscale "${oracle_libs[@]}" -ldl -pthread -o "$build/picker-cpp-smoke"
