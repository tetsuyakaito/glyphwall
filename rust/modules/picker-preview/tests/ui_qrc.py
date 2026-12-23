#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
from pathlib import Path
from subprocess import check_output
from xml.etree.ElementTree import Element, SubElement, ElementTree
import sys

repo, dest = map(Path,sys.argv[1:])
pin="0f116dcf5f874911bbeea8f7b94891472deda453"
assert check_output(["git","-C",repo,"rev-parse","HEAD"],text=True).strip() == pin
assert not check_output(["git","-C",repo,"diff","--name-only",pin,"--","gui"],text=True)
xml=Element("RCC")
root=SubElement(xml,"qresource",prefix="/")
gui=repo/"gui"
for p in sorted(list(gui.glob("*.qml"))+list((gui/"icons").glob("*.svg"))):
    SubElement(root,"file",alias=p.relative_to(gui).as_posix()).text=str(p.resolve())
ElementTree(xml).write(dest,encoding="utf-8")
