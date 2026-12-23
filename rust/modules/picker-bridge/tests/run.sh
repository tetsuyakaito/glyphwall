#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/.."
ref="$(realpath "${1:?Pinned original required}")"
json="$(realpath "${2:?nlohmann include parent required}")"
qinc="$(realpath "${3:?Qt include parent required}")"
qtlib="$(realpath "${4:?Qt library dir required}")"
target="${CARGO_TARGET_DIR:-$PWD/target}"
CARGO_TARGET_DIR="$target" cargo test --offline --locked --features mock
CARGO_TARGET_DIR="$target" cargo build --offline --locked --release --features mock
c++ -std=c++20 -O0 -g0 -fPIC -DGF_PICKER_TEST_MOCK -Iqt -I"$ref/include" -I"$json" -I"$qinc" -I"$qinc/QtCore" \
    tests/qt_bridge.cpp qt/BridgeRust.cpp "$target/release/libglyphfall_picker_bridge.a" \
    -L"$qtlib" -Wl,-rpath,"$qtlib" -l:libQt6Core.so.6 -ldl -pthread -o "$target/qt_mock_bridge"
"$target/qt_mock_bridge"
CARGO_TARGET_DIR="$target" cargo build --offline --locked --release --example packet_probe
python3 tests/packet_oracle.py "$ref" "$json" "$target/release/examples/packet_probe"
