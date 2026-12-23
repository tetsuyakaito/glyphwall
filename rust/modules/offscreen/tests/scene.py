#!/usr/bin/env python3
"""Differential test: unchanged C++ scene vs Rust source on the same live OpenGL driver."""
import argparse, collections, itertools, json, os, pathlib, random, shlex, subprocess, tempfile
ROOT=pathlib.Path(__file__).resolve().parents[1]
PIN="0f116dcf5f874911bbeea8f7b94891472deda453"
def run(args,**kw):return subprocess.run(args,check=True,**kw)
def fixture():
    events=[];draws=[]
    def add(op,*vs):events.append(op+" "+" ".join(str(v) for v in vs))
    def draw(pic,t):
        add("D",pic,t);draws.append((pic,t))
    for p in [(0,83,47,1,1,9,0),(1,47,77,1,1,43,1),(2,83,47,1,1,9,2),(3,79,63,4,3,97,3),
              (4,83,47,1,1,19,4),(5,47,77,8,9,12,1),(6,1,19,1,1,0,1),(7,29,1,2,1,0,0)]:
        add("P",*p)
    for (w,h),e in itertools.product([(128,72),(77,123),(199,111)],range(3)):
        add("S",w,h)
        # No outgoing wallpaper for the first transition.
        add("H",0,e,2800,8,55,200,42,e)
        for t in [0,110000,580000,1249999,1250000,1550000,1675000,2100000,2390000,2699999,2700000,2800000]:
            draw(0,t)
        # Outgoing grid, alpha, non-square source pixels and presentation.
        add("H",3,e,2800,10,61,200,-7,13|e)
        for t in [0,120000,560000,1250000,1550000,2150000,2450000,2700000,2800000]:
            draw(3,t)
        # Interrupt a reveal, keeping a frozen outgoing RGBA wallpaper.
        if e!=2:
            add("H",1,e,2800,6,65,200,31,0)
            draw(1,420000)
            add("H",5,e,2800,8,69,200,22,9)
            for t in [0,170000,660000,1250000,2115000,2800000]:
                draw(5,t)
        # A similar unshared frame and a cut update analysis history.
        add("H",0,2,2800,9,40,200,35,0)
        for pic in [0,0,2,4,2,6,6,7]:draw(pic,3000000)
        # Zero-duration and automatic target.
        add("H",4,e,0,9,0,64,5,6)
        draw(4,0);draw(4,900000)
    return ("\n".join(events)+"\n").encode(),draws
def main():
    a=argparse.ArgumentParser();a.add_argument("reference",type=pathlib.Path);a.add_argument("--cflags",default="");a.add_argument("--libs",default="-lEGL -lGL -lfreetype -lpng");a.add_argument("--cargo",default="cargo");a.add_argument("--only-default-refine",action="store_true");v=a.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        d=pathlib.Path(tmp);reference=d/"reference";reference.mkdir()
        blob=subprocess.check_output(["git","-C",str(v.reference),"archive",PIN])
        run(["tar","-x","-C",str(reference)],input=blob)
        sources=["platform/egl.cpp","render/renderer.cpp","src/scene.cpp","visual/atlas.cpp","motion/motion.cpp","motion/timeline.cpp"]
        for shader in (reference/"shaders").rglob("*"):
            if shader.is_file():assert shader.read_bytes()==(ROOT/shader.relative_to(reference)).read_bytes()
        assert (reference/"fonts/mono.ttf").read_bytes()==(ROOT/"fonts/mono.ttf").read_bytes()
        run(["c++","-std=c++20","-O2","-I"+str(reference/"include"),*shlex.split(v.cflags),str(ROOT/"oracle/scene.cpp"),*(str(reference/s) for s in sources),*shlex.split(v.libs),"-o",str(d/"cpp")])
        run([v.cargo,"build","--offline","--release","--target-dir",str(d/"target")],cwd=ROOT)
        data,draws=fixture(); metrics={}
        for compare in ([0] if v.only_default_refine else [0,1]):
            env=os.environ.copy();env["GLYPHFALL_REFINE_BLEND"]=str(compare)
            dirs=[d/f"cpp{compare}",d/f"rust{compare}"]
            for x in dirs:x.mkdir()
            pairs=[(d/"cpp",reference),(d/"target/release/scene-probe",ROOT)]
            runs=[run([str(exe),str(root),str(x)],input=data,stdout=subprocess.PIPE,env=env).stdout.decode().splitlines() for x,(exe,root) in zip(dirs,pairs)]
            if runs[0]!=runs[1]:
                i=next(i for i,(a,b) in enumerate(zip(runs[0],runs[1])) if a!=b)
                raise AssertionError(("stage mismatch",i,runs[0][i],runs[1][i]))
            assert len(runs[0])==len(draws)+2
            counts=collections.Counter(line.split()[0] for line in runs[0][2:])
            totals=collections.Counter();nonblank=0
            for i,(pic,t) in enumerate(draws):
                for ending in ["rgba","grid"]:
                    a,b=((x/f"{i}.{ending}").read_bytes() for x in dirs)
                    if a!=b:
                        j=next((j for j,(u,v) in enumerate(zip(a,b)) if u!=v),min(len(a),len(b)))
                        raise AssertionError((i,pic,t,ending,"bytes",len(a),len(b),"first mismatch",j,a[j:j+8].hex(),b[j:j+8].hex(),runs[0][i+2]))
                    totals[ending]+=len(a)
                    if ending=="rgba" and any(a[0::4]):nonblank+=1
            assert nonblank>len(draws)*.8
            metrics[str(compare)]={"driver":runs[0][:2],"frames":len(draws),"nonblank_frames":nonblank,"framebuffer_bytes":totals["rgba"],"grid_bytes":totals["grid"],"phases":dict(counts)}
        print(json.dumps({"baseline":PIN,"scope":"Unchanged C++ EGL, Scene, renderer, atlas, motion and timeline, compared against Rust on raw-picture fixtures, including outgoing snapshot, adjacent history, default and blend refine.", "runs":metrics},indent=2))
if __name__=="__main__":main()
