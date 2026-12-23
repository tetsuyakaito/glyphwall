#!/usr/bin/env python3
"""Build from an unchanged, pinned Git checkout. No live sockets or named pipes."""
import hashlib,itertools,json,os,pathlib,random,subprocess,sys,tempfile
from collections import Counter
ROOT=pathlib.Path(__file__).resolve().parents[1]
REF=pathlib.Path(sys.argv[1]).resolve()
NLOH=pathlib.Path(sys.argv[2]).resolve()
PIN="0f116dcf5f874911bbeea8f7b94891472deda453"
sha=subprocess.check_output(["git","-C",REF,"rev-parse","HEAD"],text=True).strip()
assert sha==PIN,sha
for file in ["control/socket.cpp","control/windows.cpp","control/options.cpp","include/glyphfall/control.hpp","include/glyphfall/core.hpp","include/glyphfall/app.hpp"]:
    assert (REF/file).read_bytes()==subprocess.check_output(["git","-C",REF,"show",f"{PIN}:{file}"]),file
build=pathlib.Path(tempfile.mkdtemp(prefix="glyphfall-wire-oracle-"))
win=(REF/"control/windows.cpp").read_text()
(build/"win-codec.inc").write_text(win[win.index("Json receive(HANDLE"):win.index("} // namespace", win.index("Json receive(HANDLE"))])
exe=build/"oracle"
subprocess.run(["c++","-std=c++20","-O2","-I"+str(REF/"include"),"-I"+str(build),"-I"+str(NLOH),str(ROOT/"tests/oracle.cpp"),str(REF/"control/socket.cpp"),str(REF/"control/options.cpp"),"-Wl,--wrap=recv","-Wl,--wrap=send","-o",exe],check=True)
subprocess.run(["cargo","build","--offline","--locked","--bin","wire_probe"],cwd=ROOT,check=True)
rust=ROOT/"target/debug/wire_probe"
def dump(x): return json.dumps(x,ensure_ascii=False,sort_keys=True,separators=(",",":"))
cases=[]
def add(op,group,**params):
    for t in ("linux","win"): cases.append((group,dict(op=op,t=t,**params)))
words=['','a','hello world','quote"','a\\b','壁紙🚀','\n\t\b\r\f',"\0", ''.join(map(chr,range(32))),'/a/../b','--cols','\\/"', 'é', 'e\u0301']
for a,b in itertools.product(words,repeat=2):
    add("request","request escaping",args=["set",a,b])
    add("error","error escaping",s=a+b)
for n in range(65500,65541):
    add("request","request size",args=["x"*n])
    add("error","error size",s="x"*n)
    add("reply","reply size",s=dump({"ok":"x"*n}))
for n in range(65530,65539): add("decode","receive size",s=' '*(n-2)+'{}')
for obj in [None,True,False,0,1,-1,1.5,"abc",[],[1,2],{},{"ok":True},{"outputs":[{"cols":80}],"paused":False}]:
    add("decode","message shapes",s=dump(obj))
    add("decode","BOM",s='\ufeff'+dump(obj))
    add("decode","C++ NUL handling",s=dump(obj)+'\0unused')
    add("unwrap","protocol validation",s=dump(obj))
for ver,args in itertools.product([1,1.0,False,True,"1",2,None,-1,[],{}],[["status"],["status","--json"],["daemon"],["capture"],True,1,None,{},[1],[False],["status",None]]):
    add("unwrap","version/argument shape",s=dump(dict(version=ver,args=args)))
for obj in [{"version":1},{"version":1,"args":["pause"],"extra":3},{"version":1,"args":["set","/a b/壁.png","--replay","--seed","42"]}]:
    add("unwrap","argument extraction",s=dump(obj))
for d in range(1,22):
    for leaf in ('{}','[]','23','"a[{]{}\\"x"'):
        for head,end in (('{"a":','}'),('[',']')):
            s=head*d+leaf+end*d
            add("decode","depth",s=s)
            add("decode","depth, repeated key",s='{"a":'+s+',"a":1}')
for s in (""," ","{","[","1 2",'"unclosed','[1,]',"not json", '{"a":}', '{"x":"\0"}',"{]"):
    add("decode","malformed (accept/reject)",s=s)
def invoke(ex):
    payload=''.join(dump(i)+'\n' for _,i in cases)
    r=subprocess.run([str(ex)],input=payload,text=True,capture_output=True,check=True)
    return [json.loads(x) for x in r.stdout.splitlines()]
a,b=invoke(exe),invoke(rust)
assert len(a)==len(b)==len(cases),(len(a),len(b),len(cases))
counts=Counter(); different=[]
for (group,c),left,right in zip(cases,a,b):
    if group=="malformed (accept/reject)": ok=left.keys()==right.keys()
    else: ok=left==right
    counts[group]+=1
    if not ok: different.append((group,str(c)[:160],str(left)[:160],str(right)[:160]))
print("C++ reference:",sha)
print("Input fixture SHA-256:",hashlib.sha256(''.join(dump(i)+'\n' for _,i in cases).encode()).hexdigest())
for group,n in counts.items():print(f"{group}: {n}")
print(f"Matched {len(cases)-len(different)}/{len(cases)} comparisons")
for x in different[:20]: print("Mismatch:",*x,sep="\n  ")
sys.exit(1 if different else 0)
