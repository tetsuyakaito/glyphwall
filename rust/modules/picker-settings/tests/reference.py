#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Extract complete original pure/Qt-level methods, checking pinned source."""
from hashlib import sha256
from pathlib import Path
from subprocess import check_output
import sys

repo, out = map(Path, sys.argv[1:])
assert check_output(["git", "-C", str(repo), "rev-parse", "HEAD"], text=True).strip() == "0f116dcf5f874911bbeea8f7b94891472deda453"
p = repo / "gui/Controller.cpp"
data = p.read_bytes()
assert sha256(data).hexdigest() == "5aadc4c5b8b5594099937351c49abfab7d58dd3359db1e116d23efa155e128d0"
source = data.decode()
fields = "QVariantMap fields" + source.split("QVariantMap fields", 1)[1].split("\nstruct Revision", 1)[0]
args = "static Args withSettings" + source.split("static Args withSettings",1)[1].split("\n};",1)[0]
edit = "void Controller::edit" + source.split("void Controller::edit", 1)[1].split("\nvoid Controller::setTarget", 1)[0]
out.write_text(
    "namespace oracle {\nusing namespace gf;\n" + fields +
    "\nstruct Selection {\n" + args + "\n};\n" + edit + "\n}\n"
)
