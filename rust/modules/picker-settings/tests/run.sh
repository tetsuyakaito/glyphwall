#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -eu
cd "$(dirname "$0")/.."
ref="$(realpath "${1:?Pinned original checkout required}")"
json="$(realpath "${2:?nlohmann include parent required}")"
inc="$(realpath "${3:?Qt include parent required}")"
moc="$(realpath "${4:?Qt 6 moc required}")"
qtlib="$(realpath "${5:?Qt runtime library directory required}")"
target="${CARGO_TARGET_DIR:-$PWD/target}"
mkdir -p "$target"
python3 tests/reference.py "$ref" "$target/reference.inc"
"$moc" tests/picker.cpp -o "$target/picker.moc"
CARGO_TARGET_DIR="$target" cargo build --locked --offline --release
"${CXX:-c++}" -std=c++20 -O0 -g0 -fPIC -DQT_NO_DEBUG -Iqt -I"$target" -I"$ref/include" -I"$json" \
    -I"$inc" -I"$inc/QtCore" -I"$inc/QtGui" -I"$inc/QtQml" -I"$inc/QtQuick" \
    tests/picker.cpp "$ref/control/options.cpp" "$target/release/libglyphfall_picker_settings.a" \
    -L"$qtlib" -Wl,-rpath,"$qtlib" -l:libQt6Quick.so.6 -l:libQt6Qml.so.6 \
    -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -lpthread -ldl -o "$target/picker"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QUICK_CONTROLS_STYLE=Basic QT_SCALE_FACTOR=1.25
python3 tests/differential.py "$target/picker"
"$target/picker" "$ref/gui/SettingsPanel.qml"
python3 qt/port_controller.py "$ref/gui/Controller.cpp" "$target/Controller-rust-slice.cpp"
"${CXX:-c++}" -std=c++20 -O0 -g0 -fPIC -DQT_NO_DEBUG -Iqt -I"$ref/gui" -I"$ref/include" -I"$json" \
    -I"$inc" -I"$inc/QtCore" -I"$inc/QtGui" -I"$inc/QtQml" -I"$inc/QtQuick" \
    -c "$target/Controller-rust-slice.cpp" -o "$target/Controller-rust-slice.o"
echo 'PASS: The generated Rust-backed copy of the entire pinned Qt Controller compiled.'
