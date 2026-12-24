#!/usr/bin/env python3
"""Use the original wayland.cpp with in-memory protocol stubs (no native I/O)."""
import argparse, collections, itertools, json, pathlib, random, subprocess, tempfile
ROOT=pathlib.Path(__file__).resolve().parents[1]
PIN="0f116dcf5f874911bbeea8f7b94891472deda453"
def fixture():
    a=[]
    def add(op,*v):a.append(op+" "+" ".join(map(str,v)))
    def setup(c,view,wl=4):
        add("RESET");add("GLOBAL","wl_compositor",1,c);add("GLOBAL","zwlr_layer_shell_v1",2,wl)
        if view==1:add("GLOBAL","wp_viewporter",3,4)
    for (c,o,v,transform,scale) in itertools.product([2,3,4,9],[1,2,3,7],[0,1,2],[0,1,4,7],[0,1,2,3]):
        setup(c,v,1 if o<3 else 7);add("GLOBAL","wl_output",11,o)
        add("MODE",11,0,8880,5550)
        add("GEOM",11,transform);add("SCALE",11,scale)
        add("UPDATE")
        if v==2:add("GLOBAL","wp_viewporter",3,3)
        add("CONFIG",11,33,0 if transform in (0,1) else 1200,713 if transform in (0,7) else 0)
        add("UPDATE")
        add("MODE",11,1,2560,1600);add("DONE",11);add("UPDATE")
        add("BEGIN","WL-11");add("BEGIN","WL-11");add("PRESENT","WL-11")
        add("CONFIG",11,34,1270,777);add("UPDATE")
        add("FRAME",11);add("PRESENT","WL-11")
        add("MODE",11,1,1920,1080);add("UPDATE")
        add("BEGIN","WL-11");add("FRAME",11);add("PRESENT","WL-11")
        add("REMOVE" if o<3 else "CLOSE",11);add("UPDATE");add("DRAIN")
    for r in [1,2,3,4]:
        setup(r,1);add("GLOBAL","wl_output",25,1);add("GLOBAL","wl_output",5,4)
        add("GLOBAL","wl_output",9,1);add("REMOVE",9);add("UPDATE")
        add("NAME",5,"Monitor-B");add("CONFIG",5,33,100,40);add("DONE",5)
        add("CONFIG",25,55,100,40);add("UPDATE")
        add("BEGIN","Monitor-B");add("PRESENT","Monitor-B")
        add("BEGIN","WL-25");add("PRESENT","WL-25");add("FRAME",5);add("BEGIN","missing")
        add("UPDATE");add("DRAIN")
    for failure in ["WINDOW_ERROR","EGL_ERROR","SWAP_ERROR"]:
        setup(4,1)
        add("GLOBAL","wl_output",8,4);add("MODE",8,1,2560,1440);add("UPDATE");add("DONE",8)
        add("CONFIG",8,55,1280,720);add("UPDATE")
        if failure=="SWAP_ERROR":add("BEGIN","WL-8")
        add(failure,"WL-8");add("BEGIN","WL-8");add("DRAIN")
    rng=random.Random(40111)
    setup(4,1);add("GLOBAL","wl_output",2,4);add("MODE",2,1,1440,900);add("UPDATE");add("DONE",2)
    add("CONFIG",2,7,1440,900);add("UPDATE")
    for prepare,flush,wait,read,pending,queued in itertools.product([0,-1],[0,-1,-2],[0,1,4,5,8,16,-1],[0,-1],[0,-1],[0,2]):
        add("DISPATCH",prepare,flush,wait,read,pending,rng.choice([-1,0,7,42]),rng.choice([-1,0,16,100]),queued)
    add("DRAIN")
    return a
def main():
    p=argparse.ArgumentParser();p.add_argument("reference",type=pathlib.Path);p.add_argument("--cargo",default="cargo");v=p.parse_args()
    script=fixture();commands=collections.Counter(x.split()[0] for x in script)
    with tempfile.TemporaryDirectory() as tmp:
        d=pathlib.Path(tmp)
        src=subprocess.check_output(["git","-C",str(v.reference),"show",PIN+":platform/wayland.cpp"])
        (d/"wayland.cpp").write_bytes(src)
        (d/"internal.hpp").write_text('#include "mock.hpp"\n')
        for header in ("wayland-client.h","wayland-egl.h","viewporter-client-protocol.h","wlr-layer-shell-unstable-v1-client-protocol.h"):(d/header).write_text("")
        subprocess.run(["c++","-O2","-std=c++20","-I"+tmp,"-I"+str(ROOT/"oracle"),str(ROOT/"oracle/main.cpp"),"-o",str(d/"cpp")],check=True)
        subprocess.run([v.cargo,"build","--release","--offline","--target-dir",str(d/"target")],cwd=ROOT,check=True)
        data=("\n".join(script)+"\n").encode()
        def output(e):return subprocess.run([str(e)],input=data,capture_output=True,check=True).stdout.decode().splitlines()
        a,b=output(d/"cpp"),output(d/"target/release/glyphfall-wayland-state")
        assert len(a)==len(b)==len(script)
        stats=collections.Counter()
        for i,(x,y) in enumerate(zip(a,b)):
            if x!=y:raise AssertionError((i,script[max(0,i-3):i+1],x,y))
            for msg in x.split("|"):
                if msg:stats[msg.split()[0]]+=1
        print(json.dumps({"baseline":PIN,"command_counts":dict(commands),"step_count":len(script),"verified_actions_and_snapshots":sum(stats.values()),"records":dict(stats),"io":"Mocked Wayland/EGL calls only; original C++ file compiled unchanged."},indent=2))
if __name__=="__main__":main()
