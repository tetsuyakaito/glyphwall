#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
from pathlib import Path
import collections, json, random, subprocess, tempfile
p=Path(__file__).resolve().parent.parent
fixture=p/"target"/"fixture"
a=str(fixture/"a.png")
alias=str(fixture/"alias.png")
b=str(fixture/"魚.mp4")
dir_=str(fixture/"dir")
missing=str(fixture/"not_a_file")
rng=random.Random(731240)
pool=[["eDP-1",[1280,800]],["DP-2",[1920,1080]],["DP-9",[3840,2160]]]
def op(name,t=0,**fields):return dict(op=name,t=t*100_000_000,**fields)
def outputs(*ids,t=0):return op("outputs",t,outputs=[pool[i] for i in ids])
def cmd(*args,t=0,quiet=False):return op(args[0],t,args=args,quiet=quiet)
def prepare(t):return op("prepare",t)
def pause(action,t):return op("pause",t,command=action)
cases=[
    [cmd("set",a),outputs(0),cmd("set","relative"),cmd("set",dir_),cmd("set",missing),cmd("set",a,"--output","fake"),cmd("adjust","--fps","35"),cmd("set",a),prepare(4)],
    [outputs(0,1),cmd("set",a),prepare(5),cmd("set",alias,t=6),cmd("set",a,"--replay"),prepare(7),pause("pause",8),cmd("set",b),prepare(13),pause("resume",17)],
    [outputs(0,1),cmd("set",a),prepare(2),op("seed",10,output="eDP-1"),cmd("adjust","--fps","35","--output","eDP-1",t=22),
     cmd("adjust","--duration-ms","2000",t=25),pause("pause",33),cmd("adjust","--transition","wipe",t=39),pause("resume",78)],
    [outputs(0),cmd("set",a,quiet=True),pause("pause",6),prepare(7),pause("resume",10),
     cmd("set",b),pause("pause",13),prepare(16)],
    [outputs(0,1),cmd("set",a),prepare(3),cmd("set",b,"--output","DP-2"),outputs(0,t=8),
     prepare(9),op("cancel",10,reason="gone"),outputs(0,2,t=14),cmd("adjust","--fps","35",t=16)],
    [outputs(0,1),cmd("set",a),prepare(3),cmd("set",b),op("fixture",4,stall=True),
     prepare(5),op("fixture",7,error=True),prepare(8),cmd("adjust","--mono"),op("fixture",11,reject=1920),
     prepare(12),op("fixture",13),prepare(14)],
    [outputs(0,1),cmd("set",a),prepare(2),op("fixture",4,reject=1280),cmd("adjust","--mono",t=6),
     op("fixture",7),cmd("adjust","--mono",t=9),op("drop_scene",10,output="DP-2"),cmd("adjust","--fps","24",t=12)],
    [outputs(0,1),cmd("set",a),prepare(3),cmd("set",b),op("fixture",4,open=True),
     cmd("set",alias,"--transition","wipe"),op("fixture",6),cmd("set",a),prepare(8)],
    [outputs(0),cmd("set",a),prepare(3),op("outputs",7,outputs=[["eDP-1",[1440,900]]]),
     op("outputs",10,outputs=[["eDP-1",[1440,900]],["DP-2",[1800,1440]]]),pause("toggle",20),
     pause("toggle",25),cmd("adjust","--mono","--seed","100",t=30)],
]
# Time spent building each renderer is charged independently. Two outputs
# take 75 ms, so a request stamped before preparation visibly skips its start.
def slow(operation):return dict(operation,prepare_ns=37_500_000)
cases.extend([
    [outputs(0,1),cmd("set",a,t=1),slow(prepare(2)),
     slow(cmd("adjust","--transition","wipe",t=3)),slow(cmd("adjust","--fps","35",t=4))],
    [outputs(0,1),cmd("set",a,t=1),slow(op("tick",2)),pause("pause",3),
     cmd("set",b,t=4),slow(op("tick",5)),slow(cmd("adjust","--transition","wipe",t=6)),pause("resume",7)],
    [outputs(0,1),cmd("set",a,t=1),slow(prepare(2)),op("fixture",3,reject=1280),
     slow(cmd("adjust","--mono",t=4)),cmd("set",b,t=5),slow(op("tick",6)),
     op("fixture",7,stall=True),cmd("set",b,t=8),slow(op("tick",9)),outputs(t=10),op("fixture",11),slow(op("tick",12))],
])
def slow_geometry(t,*updated):
    return op("outputs",t,outputs=updated,scene_ns=25_000_000,prepare_ns=35_000_000,handoff_ns=15_000_000)
