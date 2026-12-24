#!/usr/bin/env python3
"""Verify native Rust marshalling and context calls against unchanged C++ sources with interposed ABI."""
import argparse,collections,json,os,pathlib,shlex,subprocess,tempfile
ROOT=pathlib.Path(__file__).resolve().parents[1]
PIN="0f116dcf5f874911bbeea8f7b94891472deda453"
def main():
    p=argparse.ArgumentParser();p.add_argument("reference",type=pathlib.Path);p.add_argument("--cflags",default="");p.add_argument("--libs",default="-lwayland-client");p.add_argument("--cargo",default="cargo");v=p.parse_args()
    def pin(path):return subprocess.check_output(["git","-C",str(v.reference),"show",PIN+":"+path])
    def run(*args,**kwargs):return subprocess.run(args,check=True,**kwargs)
    for path in (ROOT/"protocols").glob("*.xml"):assert pin("platform/protocols/"+path.name)==path.read_bytes()
    with tempfile.TemporaryDirectory() as tmp:
        d=pathlib.Path(tmp);(d/"wayland.cpp").write_bytes(pin("platform/wayland.cpp"))
        (d/"internal.hpp").write_text('#include "mock.hpp"\n')
        native=pin("platform/desktop.cpp").decode()
        e=native.index("\nnamespace gf {")
        (d/"desktop_native.inc").write_text(native[:e])
        f=[*shlex.split(v.cflags),"-I"+str(ROOT/"bindings"),"-I"+str(ROOT/"oracle"),"-I"+str(ROOT/"oracle/compat"),"-I"+tmp]
        objs=[]
        for path in (ROOT/"bindings").glob("*.c"):
            out=d/(path.stem+".o")
            run("cc","-c","-O2",*f,str(path),"-o",str(out));objs.append(str(out))
        mock=str(d/"mock.o")
        run("c++","-std=c++20","-O2","-c",*f,str(ROOT/"oracle/mock.cpp"),"-o",mock)
        run("c++","-std=c++20","-O2",*f,str(ROOT/"oracle/main.cpp"),mock,*objs,*shlex.split(v.libs),"-o",str(d/"cpp"))
        run(v.cargo,"rustc","--offline","--release","--features","mock","--bin","wayland-probe","--target-dir",str(d/"target"),"--","-C",f"link-arg={mock}","-C","link-arg=-lstdc++",cwd=ROOT)
        seen=collections.Counter();out={}
        for s in [0,1,2,4,5,6,7]:
            a,b=[run(str(exe),str(s),stdout=subprocess.PIPE).stdout.decode().splitlines() for exe in [d/"cpp",d/"target/release/wayland-probe"]]
            for i,(x,y) in enumerate(zip(a,b)):
                if x!=y:raise AssertionError((s,i,a[max(0,i-3):i+1],b[max(0,i-3):i+1]))
            assert len(a)==len(b),(s,len(a),len(b))
            seen.update(x.split()[0] for x in a if x)
            out[s]=len(a)
        print(json.dumps(dict(baseline=PIN,matched_trace_records=sum(out.values()),per_scenario=out,kinds=dict(seen),native_display_contacted=False),indent=2))
if __name__=="__main__":main()
