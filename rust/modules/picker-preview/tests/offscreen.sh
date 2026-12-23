#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
ref="$(realpath "${1:?Pinned original checkout required}")"
build="${CARGO_TARGET_DIR:?Built target directory required}"
temp="$(mktemp -d)"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QUICK_CONTROLS_STYLE=Basic LIBGL_ALWAYS_SOFTWARE=1
export GLYPHFALL_ROOT="$ref"
export XDG_CONFIG_HOME="$temp/config" XDG_STATE_HOME="$temp/state" XDG_CACHE_HOME="$temp/cache"
"$build/picker-smoke" "$build/ui.rcc" "$ref/examples/media/landscape.png" "$ref/examples/media/motion.mp4" "$build/rust-picker.png"
if [[ -x "$build/picker-cpp-smoke" ]]; then
    "$build/picker-cpp-smoke" "$build/ui.rcc" "$ref/examples/media/landscape.png" "$ref/examples/media/motion.mp4" "$build/cpp-picker.png"
    python3 - "$build" <<'PY'
from pathlib import Path
from PIL import Image
import hashlib,sys
root=Path(sys.argv[1])
a=Image.open(root/"rust-picker.png").convert("RGBA")
b=Image.open(root/"cpp-picker.png").convert("RGBA")
assert a.size==b.size
assert a.tobytes()==b.tobytes()
assert len(a.getcolors(maxcolors=1) or []) != 1
print(f"PASS: exact Qt preview capture, {a.width*a.height} RGBA pixels, SHA256 {hashlib.sha256(a.tobytes()).hexdigest()}")
PY
fi
