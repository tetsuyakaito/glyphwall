#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
from pathlib import Path
import os, subprocess, sys, shlex
base=Path(__file__).resolve().parent.parent
os.chdir(base)
src=Path(sys.argv[1]).resolve()
headers=Path(sys.argv[2]).resolve()
assert subprocess.check_output(["git","-C",src,"rev-parse","HEAD"],text=True).strip()=="0f116dcf5f874911bbeea8f7b94891472deda453"
subprocess.run(["git","-C",src,"diff","--quiet","HEAD","--","src/daemon.cpp","control/options.cpp","include/glyphfall"],check=True)
c=(src/"src/daemon.cpp").read_text()
dest=base/"target"/"engine-oracle"
dest.mkdir(parents=True,exist_ok=True)
def orig(start,end):
    i=c.index(start);return c[i:c.index(end,i)]
(dest/"engine.inc").write_text(
    orig("    void armRotation()", "    void skipBroken()") +
    orig("    Time now() const", "    Json status()") +
    orig("    void savePlaylist(", "\n  public:\n    Engine(")
)
sources=["control/options.cpp","media/media.cpp","src/scene.cpp","render/renderer.cpp",
         "motion/motion.cpp","motion/timeline.cpp","visual/atlas.cpp","platform/egl.cpp"]
flags=shlex.split(os.environ.get("CPP_ENGINE_CFLAGS",""))
libs=shlex.split(os.environ.get("CPP_ENGINE_LIBS","-lEGL -lGL -lfreetype -lpng16 -lavformat -lavcodec -lavutil -lswscale"))
subprocess.run(["c++","-std=c++20","-O1",f"-I{dest}",f"-I{src/'include'}",f"-I{headers}",*flags,
                "tests/oracle.cpp",*[src/p for p in sources],*libs,"-pthread","-o",dest/"oracle"],check=True)
