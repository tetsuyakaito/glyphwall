#!/usr/bin/env python3
"""Run the pinned C++ and Rust native X11 backends against the same mock ABI."""
import argparse,collections,itertools,json,os,pathlib,shlex,subprocess,tempfile
ROOT=pathlib.Path(__file__).resolve().parents[1]
PIN="0f116dcf5f874911bbeea8f7b94891472deda453"
def fixture():
    a=["ABI"]
    def cmd(*args):a.append(" ".join(map(str,args)))
    for (open_ok,shape,shape_query,(sm,sn),egl_ok) in itertools.product([0,1],[0,1],[0,1],[(0,9),(1,0),(1,1),(2,0)],[0,1]):
        cmd("RESET");cmd("BOOT",open_ok,shape,shape_query,sm,sn,1,1,1,6,egl_ok);cmd("OPEN");cmd("DROP")
    for (randr,query,(maj,minr),start) in itertools.product([0,1],[0,1],[(0,9),(1,2),(1,3),(2,0)],[0,1]):
        cmd("RESET");cmd("BOOT",1,1,1,1,1,randr,query,maj,minr,1)
        cmd("SCAN",start);cmd("MON","DP-3",1,-1880,22,1880,1080,1);cmd("MON","eDP-1",1,0,0,2560,1600,1)
        cmd("ROOT",1366,768);cmd("OPEN")
        using_randr=randr and query and (maj,minr)>=(1,3)
        if using_randr:
            cmd("BEGIN","DP-3")
            cmd("SCAN",1);cmd("MON","eDP-1",1,0,0,2560,1600,1);cmd("MON","DP-3",1,-1920,0,1920,1080,1)
            cmd("MON","inactive",0,0,0,0,0,1);cmd("MON","no-crtc",2,0,0,0,0,1)
            cmd("MON","zero-width",1,0,0,0,720,1);cmd("MON","missing",1,0,0,800,600,0)
            cmd("RESCAN");cmd("BEGIN","DP-3");cmd("BEGIN","DP-3");cmd("PRESENT","DP-3");cmd("BEGIN","eDP-1")
            cmd("SCAN",0);cmd("RESCAN")
            cmd("SCAN",1);cmd("MON","eDP-1",1,-77,45,1280,720,1);cmd("RESCAN");cmd("PRESENT","DP-3")
            cmd("PRESENT","eDP-1")
        else:
            cmd("BEGIN","X11");cmd("BEGIN","X11");cmd("PRESENT","X11");cmd("ROOT",1280,1024);cmd("RESCAN");cmd("PRESENT","X11")
        cmd("DROP")
    for (uses,ev,rc,errno,queued) in itertools.product([0,1],[0,1,8,9,16,17],[-1,0,1],[0,4,5],[0,1,2,3,4,5]):
        cmd("RESET");cmd("BOOT",1,1,1,1,1,uses,1,1,6,1);cmd("OPEN")
        cmd("POLL",ev,rc,errno)
        if queued==1:cmd("QUEUE",5)
        if queued==2:cmd("QUEUE",22)
        if queued==3:cmd("QUEUE",90);cmd("QUEUE",91)
        if queued==4:cmd("QUEUE",-22)
        if queued==5:cmd("QUEUE",-90);cmd("QUEUE",-91)
        cmd("DISPATCH",17,145);cmd("DROP")
    for getvis,visual,flags in itertools.product([0,1],[0,1],[0,1,2,3]):
        cmd("RESET");cmd("BOOT",1,1,1,1,1,0,1,1,6,1);cmd("OPEN")
        cmd("FAILS",getvis,visual,flags);cmd("BEGIN","X11");cmd("BEGIN","X11");cmd("PRESENT","X11");cmd("DROP")
    return a
def main():
    p=argparse.ArgumentParser();p.add_argument("reference",type=pathlib.Path);p.add_argument("--cflags",default="");p.add_argument("--cargo",default="cargo");v=p.parse_args()
    seq=fixture(); counts=collections.Counter(x.split()[0] for x in seq)
    with tempfile.TemporaryDirectory() as tmp:
        d=pathlib.Path(tmp);include=[*shlex.split(v.cflags),"-I"+str(ROOT/"oracle"),"-I"+tmp]
        s=subprocess.check_output(["git","-C",str(v.reference),"show",PIN+":platform/x11.cpp"])
        (d/"x11.cpp").write_bytes(s)
        (d/"internal.hpp").write_text('#include "mock.hpp"\n')
        def run(*args,**kwargs):return subprocess.run(args,check=True,**kwargs)
        run("c++","-std=c++20","-O2",*include,"-c",str(ROOT/"oracle/mock.cpp"),"-o",str(d/"mock.o"))
        run("c++","-std=c++20","-O2",*include,str(ROOT/"oracle/main.cpp"),str(d/"mock.o"),"-o",str(d/"cpp"))
        env=os.environ.copy();env["RUSTFLAGS"]=env.get("RUSTFLAGS","")+f" -C link-arg={d/'mock.o'} -C link-arg=-lstdc++"
        run(v.cargo,"build","--offline","--release","--features","mock","--target-dir",str(d/"target"),cwd=ROOT,env=env)
        data=("\n".join(seq)+"\n").encode()
        a,b=[run(str(e),input=data,stdout=subprocess.PIPE).stdout.decode().splitlines() for e in (d/"cpp",d/"target/release/x11-probe")]
        assert len(a)==len(b)==len(seq)
        for i,(x,y) in enumerate(zip(a,b)):
            if x!=y:raise AssertionError((i,seq[max(0,i-3):i+1],x,y))
        records=collections.Counter(r.split()[0] for row in a[1:] for r in row.split("|") if r)
        print(json.dumps({"pinned_cpp":PIN,"abi_linux_lp64_fields":len(a[0].split()),"commands":len(seq)-1,"command_counts":dict(counts),"matched_action_and_state_records":sum(records.values()),"record_counts":dict(records),"native_x11_connection":False},indent=2))
if __name__=="__main__":main()
