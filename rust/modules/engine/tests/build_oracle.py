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
c=(src/"src/daemon.cpp").read_text()
dest=base/"target"/"engine-oracle"
dest.mkdir(parents=True,exist_ok=True)
def orig(start,end):
    i=c.index(start);return c[i:c.index(end,i)]
(dest/"persist.inc").write_text(orig("void writeState(", "struct Playback"))
(dest/"playlist.inc").write_text(orig("struct Playlist {", "struct Request {").replace(
    "static std::mt19937 rng(std::random_device{}());","auto& rng=test_rng;"))
timer=orig("        try {\n            if (!pending && !paused && playlist.minutes", "#ifdef _WIN32\n        if (manageResources()")
timeout=orig("        int delay = pending ?", "        auto stamp = now();\n        for (auto& o : outputs)")
rotation=orig('                int minutes = integer(o.get("interval-minutes")', '            } else if (o.command == "adjust")')
(dest/"engine.inc").write_text(
    orig("    void armRotation()", "    Json status()") +
    orig("    void savePlaylist(", "\n  public:\n    Engine(") +
    "\n    void rotation_cmd(const Options& o){\n" + rotation + "\n}\n" +
    "    int tick_rotation(){\n" + timer + timeout + "\nreturn delay;\n}\n"
)
subprocess.run(["c++","-std=c++20","-O0",f"-I{dest}",f"-I{src/'include'}",f"-I{headers}",
                "tests/oracle.cpp",src/"control/options.cpp","-o",dest/"oracle"],check=True)
