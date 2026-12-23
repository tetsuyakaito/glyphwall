#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import collections, itertools, json, random, subprocess
from pathlib import Path
p=Path(__file__).resolve().parent.parent
rng=random.Random(8318)
cases=[]
def ask(kind,**fields): cases.append(dict(kind=kind,**fields))
def packet(*args): return dict(version=1,args=args)
payloads=[None,packet("status"),packet("status","--json"),packet("stop"),packet("pause"),packet("resume"),
          packet("toggle"),packet("adjust","--fps","16"),packet("set","/tmp/魚.png"),packet("not-a-command"),
          packet("capture","/tmp/a.png"),packet("daemon"),{"version":2,"args":["stop"]},{"version":1},
          {"transport_error":"Control request timed out"},{"transport_error":"Empty or oversized control packet"}]
for scenario in itertools.product([False,True],[0,1,4],[0,2],[0,1,2,5,8]):
    already,tick,dispatch,signal=scenario
    ask("loop",already_quit=already,stop_tick=tick or 6,stop_dispatch=dispatch,signal_check=signal,
        inputs=[packet("set","/tmp/魚.png"),None,packet("status"),packet("stop")])
for p1 in payloads:
    ask("loop",stop_tick=4,inputs=[p1,packet("status"),packet("stop")])
for _ in range(1000):
    ask("loop",stop_tick=rng.randrange(1,9),stop_dispatch=rng.randrange(0,8),
        signal_check=rng.randrange(0,16),inputs=rng.choices(payloads,k=7))

for _ in range(1300):
    def screen():
        out=dict(w=rng.randrange(4000),h=rng.randrange(4000),fps=rng.choice([0,1,59.94,240]),
                 frames=rng.randrange(2**33),late=rng.randrange(2**17),present=rng.choice([0,0.25,12.2]),
                 position=rng.choice([0,4.25,19.312433]))
        if rng.random()>.3:
            out["playback"]=dict(source=rng.choice(["/тест","/tmp/example","/α/β"]),id=rng.randrange(2**35),
                                settings={"fps":rng.choice([20,60]),"cols":rng.choice([90,250])})
            if rng.random()>.2:out["playback"]["still"]=rng.choice([False,True])
        if rng.random()>.3:
            out["stage"]=dict(a=rng.randrange(0,1025),b=rng.randrange(0,1025),
                             mix=rng.choice([0,1,0.5,rng.random()]),phase=rng.choice(["fall","done","live"]),
                             t=rng.choice([0.0,1.5,2.799999,2.8]))
        if rng.random()>.45:out["picture"]=rng.choice([0.0,0.5,4.92])
        return out
    names=["HDMI-A-1","DP-2","eDP-1","α-output","日本"]
    ask("status",backend=rng.choice(["wayland","x11","mock"]),gpu="llvmpipe",paused=rng.choice([False,True]),
        manual=rng.choice([False,True]),reason=rng.choice(["","Manual pause"]),unloaded=rng.choice([False,True]),
        fps_cap=rng.randrange(241),pending="/tmp/魚.png" if rng.random()>.5 else "",request=rng.randrange(2**35),
        error=rng.choice(["","Fixture error"]),folder=rng.choice(["","/tmp/gallery"]),
        count=rng.randrange(8),index=rng.randrange(8),active=rng.choice([False,True]),playlist_output=rng.choice(names),
        minutes=rng.randrange(525601),screens={name:screen() for name in rng.sample(names,rng.randrange(len(names)+1))})

for name,args in itertools.product(["valid","auto","array","unknown","limit","missing"],
                                    [[],["--fps","77"],["--cols","auto"],["--transition","none"],
                                     ["--backend","x11"],["--fps","foo"],["--mono","--no-spaces"]]):
    ask("config",file=str(p/"target"/"config-test"/f"{name}.json"),args=["daemon"]+args)

lines="".join(json.dumps(x,ensure_ascii=False,separators=(",",":"))+"\n" for x in cases)
def run(exe):
    return [json.loads(line) for line in subprocess.run([exe],input=lines,encoding="utf-8",capture_output=True,check=True).stdout.splitlines()]
a,b=run(p/"target"/"daemon-oracle"/"oracle"),run(p/"target"/"debug"/"examples"/"probe")
assert len(a)==len(b)==len(cases),(len(a),len(b),len(cases))
mismatch=[(i,x,y) for i,(x,y) in enumerate(zip(a,b)) if x!=y]
for n,x,y in mismatch[:8]:
    print(json.dumps(cases[n],ensure_ascii=False), "C++",x,"Rust",y)
assert not mismatch,f"{len(mismatch)} mismatches"
print(f"{len(cases)} comparisons matched: "+", ".join(f"{k}={v}" for k,v in collections.Counter(x["kind"] for x in cases).items()))
