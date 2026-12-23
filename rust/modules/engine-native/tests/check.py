#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Pinned C++ engine actions + actual FFmpeg/llvmpipe output comparison."""
from pathlib import Path
import argparse, hashlib, json, math, os, subprocess
parser=argparse.ArgumentParser()
parser.add_argument("reference",type=Path)
parser.add_argument("--cpp",type=Path)
parser.add_argument("--rust",type=Path)
args=parser.parse_args()
root=args.reference.resolve()
home=Path(__file__).resolve().parent.parent
base=root/"examples"/"media"
wall=str(base/"landscape.png")
old=str(base/"scarlet.png")
vid=str(base/"motion.mp4")
E=dict(os.environ,LC_ALL="C",LIBGL_ALWAYS_SOFTWARE="1",LP_NUM_THREADS="2")
def at(op,t=0,**fields):return dict(op=op,t=round(t*1e9),**fields)
def outputs(*out,t=0):return at("outputs",t,outputs=out)
def command(t,*args):return at(args[0],t,args=args)
def prepare(t):return at("prepare",t)
def draw(t,output="eDP-1"):return at("draw",t,output=output)
def pause(t,command):return at("pause",t,command=command)
edp=("eDP-1",[160,96])
dp=("DP-2",[192,108])
samples=[
("initial-fall",[
    outputs(edp),command(1,"set",old,"--transition","none"),prepare(1),draw(1),
    command(2,"set",vid,"--transition","fall","--fps","24","--fit","contain"),prepare(2),
    *[draw(t) for t in [2,2.001,2.07,2.28,2.94,3.18,3.72,4.41,6.2,7.1,8.25,10.4]],
]),
("pause-adjust-resume",[
    outputs(edp),command(1,"set",vid,"--transition","none"),prepare(1),draw(1),draw(1.3),
    pause(1.3,"pause"),draw(1.8),draw(3.2),
    command(3.3,"adjust","--mono","--cols","36","--fps","14"),
    draw(3.3),draw(3.7),pause(4.2,"resume"),draw(4.2),draw(4.47),
    command(5,"adjust","--transition","wipe","--duration-ms","2000","--direction","right-to-left"),
    draw(5),draw(5.2),draw(5.9),draw(7.1),
]),
("multi-output-wipe-and-resize",[
    outputs(edp,dp),command(1,"set",wall,"--transition","none"),prepare(1),draw(1),draw(1,"DP-2"),
    command(2,"set",vid,"--transition","wipe","--direction","right-to-left","--output","DP-2","--duration-ms","2500"),
    prepare(2),draw(2),draw(2,"DP-2"),draw(2.22,"DP-2"),draw(2.59,"DP-2"),
    command(2.6,"set",old,"--transition","fall","--output","DP-2"),
    prepare(2.6),draw(2.6,"DP-2"),draw(2.785,"DP-2"),
    outputs(edp,("DP-2",[176,104]),t=3.5),draw(3.5),draw(3.5,"DP-2"),
    command(4,"adjust","--color","--cols","44","--output","DP-2"),draw(4,"DP-2"),
]),
("native-prefetch-readiness",[
    outputs(edp),command(1,"set",vid,"--transition","none"),prepare(1),draw(1),pause(1,"pause"),draw(3.2),
    command(3.3,"adjust","--mono","--cols","40"),draw(3.3),
]),
]
def run(exe,case,mode=None):
    av=[exe,root]
    if mode:av.append(mode)
    r=subprocess.run(av,encoding="utf-8",input=json.dumps(case)+"\n",capture_output=True,env=E,timeout=60)
    assert r.returncode==0,(str(exe),r.returncode,r.stderr[-3000:])
    return json.loads(r.stdout)
def compare(a,b,case):
    assert a[:2]==b[:2],(case,a[:2],b[:2])
    assert a[0] is None,(case,a[0])
    a,b=a[2],b[2]
    if a is None:
        assert b is None
        return None
    assert b is not None,case
    assert a[:4]==b[:4] and a[6]==b[6] and all(math.isclose(a[i],b[i],rel_tol=2e-7,abs_tol=2e-9) for i in [4,5]),(case,a[:7],b[:7])
    for i in [7,8]:
        assert a[i]==b[i],(case,"rgba" if i==7 else "grids",len(a[i]),len(b[i]),a[:7],b[:7])
    return bytes.fromhex(a[7]),bytes.fromhex(a[8])
tot=dict(actions=0,frames=0,rgba_pixels=0,grid_bytes=0)
for name,case in samples:
    c=run((args.cpp or home/"target"/"engine-oracle"/"oracle").resolve(),case)
    r=run((args.rust or home/"target"/"debug"/"examples"/"probe").resolve(),case,"--prefetch" if name.startswith("native-prefetch") else None)
    assert len(c)==len(r)==len(case)
    digest=hashlib.sha256()
    total=0
    for at_,(x,y) in enumerate(zip(c,r)):
        out=compare(x,y,(name,at_,case[at_]))
        if case[at_]["op"]=="draw":assert out is not None
        if out:
            rgba,grid=out
            tot["frames"]+=1
            total+=1
            tot["rgba_pixels"]+=len(rgba)//4
            tot["grid_bytes"]+=len(grid)
            digest.update(rgba);digest.update(grid)
    tot["actions"]+=len(case)
    print(name,total,digest.hexdigest())
print(json.dumps(tot,sort_keys=True))
