#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Generate a separate Library.cpp; optional library-model patch before this one."""
from hashlib import sha256
from pathlib import Path
import subprocess
import sys
original, output=map(Path,sys.argv[1:3])
if original.resolve()==output.resolve():
    sys.exit("Refusing to overwrite original Library.cpp")
data=original.read_bytes().replace(b'\r\n', b'\n')
if sha256(data).hexdigest()!="abeb47612bbe7eac66186e1e4939fd4dd5cfcb247f1e90a5db134ee224d861cd":
    sys.exit("Library.cpp does not match the pinned reference")
cpp=data.decode()
if len(sys.argv)==4:
    subprocess.run([sys.executable,sys.argv[3],original,output],check=True)
    cpp=output.read_text()
a=cpp.index("QImage makeThumbnail(QString path)")
b=cpp.index("\n} // namespace",a)
crop = "gf_library_rust::crop" if len(sys.argv)==4 else "gf_thumbnail_rust::cropNative"
cpp=cpp[:a]+f"""QImage makeThumbnail(QString path) {{
    return gf_thumbnail_rust::makeThumbnail(path, {crop});
}}
"""+cpp[b:]
cpp=cpp.replace("#include <glyphfall/media.hpp>",'#include <glyphfall/core.hpp>\n#include "ThumbnailRust.hpp"',1)
output.write_text(cpp, encoding='utf-8')
