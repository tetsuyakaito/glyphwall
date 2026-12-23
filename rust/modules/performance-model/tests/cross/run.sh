#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Verifies a private x64 DLL / model link; never launches the PE or a desktop.
set -euo pipefail
base="$(cd "$(dirname "$0")" && pwd)"
ref="$(realpath "${1:?clean pinned original}")"
qt="$(realpath "${2:?Qt UCRT64 SDK prefix with pinned nlohmann headers}")"
moc="$(realpath "${3:?matching native host moc}")"
tool="$(realpath "${4:?x86_64 Windows GNU CMake toolchain}")"
dll="$(realpath "${5:?glyphfall_performance_model.dll}")"
implib="$(realpath "${6:?libglyphfall_performance_model.dll.a}")"
out="$(realpath -m "${7:?fresh output dir}")"
cm="${CMAKE:-cmake}"; nm="${NM:-x86_64-w64-mingw32-nm}"; dump="${OBJDUMP:-x86_64-w64-mingw32-objdump}"
test ! -e "$out";mkdir -p "$out"
test -z "$(git -C "$ref" status --porcelain --untracked-files=all)"
opts=(-DREF="$ref" -DQT_PREFIX="$qt" -DQT_MOC="$moc" -DCMAKE_TOOLCHAIN_FILE="$tool" -DCMAKE_EXPORT_COMPILE_COMMANDS=ON -DCMAKE_BUILD_TYPE=Release)
for variant in cpp rust; do
  args=("${opts[@]}")
  if [[ "$variant" == rust ]];then args+=(-DGLYPHFALL_RUST_PERFORMANCE_MODEL=ON -DGLYPHFALL_PERFORMANCE_DLL="$dll" -DGLYPHFALL_PERFORMANCE_IMPLIB="$implib");fi
  "$cm" -S "$base" -B "$out/$variant" "${args[@]}"
  "$cm" --build "$out/$variant" --parallel 2
  "$dump" -p "$out/$variant/model_link.exe" >"$out/$variant-imports.txt"
done
python3 - "$out" "$ref" <<'PY'
from pathlib import Path
import json,sys
out,ref=map(Path,sys.argv[1:])
for tag,model in [('cpp',ref/'gui/PerformanceModel.cpp'),('rust',out/'rust/performance-model-rust/PerformanceModel.cpp')]:
    entries=json.loads((out/tag/'compile_commands.json').read_text())
    assert [Path(e['file']).resolve() for e in entries if Path(e['file']).name=='PerformanceModel.cpp']==[model.resolve()]
    deps=(out/(tag+'-imports.txt')).read_text().lower()
    assert 'pei-x86-64' in deps and 'dll name: qt6core.dll' in deps
    assert ('dll name: glyphfall_performance_model.dll' in deps)==(tag=='rust')
    if tag=='rust':
        assert all(s in deps for s in ['gf_performance_resolve_v1','gf_performance_release_v1'])
PY
obj="$(find "$out/rust" -name 'PerformanceModel.cpp.obj' -print -quit)"
"$nm" -uC "$obj" >"$out/adapter-undefined.txt"
for abi in gf_performance_resolve_v1 gf_performance_release_v1;do
  grep -E " U (__imp_)?${abi}$" "$out/adapter-undefined.txt"
done
if grep -Eq 'gf::(policyDefaults|parsePolicy)' "$out/adapter-undefined.txt";then exit 1;fi
if "$cm" -S "$base" -B "$out/missing" "${opts[@]}" -DGLYPHFALL_RUST_PERFORMANCE_MODEL=ON >"$out/refused.log" 2>&1;then exit 1;fi
grep -F 'Provide the private matching Rust performance library' "$out/refused.log"
echo 'PASS: exact Qt PerformanceModel and moc linked to x64 Windows probes with default C++ and opt-in Rust; PE files NOT executed.'
