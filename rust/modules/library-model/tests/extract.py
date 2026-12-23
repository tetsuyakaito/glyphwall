#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import hashlib
from pathlib import Path
import re, subprocess, sys
repo, out = map(Path,sys.argv[1:])
assert subprocess.check_output(["git","-C",repo,"rev-parse","HEAD"],text=True).strip()=="0f116dcf5f874911bbeea8f7b94891472deda453"
content=(repo/"gui/Library.cpp").read_bytes()
assert hashlib.sha256(content).hexdigest()=="abeb47612bbe7eac66186e1e4939fd4dd5cfcb247f1e90a5db134ee224d861cd"
s=content.decode()
chunk=s[s.index("struct Scan"):s.index("QImage makeThumbnail")]
crop=re.search(r'        const double w = ([^;]+);\n        const double h = ([^;]+);',s).groups()
crop=tuple(c.replace("frame->w","width").replace("frame->h","height").replace("frame->sar","sar") for c in crop)
v=re.search(r'p->first = (.*?);\n    p->last = (.*?);',s).groups()
out.write_text(chunk+f'''
QRectF baselineCrop(int width,int height,double sar) {{
    const double w = {crop[0]}, h = {crop[1]};
    return QRectF((width-w)/2, (height-h)/2, w, h);
}}
std::pair<int,int> baselineViewport(int first,int last,int count) {{
    const int pfirst={v[0].replace("rowCount()","count")};
    return {{pfirst,{v[1].replace("p->first","pfirst")}}};
}}
''')
