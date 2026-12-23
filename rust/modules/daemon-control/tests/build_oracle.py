#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
from pathlib import Path
import os, subprocess, sys
base=Path(__file__).resolve().parent.parent
os.chdir(base)
src=Path(sys.argv[1]).resolve()
headers=Path(sys.argv[2]).resolve()
assert subprocess.check_output(["git","-C",src,"rev-parse","HEAD"],text=True).strip()=="0f116dcf5f874911bbeea8f7b94891472deda453"
subprocess.run(["git","-C",src,"diff","--quiet","HEAD","--","src/daemon.cpp","control/options.cpp","include/glyphfall"],check=True)
content=(src/"src/daemon.cpp").read_text()
dest=base/"target"/"daemon-oracle"
dest.mkdir(parents=True,exist_ok=True)
status=content.index("    Json status() {")
(dest/"status.inc").write_text(content[status:content.index("    static Json fileNames",status)])
daemon=content.index("int daemon(const Options& o")
start=content.index("    while (!quit)",daemon)
(dest/"loop.inc").write_text(content[start:content.index("    return 0;",start)])
start=content.index("    Settings defaults;",daemon)
(dest/"config.inc").write_text(content[start:content.index("    Socket socket;",start)])
subprocess.run(["c++","-std=c++20","-O0",f"-I{dest}",f"-I{src/'include'}",f"-I{headers}",
                "tests/oracle.cpp",src/"control/options.cpp","-o",dest/"oracle"],check=True)
