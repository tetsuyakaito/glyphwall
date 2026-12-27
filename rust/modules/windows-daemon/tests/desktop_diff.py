#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare mocked snapshot classification to the unmodified pinned C++ Survey::window."""
from pathlib import Path
import hashlib, json, random, subprocess, sys, tempfile
sha="0f116dcf5f874911bbeea8f7b94891472deda453"
ref=Path(sys.argv[1]).resolve()
rust=str(Path(sys.argv[2]).resolve())
source=subprocess.check_output(["git","-C",str(ref),"show",f"{sha}:platform/power.cpp"]).decode()
fn=source.split("    void window(HWND hwnd) {",1)[1].split("    void includeBackgroundApps()",1)[0]
template=(Path(__file__).parent/"desktop_oracle.cpp.in").read_text()
seed=188012
rng=random.Random(seed)
rows=[]
for i in range(14000):
    covered_case = i%5
    accurate=0 if i%11==0 else 1
    foreground=rng.randrange(10)
    data=[]
    if covered_case==1: data = [11,0,0,4,7,0,0,0,0,1,9,4,0,8,7,0,0,0,0,1]
    if covered_case==2: data = [11,0,0,4,7,0,0,0,1,1,9,4,0,8,7,0,0,0,0,1]
    if covered_case==3: data = [11,-1,-1,9,9,0,1,1,0,1]
    if covered_case==4: data = [11,-1,-1,9,9,0,1,0,0,1]
    for j in range(rng.randrange(10) if i%4 else 0):
        l,t=rng.randrange(-9,9),rng.randrange(-9,9)
        r,b=l+rng.randrange(9),t+rng.randrange(9)
        data.extend([rng.randrange(0,7),l,t,r,b,int(j==foreground),rng.randrange(2),rng.randrange(2),rng.randrange(2),int(rng.randrange(5)!=0)])
    rows.append([accurate,*data])
serial="".join(" ".join(map(str,row))+"\n" for row in rows).encode()
with tempfile.TemporaryDirectory() as tmp:
    src=Path(tmp)/"mock.cpp"
    src.write_text(template.replace("    // INSERT_UNMODIFIED_PINNED_WINDOW_BODY","    void window(HWND hwnd) {"+fn))
    bin=Path(tmp)/"mock"
    subprocess.run(["c++","-std=c++20","-O2",str(src),"-o",str(bin)],check=True)
    c=subprocess.check_output([bin],input=serial)
    r=subprocess.check_output([rust],input=serial)
a,b=c.splitlines(),r.splitlines()
assert len(rows)==len(a)==len(b)
for i,(x,y) in enumerate(zip(a,b,strict=True)):
    if x!=y: raise SystemExit(f"mismatch {i}: {rows[i]}: C++ {x!r}; Rust {y!r}")
print(json.dumps({"seed":seed,"snapshots":len(rows),"window_flags":sum((len(x.split())-1)//3 for x in a)*3,
    "covered_count":sum(x.startswith(b"1") for x in a),"input_sha256":hashlib.sha256(serial).hexdigest(),
    "shared_output_sha256":hashlib.sha256(c).hexdigest(),"reference":sha,"method":"unmodified Survey::window with synthetic GDI rectangles/masks; no Win32 process, display, or region calls"},indent=2))
