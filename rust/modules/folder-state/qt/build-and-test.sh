#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
ref="$(realpath "${1:?pinned original checkout}")"
out="$(realpath -m "${2:?scratch output folder}")"
cd "$(dirname "$0")/.."
test "$(git -C "$ref" rev-parse HEAD)" = 0f116dcf5f874911bbeea8f7b94891472deda453
git -C "$ref" diff --quiet HEAD -- gui/FolderState.cpp gui/FolderState.hpp gui/Controller.hpp gui/Library.hpp
mkdir -p "$out"
rustc="${RUSTC:-rustc}"
cxx="${CXX:-c++}"
mkdir -p "$out/release"
"$rustc" --edition=2021 --test src/restore.rs -o "$out/folder-restore-rust-tests"
"$out/folder-restore-rust-tests"
"$rustc" --edition=2021 --crate-type=staticlib --crate-name glyphfall_folder_state -C opt-level=2 \
    src/restore.rs -o "$out/release/libglyphfall_folder_state.a"
python3 qt/port_folder.py "$ref/gui/FolderState.cpp" "$out/FolderStateRust.cpp"
sed -n '/^FolderState FolderState::load/,/^\/\/ Browser history/{ /^\/\/ Browser history/d; p; }' \
    "$ref/gui/FolderState.cpp" >"$out/original-history.inc"
if [[ -n "${QT_DEV:-}" ]]; then
    qtc=(-I"$QT_DEV" -I"$QT_DEV/QtCore" -I"$QT_DEV/QtGui" -I"$QT_DEV/QtQml" -I"$QT_DEV/QtQuick")
    qtl=("${QT_EXTRA_LIB:?Qt 6 library directory}/libQt6Core.so.6" -Wl,-rpath,"$QT_EXTRA_LIB")
else
    read -r -a qtc <<<"$(pkg-config --cflags Qt6Core)"
    read -r -a qtl <<<"$(pkg-config --libs Qt6Core)"
fi
flags=(-std=c++20 -fPIC -Iqt -I"$ref/gui" -I"$ref/include" -I"$out" "${qtc[@]}")
if [[ -n "${NLOHMANN_INCLUDE:-}" ]]; then
    flags+=(-I"$NLOHMANN_INCLUDE")
fi
"$cxx" "${flags[@]}" -c "$out/FolderStateRust.cpp" -o "$out/FolderStateRust.o"
"$cxx" "${flags[@]}" tests/qt-restore.cpp "$out/release/libglyphfall_folder_state.a" \
    "${qtl[@]}" -ldl -pthread -o "$out/folder-restore-qt-smoke"
"$out/folder-restore-qt-smoke"
