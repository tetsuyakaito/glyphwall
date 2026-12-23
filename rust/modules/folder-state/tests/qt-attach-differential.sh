#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
ref="$(realpath "${1:?pinned original checkout}")"
out="$(realpath "${2:?output from qt/build-and-test.sh}")"
cd "$(dirname "$0")/.."
test "$(git -C "$ref" rev-parse HEAD)" = 0f116dcf5f874911bbeea8f7b94891472deda453
git -C "$ref" diff --quiet HEAD -- gui/FolderState.cpp gui/FolderState.hpp
cxx="${CXX:-c++}"
moc="${QT_MOC:-$(pkg-config --variable=libexecdir Qt6Core)/moc}"
if [[ -n "${QT_DEV:-}" ]]; then
    qtc=(-I"$QT_DEV" -I"$QT_DEV/QtCore")
    qtl=("${QT_EXTRA_LIB:?Qt 6 library directory}/libQt6Core.so.6" -Wl,-rpath,"$QT_EXTRA_LIB")
else
    read -r -a qtc <<<"$(pkg-config --cflags Qt6Core)"
    read -r -a qtl <<<"$(pkg-config --libs Qt6Core)"
fi
scratch="$(mktemp -d "$out/qt-attach.XXXXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT
"$moc" tests/qt-attach.cpp -o "$scratch/qt-attach.moc"
for version in original rust; do
    if [[ "$version" == original ]]; then
        impl="$ref/gui/FolderState.cpp"
        rustlib=()
    else
        impl="$out/FolderStateRust.cpp"
        rustlib=("$out/release/libglyphfall_folder_state.a")
    fi
    sed '/^#include "Library.hpp"$/d; /^#include "Controller.hpp"$/d; /^#include <glyphfall\/control.hpp>$/d' \
        "$impl" > "$scratch/implementation.inc"
    "$cxx" -std=c++20 -fPIC -I"$scratch" -I"$ref/gui" -Iqt "${qtc[@]}" tests/qt-attach.cpp \
        "${rustlib[@]}" "${qtl[@]}" -ldl -pthread -o "$scratch/test"
    printf '%s: ' "$version"
    "$scratch/test"
done
