#!/usr/bin/env python3
"""Compare the original and replacement Qt worker bodies without loading Qt."""
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
REF = pathlib.Path(sys.argv[1]).resolve()
JSON_INC = pathlib.Path(sys.argv[2]).resolve()
PIN="0f116dcf5f874911bbeea8f7b94891472deda453"
assert subprocess.check_output(["git","-C",REF,"rev-parse","HEAD"],text=True).strip()==PIN
name = "gui/BridgeWindows.cpp"
cpp = (REF/name).read_bytes()
assert cpp == subprocess.check_output(["git","-C",REF,"show",f"{PIN}:{name}"])
rust = (ROOT/"cpp"/"BridgeWindows.cpp").read_bytes()
needle = b"QtConcurrent::run("
def func(name, data):
    before, body = data.split(needle)
    body, after = body.rsplit(b"));", maxsplit=1)
    return f"Reply {name}(gf::Args args) {{ return ".encode() + body + b"(); }\n", before, after
orig,before,after = func("original",cpp)
replacement,before_new,after_new = func("rust_bridge",rust)
assert after==after_new
# The original QObject watcher, ownership, finish callback and dispatch wiring
# must remain verbatim; one transport include is the only setup change.
assert before_new.replace(b'#include "PickerPipeRust.hpp"\n',b'')==before
with tempfile.TemporaryDirectory(prefix="glyphfall-picker-worker-") as d:
    d=pathlib.Path(d)
    (d/"workers.inc").write_bytes(orig + replacement)
    exe=d/"oracle"
    subprocess.run(["c++","-std=c++20",f"-I{ROOT/'cpp'}",f"-I{REF/'include'}",
                    f"-I{JSON_INC}",f"-I{d}",str(ROOT/"tests/picker_worker_oracle.cpp"),"-o",exe],check=True)
    print(f"C++ baseline: {PIN}",flush=True)
    subprocess.run([exe],check=True)
