#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import itertools, os, subprocess, sys
from pathlib import Path
p=Path(__file__).resolve().parent.parent
runtime=str(p/"target/private")
env=dict(os.environ, XDG_RUNTIME_DIR=runtime, LC_ALL="C")
pairs=[]
def compare(args, e, kind):
    def run(exe):
        return subprocess.check_output([p/"target"/exe,*map(str,args)],env=e,text=True).rstrip("\n")
    x,y=run("oracle"),run("probe")
    if x!=y: raise AssertionError((args,e["XDG_RUNTIME_DIR"],x,y))
    pairs.append(kind)
    return x
for v in ("","relative","/definitely-unavailable-glyphfall-test",runtime,runtime+"/",runtime+"//",str(p/"target/public"),str(p/"LICENSE"),str(p/"target/private/../private")):
    compare(["runtime"],env|{"XDG_RUNTIME_DIR":v},"runtime")
for state,base,home in itertools.product([0,1],["","relative","/","///","/data","/data//","/data/./x","/data/../other"],["","relative","/usr/abc","/usr/abc//"]):
    compare(["xdg",state],env|{"XDG_CONFIG_HOME":base,"XDG_STATE_HOME":base,"HOME":home},"xdg")
for v in ["","/","a","/a//x"]+["/"+"a"*n for n in range(100,112)]+["é"*n for n in range(48,60)]:
    compare(["address",v],env,"address")
for nonblocking,mode in itertools.product([0,1],[1,-3,-4]):
    compare(["open",1,mode,nonblocking],env,"mock-open")
for mode in [-1,0,1,2]:
    for size in [-1,0,2,3,17,65534,65535,65536,65537,99999]:
        compare(["client",mode,size],env,"mock-request")
for n in [0,1,2,96,65532,65533,65534,65535,65536,65537,100000]:
    compare(["peer",n],env,"mock-frame")
print(f"Matched {len(pairs)} pairs: "+", ".join(f"{k}={pairs.count(k)}" for k in dict.fromkeys(pairs)))
for nonblocking in (0,1):
    result=compare(["open",0,1,nonblocking],env,"native-open")
    print(f"Native open nonblocking={nonblocking} (no listener): {result}")
