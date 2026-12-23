#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import argparse,collections,hashlib,json,pathlib,random,shutil,subprocess,tempfile
from pathlib import Path
parser=argparse.ArgumentParser()
parser.add_argument("reference",type=Path)
parser.add_argument("--nlohmann-include",type=Path)
parser.add_argument("--out",type=Path)
args=parser.parse_args()
here=Path(__file__).resolve().parent
crate=here.parent
reference=args.reference.resolve()
pin="0f116dcf5f874911bbeea8f7b94891472deda453"
assert subprocess.check_output(["git","-C",reference,"rev-parse","HEAD"],text=True).strip()==pin
source=subprocess.check_output(["git","-C",reference,"show",f"{pin}:src/capture.cpp"],text=True)
template=(here/"oracle/reference.cpp.in").read_text()
preflight=source.split("int capture(const Options& o, const Path& root) {\n",1)[1].split("    Path dir = ",1)[0]
previous="    if (o.has(\"from\")) {"+source.split("    if (o.has(\"from\")) {",1)[1].split("    Decoder incoming",1)[0]
artifacts="        if (!o.has(\"bench\")) {"+source.split("        if (!o.has(\"bench\")) {",1)[1].split("    }\n    const double wall",1)[0]
template=template.replace("@@PREFLIGHT@@",preflight).replace("@@PREVIOUS@@",previous).replace("@@ARTIFACTS@@",artifacts)
inputs=[];counts=collections.Counter()
def add(cat,argv,**kw):inputs.append({"argv":argv,**kw});counts[cat]+=1
common=["capture","--to","日本 語.png","--dir","./new output"]
for av in [[],["capture"],["capture","--size","bad"],["capture","--to","p"],["capture","--dir","o"],common,common+["some-position"],common+["--to","extra"],common+["--fps","241"],common+["--fps","00","--size","bad"]]:
    add("preflight-order",av)
for s in ["64x64","64x256","64x257","257x64","8192x8192","8192x2048","8192x2047","2047x8192","63x64","8193x64","64x63","64x8193","1920X1080","x64","64x","64x64x64","64✕64","64 x64","064x00064","+64x64","64x-64","9223372036854775808x64"]:
    add("dimensions",common+["--size",s,"--seconds","0"])
for t in ["0","-0","-0.0","-0e5","0,","0,,",",0",",","1,0","1,0,wrong","1,1","0,1,1.001,86400","86400,86400","86400.0001","86401","-0.1","+0.5",".5","1.","1.e+1","1e-323","1e-400","5e-324","NaN","inf","1, 2","1,2 ","1\n","1e","--", "0x1p0"]:
    add("explicit-times",common+["--times",t,"--seconds","ignored"])
for seconds in ["0","5.7","1","0.1","0.24999999","0.24999995","0.25000001",".5","-.0","-0.1","3e-324","1e-999","1e999","3600.001","something"]:
    for fps in ["1","24","60","240"]:
        add("generated-times",common+["--seconds",seconds,"--fps",fps])
for fps in ["1","60","240"]:
    add("maximum-duration",common+["--seconds","3600","--fps",fps])
base=common+["--seconds","0","--transition","wipe","--direction","right-to-left","--color","--spaces","--fit","contain","--cols","8","--seed","99","--fps","45"]
for old in [[],["--old-time","invalid"],["--old-cols","invalid"],["--old-time","5.7","--old-cols","88","--old-mono"],["--old-time","-0","--old-cols","8"],["--old-time","86400","--old-cols","1024"],["--old-time","86400.1","--old-cols","1025"],["--old-time","0","--old-cols","7"],["--old-time","invalid","--old-cols","invalid"]]:
    add("ignored-previous-options",base+old)
    for fail in ["","open","decode"]:
        add("previous-order",base+["--from","./before//a.gif"]+old,fail=fail)
for index in [0,10,999999,1000000]:
    for dump in [False,True]:
        for bench in [[],["--bench"]]:
            add("artifact-names",common+["--seconds","0"]+bench,index=index,dump=dump)
rng=random.Random(1378)
for _ in range(300):
    fps=rng.randint(1,240)
    stem=common+["--fps",str(fps)]
    if rng.choice([True,False]):
        stem+=["--seconds",repr(rng.uniform(0,47))]
    else:
        values=sorted([rng.uniform(0,86400) for _ in range(rng.randint(1,25))])
        stem+=["--times",",".join(map(repr,values))]
    add("deterministic-random",stem,index=rng.randrange(0,2_000_000),dump=bool(rng.randrange(2)))
payload="".join(json.dumps(a,ensure_ascii=False)+"\n" for a in inputs).encode()
with tempfile.TemporaryDirectory(prefix="glyphwall-capture-diff-") as d:
    d=Path(d); (d/"src").mkdir()
    (d/"oracle.cpp").write_text(template)
    shutil.copyfile(here/"oracle/probe.rs",d/"src/main.rs")
    manifest='[package]\nname="glyphwall-capture-probe"\nversion="0.1.0"\nedition="2021"\n[dependencies]\n'
    for name,p in [("glyphwall-capture",crate),("glyphwall-cli",crate.parent/"cli"),("glyphwall-settings",crate.parent/"settings")]:
        manifest+=name+'={path='+json.dumps(str(p))+'}\n'
    manifest+='serde_json="1"\n';(d/"Cargo.toml").write_text(manifest)
    cmd=["g++","-std=c++20","-O2","-I"+str(reference/"include")]
    if args.nlohmann_include:cmd+=["-I"+str(args.nlohmann_include.resolve())]
    subprocess.run(cmd+[d/"oracle.cpp",reference/"control/options.cpp","-o",d/"oracle"],check=True)
    subprocess.run(["cargo","build","--offline","--manifest-path",d/"Cargo.toml","--target-dir",d/"target"],check=True)
    cpp=subprocess.check_output([d/"oracle"],input=payload).splitlines()
    rust=subprocess.check_output([d/"target/debug/glyphwall-capture-probe"],input=payload).splitlines()
    assert len(cpp)==len(rust)==len(inputs)
    issues=[]
    for idx,(a,b) in enumerate(zip(cpp,rust)):
        if json.loads(a)!=json.loads(b):issues.append(dict(case=inputs[idx],expected=a.decode()[:500],actual=b.decode()[:500]))
    receipt=dict(reference=pin,tests=len(inputs),counts=counts,mismatches=len(issues),issues=issues[:10],oracle_transcript_sha256=hashlib.sha256(b"\n".join(cpp)).hexdigest(),scope="Pure capture preflight and outgoing option order. Binary IEEE-754 times are compared individually for up to 4096 frames; larger schedules compare the sample count, first and last time bits, and a diagnostic checksum of every time bit. GPU, decoder, filesystem, CSV and benchmarks are not run.")
    s=json.dumps(receipt,indent=2,ensure_ascii=False);print(s)
    if args.out:args.out.write_text(s+"\n")
    if issues:raise SystemExit(1)
