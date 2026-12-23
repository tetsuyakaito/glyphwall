#!/usr/bin/env python3
"""Link the unmodified C++ connect() body with a Win32 call trace shim."""
import pathlib
import hashlib
import itertools
import subprocess
import sys
import tempfile
import os

ROOT = pathlib.Path(__file__).resolve().parents[1]
REF = pathlib.Path(sys.argv[1]).resolve()
PIN = "0f116dcf5f874911bbeea8f7b94891472deda453"
sha = subprocess.check_output(["git","-C",REF,"rev-parse","HEAD"],text=True).strip()
assert sha == PIN, sha
src = (REF/"control/windows.cpp").read_bytes()
assert src == subprocess.check_output(["git","-C",REF,"show",f"{PIN}:control/windows.cpp"])
with tempfile.TemporaryDirectory(prefix="glyphfall-server-oracle-") as temp:
    tmp = pathlib.Path(temp)
    inc = src[src.index(b"    bool connect(HANDLE") : src.index(b"    void run(Handle")]
    (tmp/"listener_connect.inc").write_bytes(inc)
    exe = tmp/"oracle"
    subprocess.run(["c++","-std=c++20","-I"+str(tmp),str(ROOT/"tests/win_listener_oracle.cpp"),"-o",str(exe)],check=True)
    subprocess.run(["cargo","build","--offline","--locked","--bin","win_listener_connect_probe"],cwd=ROOT,check=True)
    vectors = list(itertools.product([0,5,109,231,232,535,536,995,997],[0,1,128,258,4294967295],[0,1]))
    fixtures = "".join(f"{a} {b} {c}\n" for a,b,c in vectors)
    def invoke(program):
        return subprocess.run([program],input=fixtures,text=True,check=True,capture_output=True).stdout.splitlines()
    cxx = invoke(exe)
    rust = invoke(pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT/"target"))/"debug/win_listener_connect_probe")
    assert len(cxx)==len(rust)==len(vectors)
    matches = sum(a==b for a,b in zip(cxx,rust))
    print(f"C++ baseline: {sha}")
    print(f"Fixture SHA-256: {hashlib.sha256(fixtures.encode()).hexdigest()}")
    print(f"Named-pipe wait outcomes and complete traces: {matches}/{len(vectors)} matched")
    assert matches == len(vectors)
