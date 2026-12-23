#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Sequentially drive both native QObject implementations with the same real files/paths.
The model owns all validation, serialization and transactional writes; no sockets.
"""
import argparse,base64,collections,hashlib,json,os,pathlib,random,subprocess,tempfile
P=pathlib.Path
parser=argparse.ArgumentParser()
parser.add_argument("build",type=P);parser.add_argument("reference",type=P);parser.add_argument("--evidence",type=P)
args=parser.parse_args()
rng=random.Random(36037); commands=[]; checks={}
def cmd(op,**kv): commands.append(dict(op=op,**kv));return len(commands)-1
def raw(b):return cmd("raw",b=base64.b64encode(b).decode())
def obj(v):return raw(json.dumps(v,ensure_ascii=False,separators=(",",":")).encode())
def load(v):obj(v);return cmd("reload")
def expect(i,**values):checks.setdefault(i,{}).update(values)
rule=dict(path="C:/日本/Game.exe",enabled=True,filenameOnly=False,when=3,action=1)
def expecterr(i,err):expect(i,e0=err)
def mk_rule(**kw):return dict(rule,**kw)
expect(cmd("reload"),exists=False,s0=1,e0="")
expect(cmd("set",k="fullscreen",v=2),exists=True,s0=2,e0="")
expect(cmd("set",side=1,k="saver",v=0),e1="Performance settings changed. Reload before editing.")
expect(cmd("reload",side=1),e1="")
cmd("choose",p="日本.EXE",i=-1);cmd("choose",p="Other.exe",i=-1)
cmd("edit",i=0,k="filenameOnly",v=True);cmd("edit",i=0,k="enabled",v=False)
cmd("edit",i=0,k="when",v=0);cmd("up",i=1);cmd("choose",p="Other.exe",i=1)
cmd("edit",i=1,k="extension",v={"extra":[True,None,3.5]})
cmd("choose",i=5,p="Other.exe");cmd("remove",i=0);cmd("up",i=0);cmd("remove",i=-1)
expecterr(cmd("choose",p="https://example.invalid/a.exe",i=-1),"Select an executable (.exe).")
expecterr(cmd("choose",p="missing.exe",i=-1),"Select an executable (.exe).")
expecterr(cmd("reopen"),"");cmd("set",side=1,k="saver",v=2)
# Raw byte conflict, including semantically identical rewrites.
raw(b'{ "battery": 1 }');cmd("reload");raw(b'{"battery":1}')
expecterr(cmd("set",k="covered",v=1),"Performance settings changed. Reload before editing.")
for b in [b"",b"{",b"[]",b"null",b"true",b"42",b'"not config"',b'{"x":"\xff"}',b'{"x":"\\uD800"}',
          b'\xef\xbb\xbf{"focused":2}',b' { } \n',b'{"battery":0,"battery":2}',b'{"batteryFps":-0}',
          b'{"batteryFps":-0.0}',b'{"batteryFps":1e200}',b'{"batteryFps":1e9999}',
          b'{"battery":18446744073709551615}',b'{}\0ignored',b'{"x":'+b'['*250+b'0'+b']'*250+b'}']:
    raw(b);cmd("reload");cmd("set",k="maximized",v=1)
# Bytes must survive invalid reload and stale edit.
raw(b"{");cmd("reload");i=cmd("set",k="battery",v=1)
expect(i,file=hashlib.sha256(b"{").hexdigest(),e0="Performance settings changed. Reload before editing.")
for length in [1048575,1048576,1048577]:
    payload=b'{"extra":"'+b'x'*(length-12)+b'"}'; assert len(payload)==length
    raw(payload);cmd("reload");cmd("set",k="saver",v=0)
for k in ["focused","maximized","fullscreen","covered","battery","saver","batteryFps"]:
    for v in [None,False,True,"1",{},[],0,1,2,3,239,240,241,-1,1.0,1.5]:load({k:v})
for missing in rule:load({"rules":[{k:v for k,v in rule.items() if k!=missing}]})
for k in rule:
    for v in [None,True,False,0,1,-1,2,3,4,{},[],"","a\0b","abc"]:load({"rules":[mk_rule(**{k:v})]})
for value in [None,True,{},[1],["a"],[None],[[1]], [],[rule]*127,[rule]*128,[rule]*129]:
    load({"rules":value})
for p in ["a"*32768,"a"*32769,"é"*16384,"é"*16385]:
    load({"rules":[mk_rule(path=p)]})
# Unknown fields whose names resemble implementation-private serde tokens must
# survive reload, rule editing and reserialization, not be parsed as policy data.
load({"$serde_json::private::Number":{"$serde_json::private::RawValue":55},
      "unknown":["Ω",True,{"rules":["anything"]}],"rules":[mk_rule(extra={"$serde_json::private::RawValue":55})]})
expecterr(cmd("edit",i=0,k="when",v=1),"");expecterr(cmd("reopen"),"")
for _ in range(500):
    v=rng.choice([0,1,2,3,4,False,True,"",None,{},[]])
    k=rng.choice(["path","filenameOnly","enabled","when","action"])
    load({"rules":[mk_rule(**{k:v})],rng.choice(["batteryFps","saver","extension"]):rng.choice([0,1,2,3,4,245])})
# Repeated interleaved edits by two models with competing on-disk revisions.
load({});cmd("reload",side=1)
for _ in range(240):
    side=rng.randrange(2); idx=rng.randrange(-2,7)
    op=rng.choice(["set","up","remove","choose","edit","reload","reopen"])
    if op=="set":cmd(op,side=side,k=rng.choice(["saver","batteryFps","fullscreen","extra"]),v=rng.randrange(-1,6))
    elif op=="choose":cmd(op,side=side,i=idx,p=rng.choice(["日本.EXE","Other.exe","missing.exe"]))
    elif op=="edit":cmd(op,side=side,i=idx,k=rng.choice(["action","when","filenameOnly"]),v=rng.choice([1,2,3,True,False]))
    elif op in ["up","remove"]:cmd(op,side=side,i=idx)
    else:cmd(op,side=side)
payload="".join(json.dumps(q,ensure_ascii=False,separators=(",",":"))+"\n" for q in commands).encode()
with tempfile.TemporaryDirectory(prefix="gf-performance-") as root:
    fixture=P(root)/"model";fixture.mkdir()
    runtime=P(root)/"runtime";runtime.mkdir(mode=0o700)
    env={**os.environ,"XDG_RUNTIME_DIR":str(runtime),"XDG_CONFIG_HOME":str(P(root)/"config"),"XDG_CACHE_HOME":str(P(root)/"cache"),
         "XDG_STATE_HOME":str(P(root)/"state"),"QT_QPA_PLATFORM":"offscreen","QT_QUICK_BACKEND":"software","QT_QUICK_CONTROLS_STYLE":"Basic",
         "QT_ACCESSIBILITY":"0","QT_LINUX_ACCESSIBILITY_ALWAYS_ON":"0","QML_DISABLE_DISK_CACHE":"1","DBUS_SESSION_BUS_ADDRESS":"disabled:"}
    results=[];panel={}
    for tag in ["cpp","rust"]:
        exe=args.build.resolve()/(tag+"_model")
        r=subprocess.run([exe,fixture],input=payload,capture_output=True,env=env,timeout=150)
        if r.returncode:raise RuntimeError(r.stderr.decode(errors="replace"))
        results.append([json.loads(s) for s in r.stdout.splitlines()])
        p=subprocess.run([exe,fixture,args.reference.resolve()/"gui"/"Performance.qml"],capture_output=True,text=True,env=env,timeout=40)
        if p.returncode:raise RuntimeError(p.stdout+p.stderr)
        panel[tag]=p.stdout.strip()
    assert len(results[0])==len(results[1])==len(commands)
    for i,(a,b) in enumerate(zip(*results)):
        assert a==b,(i,commands[i]["op"],a,b)
        for k,expected in checks.get(i,{}).items():assert a[k]==expected,(i,k,a[k],expected)
    assert panel["cpp"]==panel["rust"] and panel["cpp"].startswith("PASS actual")
    summary={"operations":len(commands),"operations_by_kind":dict(collections.Counter(c["op"] for c in commands)),
             "exact_snapshots_matched":len(commands),"snapshots_with_primary_error":sum(bool(s["e0"]) for s in results[0]),
             "snapshot_fields":["existence, size and SHA-256 of actual performance.json","two model state SHA-256 hashes","two exact error strings","two signal counts"],
             "checked_anchor_fields":sum(map(len,checks.values())),"qml_panel":panel,"corpus_sha256":hashlib.sha256(payload).hexdigest(),
             "qt_platform":"offscreen, software scenegraph","path_provider":"fixture only (no daemon/IPC)"}
    pretty=json.dumps(summary,indent=2,ensure_ascii=False)
    print(pretty)
    if args.evidence:args.evidence.write_text(pretty+"\n")
