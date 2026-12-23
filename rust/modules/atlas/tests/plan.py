#!/usr/bin/env python3
import argparse,itertools,json,pathlib,random,subprocess,tempfile
from differential import ROOT,PIN,git,run
def main():
    ap=argparse.ArgumentParser();ap.add_argument("reference",type=pathlib.Path);ap.add_argument("--cargo",default="cargo");a=ap.parse_args()
    source=git(a.reference,"render/renderer.cpp").decode()
    with tempfile.TemporaryDirectory() as tmp:
        d=pathlib.Path(tmp);(d/"glyphfall").mkdir();(d/"glyphfall/core.hpp").write_bytes(git(a.reference,"include/glyphfall/core.hpp"))
        for name,start,end in [("scene","bool sceneCut(","struct Level {"),("strike","int strikeWidth(","struct Resources {"),("geometry","    double ratio =","    auto& program = gpu.analyze;")]:
            (d/(name+"_part.inc")).write_text(source[source.index(start):source.index(end)])
        run(["c++","-std=c++20","-O2","-I"+tmp,str(ROOT/"oracle/plan.cpp"),"-o",str(d/"oracle")])
        run([a.cargo,"build","--release","--offline","--bin","plan-probe","--target-dir",str(d/"target")],cwd=ROOT)
        inputs=[]
        def add(op,vals):inputs.append(op+" "+" ".join(str(v) for v in vals))
        p=0
        for (w,h),c,(fw,fh),(num,den),contain,limit in itertools.product([(0,0),(1,1),(29,4100),(4096,1),(1080,1920),(1920,1080),(2560,1600),(8192,4320)],[-1,0,1,2,15,32,80,127,200,640,2048,8192,8193],[(1,1),(33,31),(800,600),(4096,256)],[(1,1),(4,3),(8,9)],range(2),[256,8192]):
            add("P",(w,h,c,fw,fh,num,den,contain,limit));p+=1
        rng=random.Random(0x615);s=0
        for _ in range(7000):
            w,h,fw,fh,c=[rng.randrange(1,12001) for i in range(5)];add("P",(w,h,c,fw,fh,rng.randrange(1,126),rng.randrange(1,126),rng.randrange(2),16384));p+=1
        for (w,h),mode,delta,sar in itertools.product([(1,1),(7,5),(31,17),(32,18),(91,53),(151,122)],range(5),[0,1,29,30,31,57,127,255],range(2)):
            add("S",(w,h,rng.randrange(2**31),mode,delta,sar));s+=1
        data=("\n".join(inputs)+"\n").encode()
        def stream(exe):return run([str(exe)],input=data,stdout=subprocess.PIPE).stdout.decode().splitlines()
        a,b=stream(d/"oracle"),stream(d/"target/release/plan-probe");assert len(a)==len(b)==len(inputs)
        for i,(x,y) in enumerate(zip(a,b)):
            if x!=y:raise AssertionError((inputs[i],x,y))
        out={"baseline":PIN,"geometry_cases":p,"successful_plans":sum(x.startswith("ok ") for x in a),"scene_cut_cases":s,"differential_failures":0,"notes":"Geometry math and scene-cut function are extracted from pinned C++; no GL calls were made."}
        print(json.dumps(out,indent=2))
if __name__=="__main__":main()