cases.extend([
    # Each output is sampled after allocation and stamped after its own
    # handoff. The new output shares the original media timeline.
    [outputs(0),cmd("set",b,t=1),prepare(2),
     slow_geometry(20,["eDP-1",[1440,900]],pool[1]),
     slow_geometry(23,["eDP-1",[1440,900]],pool[1]),
     pause("pause",24),slow_geometry(30,["eDP-1",[1600,900]],pool[1],pool[2]),
     pause("resume",40),slow_geometry(50,["eDP-1",[1700,1000]],pool[2])],
])
for trial in range(320):
    now=0
    ops=[]
    for _ in range(rng.randrange(14,29)):
        now+=rng.randrange(0,10); k=rng.randrange(14)
        name=rng.choice(["eDP-1","DP-2","DP-9","missing",""])
        outargs=["--output",name] if name else []
        if k < 2:
            changed=rng.sample(range(3),rng.randrange(0,4))
            ops.append(op("outputs",now,outputs=[[pool[i][0],[pool[i][1][0]+rng.choice([0,0,16]),pool[i][1][1]]] for i in changed]))
        elif k < 5:
            extra=rng.choice([[],["--replay"],["--fps","24"],["--fit","contain"],["--mono"],["--duration-ms","1900"]])
            ops.append(cmd("set",rng.choice([a,a,b,b,alias,missing,dir_, "relative"]),*(outargs+extra),t=now,quiet=rng.random()<0.2))
        elif k < 8: ops.append(prepare(now))
        elif k < 10:
            extra=rng.choice([["--fps","110"],["--transition","wipe"],["--duration-ms","2800"],["--direction","right-to-left"],["--seed","99"],["--mono"],["--color"],["--fit","contain"],["--cols","500"],["--fps","999"]])
            ops.append(cmd("adjust",*(outargs+extra),t=now))
        elif k < 11: ops.append(pause(rng.choice(["pause","resume","toggle"]),now))
        elif k < 12: ops.append(op("fixture",now,**rng.choice([{},{"stall":True},{"error":True},{"reject":1920},{"open":True}])))
        elif k < 13: ops.append(op("seed",now,output=name))
        else: ops.append(op("cancel",now,reason="Explicit cancel"))
    cases.append(ops)
folder=fixture/"folder"
one=fixture/"one"
empty=fixture/"empty"
first=str(folder/"a.png")
other=str(folder/"d.mp4")
fd=str(folder)
single=str(one)
cases.extend([
    # A delayed automatic folder switch re-arms the timer at commit. A
    # failed automatic prepare schedules its retry from failure, not entry.
    [outputs(0,1),cmd("playlist",fd,"--interval-minutes","1",t=1),slow(op("tick",2)),
     op("tick",602),op("fixture",603,reject=1280),slow(op("tick",603)),op("fixture",604),
     op("tick",613),slow(op("tick",614)),op("saved")],
    [outputs(0),cmd("playlist",fd,t=10),prepare(11),op("saved"),cmd("next",t=13),prepare(14),
     cmd("prev",t=15),prepare(16),cmd("set",first,"--interval-minutes","3",t=18),prepare(19),
     op("saved"),op("reload"),op("saved"),outputs(0,t=21),cmd("next",t=22),prepare(23),op("saved")],
    [outputs(0,1),cmd("playlist",fd,"--interval-minutes","1","--output","DP-2",t=1),prepare(2),
     op("tick",601),op("tick",602),op("tick",603),pause("pause",1001),op("tick",1900),pause("resume",2000),
     op("tick",2200),op("tick",2201),op("tick",2202),op("tick",3200),op("saved")],
    [outputs(0),cmd("playlist",single),prepare(4),cmd("next",t=5),cmd("rotation","--interval-minutes","1",t=6),
     cmd("playlist",str(empty),t=7),cmd("set",str(one/"only.png"),"--interval-minutes","1",t=8),prepare(9),op("saved")],
    [outputs(0,1),cmd("playlist",fd,t=1),cmd("next",t=2),cmd("next",t=3),cmd("prev",t=4),prepare(5),op("saved"),
     cmd("next","--output","eDP-1",t=6),prepare(7),cmd("rotation","--interval-minutes","0",t=8),cmd("set",a,t=9),
     prepare(10),cmd("next",t=11),prepare(12),op("saved")],
    [outputs(0),cmd("playlist",fd,"--interval-minutes","1"),prepare(2),op("fixture",500,error=True),
     *[op("tick",t) for t in [601,602,603,604,611,612,621,622,631,632,641,642,650,700,1242]],
     op("fixture",1300),op("tick",1400),op("saved")],
    [outputs(0),cmd("playlist",fd,"--interval-minutes","1"),prepare(2),op("fixture",500,stall=True),
     op("tick",602),pause("pause",603),pause("resume",605),op("tick",606),cmd("rotation","--interval-minutes","1",t=608),
     op("fixture",610),op("tick",1208),op("saved")],
])
# Keep the current committed playback, playlist and pending request through
# both a failed playlist command and a failed set --interval-minutes command.
loop_folder=fixture/"metadata-loop"
metadata_trial=len(cases)
cases.append([outputs(0,1),cmd("playlist",fd,"--interval-minutes","1",t=1),prepare(2),op("saved"),
              cmd("next",t=3),cmd("playlist",str(loop_folder),t=4),
              cmd("set",str(loop_folder/"valid.png"),"--interval-minutes","1",t=5),
              op("saved"),prepare(6),op("saved"),cmd("next",t=7),prepare(8),op("saved")])
