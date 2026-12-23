#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Local build/link only; does not run the picker, open a socket, or start daemon.
set -euo pipefail
cd "$(dirname "$0")/.."
ref="$(realpath "${1:?Pinned original checkout required}")"
preview="$(realpath "${2:?Existing picker-preview build output required}")"
target="${CARGO_TARGET_DIR:?Bridge target dir required}"
qt="${QT_DEV:?Qt6 headers parent required}"
qtl="${QT_EXTRA_LIB:?Qt runtime libraries required}"
nlo="${NLOHMANN_INCLUDE:?nlohmann header parent required}"
ffl="${GLYPHFALL_FFMPEG_LIBDIR:?FFmpeg SDK library path required}"
pickqt="${PICKER_SETTINGS_QT_INCLUDE:-../picker-settings/qt}"
# This build excludes cfg(feature="mock") and the GF_PICKER_TEST_MOCK Qt adapter.
cargo build --locked --offline --release
flags=(-std=c++20 -O0 -g0 -fPIC -pthread -DQT_NO_DEBUG -Iqt -I"$pickqt" -I"$ref/gui" -I"$ref/include" -I"$nlo"
       -I"$qt" -I"$qt/QtCore" -I"$qt/QtGui" -I"$qt/QtQml" -I"$qt/QtQuick")
c++ "${flags[@]}" -c "$preview/controller-rust.cpp" -o "$target/controller-native.o"
c++ "${flags[@]}" -c qt/BridgeRust.cpp -o "$target/bridge-native.o"
objs=("$target/controller-native.o" "$target/bridge-native.o")
for n in PreviewRust Library FolderState media resources timeline options moc_Preview moc_Controller moc_Library main ui_resource; do
    objs+=("$preview/$n.o")
done
c++ "${objs[@]}" "$preview/release/libglyphfall_picker_preview.a" "$target/release/libglyphfall_picker_bridge.a" \
    -L"$qtl" -Wl,-rpath,"$qtl" -L"$ffl" -l:libQt6QuickControls2.so.6 -l:libQt6Quick.so.6 -l:libQt6Qml.so.6 \
    -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -lavformat -lavcodec -lavutil -lswscale \
    -l:libGL.so.1 -l:libEGL.so.1 -l:libfreetype.so.6 -ldl -pthread -o "$target/picker-native-bridge"
echo "PASS: linked the native Qt picker/preview/control bridge; not executed."
