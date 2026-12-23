#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/.."
reference="$(realpath "${1:?Pass the pinned C++ checkout}")"
json_include="$(realpath "${2:?Pass the directory containing nlohmann/json.hpp}")"
test "$(git -C "$reference" rev-parse HEAD)" = 0f116dcf5f874911bbeea8f7b94891472deda453
git -C "$reference" diff --quiet HEAD -- control/policy.cpp include/glyphfall
mkdir -p target/reference-oracle
for source in tests/policy.cpp "$PWD/tests/oracle.cpp"; do
    name="$(basename "$source" .cpp)"
    [[ "$source" = /* ]] || source="$reference/$source"
    "${CXX:-c++}" -std=c++20 -O2 -I"$reference/include" -I"$json_include" \
        "$source" "$reference/control/policy.cpp" -o "target/reference-oracle/$name"
done
target/reference-oracle/policy
CARGO_TARGET_DIR="$PWD/target" "${CARGO:-cargo}" build --locked
python3 tests/parity.py target/reference-oracle/oracle target/debug/glyphfall-policy-recovery