for f in ["restore_missing_selected","restore_wrong_selected","restore_absent_item","restore_bad_folder"]:
    cases.append([op("restore",file=str(fixture/f"{f}.json")),outputs(0),
                  cmd("rotation","--interval-minutes","2"),op("saved")])
for _ in range(220):
    t=0
    seq=[outputs(0,1),cmd("playlist",fd,"--interval-minutes","1"),prepare(1)]
    for __ in range(rng.randrange(12,30)):
        t+=rng.choice([0,1,13,97,305,590,600,610,950])
        k=rng.randrange(16)
        if k<4:seq.append(op("tick",t))
        elif k<7:seq.append(cmd(rng.choice(["next","prev"]),*rng.choice([[],["--output","DP-2"],["--fps","90"],["--replay"]]),t=t))
        elif k<8:seq.append(cmd("playlist",rng.choice([fd,single,str(empty)]),"--interval-minutes",rng.choice(["0","1","2"]),t=t))
        elif k<10:seq.append(cmd("set",rng.choice([first,other,a,b]),*rng.choice([[],["--interval-minutes","0"],["--interval-minutes","2"]]),t=t))
        elif k<11:seq.append(cmd("rotation","--interval-minutes",rng.choice(["0","1","2"]),t=t))
        elif k<12:seq.append(pause(rng.choice(["pause","resume","toggle"]),t))
        elif k<13:seq.append(op("fixture",t,**rng.choice([{},{"stall":True},{"error":True},{"open":True}])))
        elif k<14:seq.append(op("saved"))
        elif k<15:seq.append(op("reload"))
        else:seq.append(outputs(*rng.choice([[0,1],[1],[0],[]]),t=t))
    cases.append(seq)
lines="".join(json.dumps(x,ensure_ascii=False,separators=(",",":"))+"\n" for x in cases)
def run(exe):
    with tempfile.TemporaryDirectory(prefix="playlist-proof-",dir=p/"target") as workspace:
        proc=subprocess.run([exe,workspace],input=lines,encoding="utf-8",capture_output=True)
        assert proc.returncode==0,(exe,proc.returncode,proc.stderr[-3000:])
        return list(map(json.loads,proc.stdout.splitlines()))
left,right=run(p/"target"/"engine-oracle"/"oracle"),run(p/"target"/"debug"/"examples"/"probe")
assert len(left)==len(right)==len(cases)
ops_count=0
rows_count=0
events=collections.Counter()
for trial,(x,y) in enumerate(zip(left,right)):
    assert len(x)==len(y)==len(cases[trial])
    for i,(xx,yy) in enumerate(zip(x,y)):
        ops_count+=1
        rows_count+=len(xx[2])
        events[cases[trial][i]["op"]]+=1
        if xx==yy:continue
        print("trial",trial,"step",i)
        print("steps",json.dumps(cases[trial][:i+1],ensure_ascii=False))
        print("C++",json.dumps(xx,ensure_ascii=False))
        print("Rust",json.dumps(yy,ensure_ascii=False))
        raise AssertionError("Engine state does not match C++")
# The only state change from either failed select is the reference request
# counter; no render/open/cancel reply events and no persisted selection change.
for trace in [left[metadata_trial],right[metadata_trial]]:
    prior=trace[4][1]
    for i in [5,6]:
        error,state,events_,_=trace[i]
        assert error==f"filesystem error: status: Too many levels of symbolic links [{loop_folder/'loop.jpg'}]"
        assert state["request"]==prior["request"]+(i-4)
        assert {k:v for k,v in state.items() if k!="request"}=={k:v for k,v in prior.items() if k!="request"}
        assert not events_
    assert trace[3][3]==trace[7][3]
    assert trace[8][1]["pending"] is None
    assert trace[9][3]!=trace[7][3]
print("Rejected metadata-loop playlist/set retained pending selection, renderer state and saved selection; pending next subsequently committed")
print(f"{len(cases)} sequences matched: {ops_count} post-operation state/error snapshots and {rows_count} exact renderer/media/reply trace events")
print("Fixture operations:",json.dumps(dict(events),sort_keys=True))
