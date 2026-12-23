#!/usr/bin/env python3
"""Extract unchanged Win32 transfer() and compare output plus API order."""
import hashlib
import itertools
import json
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
REF = pathlib.Path(sys.argv[1]).resolve()
NLOH = pathlib.Path(sys.argv[2]).resolve()
PIN = "0f116dcf5f874911bbeea8f7b94891472deda453"
sha = subprocess.check_output(["git","-C",REF,"rev-parse","HEAD"],text=True).strip()
assert sha == PIN, sha
win = (REF / "control/windows.cpp").read_bytes()
assert win == subprocess.check_output(["git","-C",REF,"show",f"{PIN}:control/windows.cpp"])
with tempfile.TemporaryDirectory(prefix="glyphfall-win-io-oracle-") as temp:
    b = pathlib.Path(temp)
    (b/"transfer.inc").write_bytes(win[win.index(b"DWORD transfer("):win.index(b"\nJson receive(")])
    exe = b/"oracle"
    subprocess.run(["c++","-std=c++20","-I"+str(NLOH),"-I"+str(b),str(ROOT/"tests/win_transfer_oracle.cpp"),"-o",str(exe)],check=True)
    subprocess.run(["cargo","build","--offline","--locked","--bin","win_transfer_probe"],cwd=ROOT,check=True)
    vectors = []
    for size in [1, 21, 65536]:
        states = [(True,n) for n in sorted({0,size//2,size})]+[(False,e) for e in [5,109,234,995,996,997]]
        for write, wait, begin, complete in itertools.product([False,True],[False,True],states,states):
            vectors.append(dict(len=size, write=write, wait=wait, begin=begin, complete=complete))
    inp = "".join(json.dumps(v,sort_keys=True)+"\n" for v in vectors)
    def run(program):
        out = subprocess.run([str(program)],input=inp,text=True,check=True,capture_output=True).stdout
        return [json.loads(line) for line in out.splitlines()]
    old, new = run(exe), run(ROOT/"target/debug/win_transfer_probe")
    assert len(old)==len(new)==len(vectors)
    mismatch = [(v,a,b) for v,a,b in zip(vectors,old,new) if a!=b]
    print(f"Source pin: {PIN}")
    print(f"Fixture SHA-256: {hashlib.sha256(inp.encode()).hexdigest()}")
    print(f"Matched exact action/code/byte-count and mocked Win32 operation ordering: {len(new)-len(mismatch)}/{len(new)}")
    for m in mismatch[:10]: print(m)
    sys.exit(bool(mismatch))
