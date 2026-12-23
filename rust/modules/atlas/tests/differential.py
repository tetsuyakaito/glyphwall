#!/usr/bin/env python3
"""Compare real C++ and Rust byte streams; no synthetic pixel goldens or digests-only comparison."""
import argparse,hashlib,json,os,pathlib,subprocess,tempfile
ROOT=pathlib.Path(__file__).resolve().parents[1]
PIN="0f116dcf5f874911bbeea8f7b94891472deda453"
def git(repo,path):return subprocess.check_output(["git","-C",str(repo),"show",PIN+":"+path])
def run(args,**kwargs):return subprocess.run(args,check=True,**kwargs)
def main():
    p=argparse.ArgumentParser();p.add_argument("reference",type=pathlib.Path);p.add_argument("--cflags",default="");p.add_argument("--libs",default="-lfreetype");p.add_argument("--cargo",default="cargo");p.add_argument("--extra-widths",default="");a=p.parse_args()
    source=git(a.reference,"render/renderer.cpp").decode()
    with tempfile.TemporaryDirectory() as tmp:
        d=pathlib.Path(tmp);(d/"glyphfall").mkdir()
        (d/"glyphfall/core.hpp").write_bytes(git(a.reference,"include/glyphfall/core.hpp"))
        (d/"atlas.cpp").write_bytes(git(a.reference,"visual/atlas.cpp"))
        (d/"reference_parts.inc").write_text(source[source.index("struct Typeface {"):source.index("struct Strike {")]+source[source.index("int strikeWidth("):source.index("struct Resources {")])
        run(["c++","-O2","-std=c++20","-I"+tmp,*a.cflags.split(),str(d/"atlas.cpp"),str(ROOT/"oracle/main.cpp"),*a.libs.split(),"-o",str(d/"oracle")])
        run([a.cargo,"build","--release","--offline","--target-dir",str(d/"target")],cwd=ROOT)
        bins=[str(d/"oracle"),str(d/"target/release/glyphfall-atlas")]
        def compare(args,fail=False):
            def output(exe):
                z=subprocess.run([exe,*map(str,args)],capture_output=True)
                assert z.returncode==(1 if fail else 0),(exe,args,z.returncode,z.stderr[:100])
                return (z.stderr if fail else z.stdout)
            a,b=(output(bin) for bin in bins)
            if a!=b:
                i=next((i for i,(x,y) in enumerate(zip(a,b)) if x!=y),min(len(a),len(b)))
                raise AssertionError((args,"byte offset",i,"lengths",len(a),len(b),a[i:i+20].hex(),b[i:i+20].hex()))
            return len(a),hashlib.sha256(a).hexdigest()
        assert git(a.reference,"fonts/mono.ttf")== (ROOT/"assets/mono.ttf").read_bytes()
        abi=compare(["abi"]); strike=compare(["strike"]);assert strike[0]==8193*19*4
        summary={"baseline":PIN,"abi_fields":12,"strike_cases":8193*19,"per_width":{}}
        widths=sorted(set([1,2,3,4,*range(5,33),40,48,64,80,96]+[int(w) for w in a.extra_widths.split(",") if w]))
        summary["atlas_widths"]=widths
        for w in widths:
            n,sha=compare([ROOT/"assets/mono.ttf",w]);px=16*(w+4)*6*(2*w+4)
            assert n==12+px+95*19*4+95*20*4+256*4*4
            summary["per_width"][w]={"atlas_bytes":px,"stream_bytes":n,"sha256":sha}
        bad=d/"bad.ttf";bad.write_bytes(b"not a font")
        for path,w in [(ROOT/"assets/mono.ttf",-1),(ROOT/"assets/mono.ttf",0),(ROOT/"assets/mono.ttf",513),(bad,16),(d/"not-found",16)]:
            compare([path,w],True)
        summary["error_cases"]=5
        summary["total_atlas_bytes"]=sum(rec["atlas_bytes"] for rec in summary["per_width"].values())
        summary["total_glyphs"]=len(widths)*95
        print(json.dumps(summary,indent=2))
if __name__=="__main__":main()
