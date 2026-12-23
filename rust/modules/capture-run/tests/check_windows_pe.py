#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Validate a linked x64 Windows capture executable without executing it."""
import argparse
import json
import re
import subprocess
from hashlib import sha256
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("executable", type=Path)
parser.add_argument("--objdump", default="x86_64-w64-mingw32-objdump")
parser.add_argument("--out", type=Path)
a = parser.parse_args()

exe = a.executable.resolve()
header = subprocess.check_output([a.objdump, "-f", exe], text=True)
assert "file format pei-x86-64" in header, header
assert "HAS_RELOC, EXEC_P" in header, header
out = subprocess.check_output([a.objdump, "-p", exe], text=True)
dlls = sorted(re.findall(r"\bDLL Name:\s*(\S+)", out), key=str.lower)
imports = {name.lower() for name in dlls}
for pattern in [
    r"opengl32\.dll", r"gdi32\.dll", r"user32\.dll",
    r".*freetype.*\.dll", r".*png16.*\.dll",
    r".*avcodec-\d+\.dll", r".*avformat-\d+\.dll", r".*avutil-\d+\.dll", r".*swscale-\d+\.dll",
]:
    assert any(re.fullmatch(pattern, name) for name in imports), (pattern, dlls)
assert not any("egl" in name for name in imports), dlls
required = ["wglGetProcAddress", "wglMakeCurrent", "png_image_write_to_memory", "png_image_free", "GetProcessMemoryInfo", "_wopen"]
for symbol in required:
    assert re.search(r"\b"+re.escape(symbol)+r"\b", out), symbol
blob = exe.read_bytes()
assert b"WGL" in blob
assert b"auto|windows" in blob
assert b"surfaceless EGL" not in blob
receipt = {
    "executable": exe.name, "format": "PE32+ Windows x64",
    "size_bytes": len(blob), "sha256": sha256(blob).hexdigest(),
    "direct_dll_imports": dlls, "required_symbols": required,
    "scope": "Linked and inspected in Linux. No Windows execution, dependency resolution, graphics rendering, or installer test.",
}
text = json.dumps(receipt, indent=2) + "\n"
print(text, end="")
if a.out:
    a.out.write_text(text)
