#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
ref="$(realpath "${1:?clean pinned checkout}")"
adapter="$(cd "$(dirname "$0")/.." && pwd)"
source="$adapter/../control-wire/cpp/BridgeWindows.cpp"
cxx="${CXX:-c++}"
cmake="${CMAKE:-cmake}"
test "$(git -C "$ref" rev-parse HEAD)" = 0f116dcf5f874911bbeea8f7b94891472deda453
git -C "$ref" diff --quiet HEAD -- gui/Bridge.hpp include/glyphfall
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
"$cxx" -std=c++20 -fPIC -shared -pthread -I"$adapter/../control-wire/cpp" \
  "$adapter/tests/fixture/wire_mock.cpp" -o "$scratch/glyphfall_wire.dll"
touch "$scratch/libglyphfall_wire.dll.a" # Not used by Linux's linker; test input path only.
options=(-DADAPTER="$adapter" -DREFERENCE="$ref" -DREPLACEMENT="$source"
  -DQT_DEV="${QT_DEV:?Qt include parent}" -DNLOHMANN_INCLUDE="${NLOHMANN_INCLUDE:?nlohmann include parent}"
  -DQT_CORE="${QT_CORE:?Qt Core shared library}"
  -DQT_CONCURRENT="${QT_CONCURRENT:?Qt Concurrent shared library}"
  -DMOCK_WIRE_DLL="$scratch/glyphfall_wire.dll"
  -DMOCK_WIRE_IMPLIB="$scratch/libglyphfall_wire.dll.a")
"$cmake" -S "$adapter/tests/fixture" -B "$scratch/build" "${options[@]}"
"$cmake" --build "$scratch/build" --parallel 2
"$scratch/build/fixture"
expect_failure() {
  local name="$1" pattern="$2"; shift 2
  if "$cmake" "$@" >"$scratch/$name.log" 2>&1; then
    echo "Unexpected configuration success: $name" >&2; exit 1
  fi
  grep -F "$pattern" "$scratch/$name.log"
}
for count in 0 2; do
  expect_failure "source-$count" "Expected exactly one pinned BridgeWindows.cpp, found $count" \
    -S "$adapter/tests/fixture" -B "$scratch/count-$count" "${options[@]}" "-DSOURCE_COUNT=$count"
done
expect_failure missing-import "Missing absolute private bridge input" \
  -S "$adapter/tests/fixture" -B "$scratch/missing" "${options[@]}" \
  -DMOCK_WIRE_IMPLIB="$scratch/missing.dll.a"
expect_failure not-windows "requires a Windows 64-bit MinGW target" \
  -S "$adapter" -B "$scratch/windows-guard"
