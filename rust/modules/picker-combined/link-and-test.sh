#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
ref="$(realpath "${1:?pinned original checkout}")"
preview="$(realpath "${2:?picker-preview target}")"
bridge="$(realpath "${3:?native picker-bridge target, without mock}")"
library="$(realpath "${4:?library-model target}")"
thumbnail="$(realpath "${5:?thumbnail-decode target, with Rust Library object}")"
out="$(realpath -m "${6:?scratch output folder}")"
folder_src="$(cd "$(dirname "$0")/../folder-state" && pwd)"
qtl="${QT_EXTRA_LIB:?Qt 6 library directory}"
ffl="${GLYPHFALL_FFMPEG_LIBDIR:?FFmpeg SDK library directory}"
mkdir -p "$out"
test "$(git -C "$ref" rev-parse HEAD)" = 0f116dcf5f874911bbeea8f7b94891472deda453
git -C "$ref" diff --quiet HEAD -- gui shaders fonts
"$folder_src/qt/build-and-test.sh" "$ref" "$out/folder-restore"
common=("$thumbnail/LibraryThumbnailRust.o" "$out/folder-restore/FolderStateRust.o")
# The migrated Library must not call the pinned C++ Decoder.
if nm -C -u "${common[0]}" | grep -F "gf::Decoder::" >/dev/null; then
    echo "Unexpected C++ thumbnail decoder dependency" >&2
    exit 1
fi
for name in PreviewRust media resources timeline options moc_Preview moc_Controller moc_Library; do
    common+=("$preview/$name.o")
done
rustlibs=("$preview/release/libglyphfall_picker_preview.a" "$library/release/libglyphfall_library_model.a" "$thumbnail/release/libglyphfall_thumbnail_decode.a"
          "$out/folder-restore/release/libglyphfall_folder_state.a")
native=("$bridge/controller-native.o" "$bridge/bridge-native.o")
system=(-L"$qtl" -Wl,-rpath,"$qtl" -L"$ffl" -l:libQt6QuickControls2.so.6 -l:libQt6Quick.so.6 -l:libQt6Qml.so.6
        -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -lavformat -lavcodec -lavutil -lswscale
        -l:libGL.so.1 -l:libEGL.so.1 -l:libfreetype.so.6 -ldl -pthread)
c++ "${common[@]}" "${native[@]}" "$preview/main.o" "$preview/ui_resource.o" "${rustlibs[@]}" \
    "$bridge/release/libglyphfall_picker_bridge.a" "${system[@]}" -o "$out/picker-native-all"
nm -g --defined-only "$out/picker-native-all" >"$out/native-abi.txt"
for symbol in gf_folder_restore_can_start gf_folder_restore_choose gf_library_scan gf_library_next gf_library_crop gf_thumbnail_decode gf_thumbnail_release gf_preview_run gf_picker_settings_request gf_picker_wire_start; do
    grep -E " T $symbol$" "$out/native-abi.txt"
done
if grep -q 'gf_picker_wire_start_mock' "$out/native-abi.txt"; then
    echo 'Unexpected mock feature in native link' >&2
    exit 1
fi
echo "PASS: combined native picker linked; not executed."
# Only the smoke with the original deliberately offline Bridge is run.
c++ "${common[@]}" "$preview/controller-rust.o" "$preview/OfflineBridge.o" "$preview/smoke.o" \
    "${rustlibs[@]}" "${system[@]}" -o "$out/picker-offline-smoke"
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
export XDG_CONFIG_HOME="$scratch/config" XDG_STATE_HOME="$scratch/state" XDG_CACHE_HOME="$scratch/cache"
export GLYPHFALL_ROOT="$ref"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QUICK_CONTROLS_STYLE=Basic LIBGL_ALWAYS_SOFTWARE=1
"$out/picker-offline-smoke" "$preview/ui.rcc" "$ref/examples/media/landscape.png" "$ref/examples/media/motion.mp4" "$out/combined-still.png"
"$preview/picker-cpp-smoke" "$preview/ui.rcc" "$ref/examples/media/landscape.png" "$ref/examples/media/motion.mp4" "$out/original-still.png"
python3 - "$out" <<'PY'
import hashlib,sys
from pathlib import Path
from PIL import Image
out=Path(sys.argv[1])
a=Image.open(out/"combined-still.png").convert("RGBA")
b=Image.open(out/"original-still.png").convert("RGBA")
assert a.size==b.size and a.tobytes()==b.tobytes()
assert not a.getcolors(maxcolors=1)
print(f"PASS: combined picker equals the freshly rerun C++ preview on {a.width*a.height:,} raw RGBA pixels; digest {hashlib.sha256(a.tobytes()).hexdigest()}")
PY
