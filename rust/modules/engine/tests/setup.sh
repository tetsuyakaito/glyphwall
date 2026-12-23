#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/fixture/dir
printf 'fixture a\n' > target/fixture/a.png
printf 'fixture b\n' > target/fixture/魚.mp4
if ! test -e target/fixture/alias.png; then
  ln -s a.png target/fixture/alias.png
fi
mkdir -p target/fixture/folder target/fixture/one target/fixture/empty
for file in "a.png" "b.JPG" "c.webm" "d.mp4" "飴.jpeg"; do
    printf '%s\n' "$file" > "target/fixture/folder/$file"
done
printf 'not media\n' > target/fixture/folder/ignored.txt
printf 'single\n' > target/fixture/one/only.png
printf '%s' '{"directory":' > target/fixture/restore_missing_selected.json
python3 - <<'PY'
from pathlib import Path
import json
root=(Path.cwd()/"target/fixture")
folder=root/"folder"
for label,value in [
    ("restore_missing_selected",{"directory":str(folder)}),
    ("restore_wrong_selected",{"directory":str(folder),"selected":False}),
    ("restore_absent_item",{"directory":str(folder),"selected":str(folder/"gone.png")}),
    ("restore_bad_folder",{"directory":str(root/"gone"),"selected":str(root/"gone"/"x.png")}),
]:
    (root/f"{label}.json").write_text(json.dumps(value),encoding="utf-8")
PY

# An existing valid file plus supported-media symlink loop must fail the
# folder selection transaction, not replace the current playlist.
mkdir -p target/fixture/metadata-loop
printf 'fixture\n' > target/fixture/metadata-loop/valid.png
ln -sf loop.jpg target/fixture/metadata-loop/loop.jpg
