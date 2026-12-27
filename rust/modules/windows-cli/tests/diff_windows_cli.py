#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Select the C++ Windows option branches; mock every native route on host."""
import hashlib
import itertools
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
REF = pathlib.Path(sys.argv[1]).resolve()
NLOH = pathlib.Path(sys.argv[2]).resolve()
PIN = "0f116dcf5f874911bbeea8f7b94891472deda453"
assert subprocess.check_output(["git", "-C", REF, "rev-parse", "HEAD"], text=True).strip() == PIN

def pinned(path):
    b = (REF / path).read_bytes()
    assert b == subprocess.check_output(["git", "-C", REF, "show", f"{PIN}:{path}"])
    return b.decode()

def windows_branch(text):
    out, conditional, emitting = [], False, True
    for line in text.splitlines(keepends=True):
        token = line.strip()
        if token == "#ifdef _WIN32":
            assert not conditional
            conditional = True
            emitting = True
        elif conditional and token == "#else":
            emitting = False
        elif conditional and token == "#endif":
            conditional, emitting = False, True
        elif emitting:
            out.append(line)
    assert not conditional
    return "".join(out)

main = windows_branch(pinned("src/main.cpp"))
# Host mocks consume UTF-8 argv; do not pretend to exercise native Win32 wmain.
assert main.count("int wmain(int argc, wchar_t** argv)") == 1
main = main.replace("int wmain(int argc, wchar_t** argv)", "int main(int argc, char** argv)")
opts = windows_branch(pinned("control/options.cpp"))
win = pinned("control/windows.cpp")
tail = win[win.index("int client(const Options& o)"):win.rindex("} // namespace gf")]
with tempfile.TemporaryDirectory(prefix="glyphfall-win-cli-oracle-") as work:
    t = pathlib.Path(work)
    (t/"main.cpp").write_text(main)
    (t/"options.cpp").write_text(opts)
    (t/"windows_client.inc").write_text(tail)
    cpp=t/"oracle"
    subprocess.run(["c++","-std=c++20",'-DGF_VERSION="1.0.3"',f"-I{REF/'include'}",
        f"-I{NLOH}",f"-I{t}",t/"main.cpp",t/"options.cpp",
        ROOT/"tests/windows_cli_oracle.cpp","-o",cpp],check=True)
    subprocess.run(["cargo","build","--offline","--locked","--release","--example","windows_cli_mock"],
                   cwd=ROOT,check=True)
    target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT/"target"))
    rust = target/"release/examples/windows_cli_mock"

    scenarios = []
    def add(argv, response=None, failure=False):
        if response is None: response = {"ok": True}
        scenarios.append((argv, response, failure))

    for a in [[],["--version"],["--version","x"],["--version","--help"],["set","--","--help"],
              ["bad"],["status","--help"],["daemon","--help"],["retry","--help"],["-h"]]:
        add(a)
    commands = {
        "status":[], "retry":[], "daemon":[], "capture":[],
        "set":["壁/white photo.png"], "adjust":[], "playlist":["photos"],
        "pause":[], "resume":[], "toggle":[], "stop":[], "next":[], "prev":[], "rotation":[],
    }
    flags = [[],["--restore"],["--json"],["--mono"],["--spaces"],["--replay"],["--fps","090"],
             ["--backend","auto"],["--backend","windows"],["--backend","wayland"],["--output","Primary display"],
             ["--seed","-0"],["--size","100x110"],["--cols","7"],["--interval-minutes","0"],
             ["--interval-minutes","3"],["--dir","a b"],["--times","0,1.5"],["--old-mono"],
             ["--no-spaces"],["--color"],["--", "文\n字.png"],["--to","x"]]
    for command,opts in itertools.product(commands,flags): add([command]+opts+commands[command])
    for a in [["status"],["status","--json"],["retry"],["set","字 a"],["rotation","--interval-minutes","1"]]:
        for obj in [{"ok":True}, {}, {"error":"Unable to read"}, {"error":"日本語🖼️\0truncated"},
                    {"error":None}, {"error":0}, {"error":[1]}, {"error":True}, {"error":{}},
                    {"nested":[{},[],{"fps":60.0,"tiny":1e-8,"subnormal":5e-324,
                                      "negative_zero":-0.0,"huge":1e27,"unicode":"λ🎞"}], "a":1}]:
            add(a,obj)
        add(a,failure=True)
    for s in ["name with spaces.png", "a//b", "../relative", "./x/../a", "", "壁紙.jpg", "--mono"]:
        add(["set","--",s])
    def run(program, args, data, fails):
        env=os.environ.copy();env.pop("MOCK_FAILURE",None)
        env["MOCK_REPLY"]=json.dumps(data,ensure_ascii=False,separators=(",",":"))
        if fails: env["MOCK_FAILURE"]="1"
        r=subprocess.run([program,*args],cwd=t,env=env,capture_output=True,timeout=5)
        return r.returncode, r.stdout, r.stderr
    bad=[]
    digest=hashlib.sha256()
    for vec in scenarios:
        l=run(cpp,*vec)
        r=run(rust,*vec)
        if l!=r: bad.append((vec,l,r))
        digest.update(json.dumps(vec,ensure_ascii=False,sort_keys=True).encode()+b"\n")
    print(f"Pinned C++ baseline: {PIN}")
    print(f"Fixture SHA-256: {digest.hexdigest()}")
    print(f"Matched byte-exact stdout/stderr, exit codes and forwarded fixture argv: {len(scenarios)-len(bad)}/{len(scenarios)}")
    print("Windows option branches and client() with host mocks; no native Win32 or native path tests.")
    for x in bad[:12]: print("MISMATCH",x)
    sys.exit(bool(bad))
