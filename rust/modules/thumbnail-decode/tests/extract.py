#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
from hashlib import sha256
from pathlib import Path
import subprocess
import sys
ref,output=map(Path,sys.argv[1:])
assert subprocess.check_output(["git","-C",ref,"rev-parse","HEAD"],text=True).strip()=="0f116dcf5f874911bbeea8f7b94891472deda453"
data=(ref/"gui/Library.cpp").read_bytes()
assert sha256(data).hexdigest()=="abeb47612bbe7eac66186e1e4939fd4dd5cfcb247f1e90a5db134ee224d861cd"
cpp=data.decode()
output.write_text(cpp[cpp.index("QImage makeThumbnail(QString path)"):cpp.index("\n} // namespace")])
