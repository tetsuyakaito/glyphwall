#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Real Linux CLI capture differential. Both paths decode through FFmpeg and render through EGL."""
import csv,hashlib,json,os,shlex,subprocess,tempfile
from pathlib import Path
import argparse
parser=argparse.ArgumentParser()
parser.add_argument("reference",type=Path)
parser.add_argument("--cflags",help="override the installed oracle SDK's pkg-config --cflags")
parser.add_argument("--libs",help="override the installed oracle SDK's pkg-config --libs")
parser.add_argument("--out",type=Path)
parser.add_argument("--cpp",type=Path)
parser.add_argument("--rust",type=Path)
args=parser.parse_args()
if not __debug__:
    parser.error("run without Python -O so the parity assertions are enabled")
here=Path(__file__).resolve().parent
native=here.parent/"native"
reference=args.reference.resolve()
pin="0f116dcf5f874911bbeea8f7b94891472deda453"
assert subprocess.check_output(["git","-C",reference,"rev-parse","HEAD"],text=True).strip()==pin
assert not subprocess.check_output(["git","-C",reference,"status","--porcelain","--untracked-files=no"],text=True).strip()
env=os.environ|{"LIBGL_ALWAYS_SOFTWARE":"1","GLYPHFALL_ROOT":str(reference),"GLYPHFALL_DUMP_GRIDS":"","LC_ALL":"C"}
for var in ("DISPLAY","WAYLAND_DISPLAY","WAYLAND_SOCKET"):
    env.pop(var,None)
oracle_packages=("epoxy","egl","gl","freetype2","libpng","libavformat","libavcodec","libavutil","libswscale")
metrics_keys={"backend","gl","gpu","samples","cpu_percent","wall_ms","max_rss_kib","over_budget","render_p50_ms","render_p95_ms","decode_p50_ms","decode_p95_ms","png"}
def command(*a,**kw):return subprocess.run(a,check=True,env=env,**kw)
def row_bytes(p):return [r for r in csv.reader(p.read_text().splitlines())]
def oracle_flags(option,override):
    if override is not None:
        return shlex.split(override)
    try:
        found=command("pkg-config",option,*oracle_packages,capture_output=True,text=True)
    except (OSError,subprocess.CalledProcessError) as exc:
        diagnostic=getattr(exc,"stderr",None) or str(exc)
        parser.error(f"could not find the C++ oracle SDK ({option}): {diagnostic.strip()}; "
                     "install the listed development libraries or provide --cflags and --libs")
    return shlex.split(found.stdout)
with tempfile.TemporaryDirectory(prefix="glyphwall-native-capture-diff-") as d:
    d=Path(d)
    for key,subdir in (("XDG_CACHE_HOME","cache"),("XDG_CONFIG_HOME","config"),
                       ("XDG_STATE_HOME","state"),("XDG_RUNTIME_DIR","runtime")):
        target=d/subdir
        target.mkdir(mode=0o700)
        env[key]=str(target)
    cpp=args.cpp.resolve() if args.cpp else d/"cpp"
    rust=args.rust.resolve() if args.rust else d/"target/release/glyphwall-capture-native"
    if not args.cpp:
        sources=["src/main.cpp","src/resources.cpp","src/capture.cpp","src/scene.cpp","control/options.cpp","render/renderer.cpp","visual/atlas.cpp","motion/motion.cpp","motion/timeline.cpp","platform/egl.cpp","media/media.cpp"]
        command("g++","-std=c++20","-O1",'-DGF_VERSION="1.0.3"','-DGF_ROOT="/irrelevant"',"-I"+str(reference/"include"),
            *oracle_flags("--cflags",args.cflags),here/"native_oracle.cpp",*(reference/s for s in sources),
            *oracle_flags("--libs",args.libs),"-pthread","-o",cpp)
    if not args.rust:
        command("cargo","build","--release","--locked","--offline","--manifest-path",native/"Cargo.toml","--target-dir",d/"target")
    media=reference/"examples/media"
    cases=[
      ("still", ["--to",str(media/"landscape.png"),"--size","160x96","--times","0,0.18,1.2,2.5,5.1"]),
      ("previous-wipe",["--from",str(media/"scarlet.png"),"--old-time","1.0","--old-mono","--old-cols","45","--to",str(media/"landscape.png"),"--size","160x96","--transition","wipe","--direction","right-to-left","--times","0,0.18,1.2,2.5,5.1"]),
      ("video-fall",["--from",str(media/"scarlet.png"),"--to",str(media/"motion.mp4"),"--size","192x108","--fit","contain","--fps","24","--times","0,0.03,0.07,0.18,1.01,2.0,4.99,5.05,6.0"]),
      ("video-bench",["--to",str(media/"motion.mp4"),"--size","192x108","--fit","cover","--fps","60","--seconds","0.2","--bench"]),
    ]
    counts={"csv_data_rows":0,"png_bytes":0,"png_files":0,"grid_bytes":0,"grid_files":0};results=[]
    for label,av in cases:
        runs=[]
        for n,bin in enumerate([cpp,rust]):
            dest=d/f"{label}-{n}"
            result=command(bin,"capture","--dir",dest,*av,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
            m=json.loads(result.stdout)
            assert not result.stderr,(label,n,result.stderr)
            assert m==json.loads((dest/"metrics.json").read_bytes())
            assert set(m)==metrics_keys
            assert 0 <= m["over_budget"] <= m["samples"]
            for t in ["decode","render"]:
                assert 0<=m[t+"_p50_ms"]<=m[t+"_p95_ms"],(label,n,m)
            runs.append((dest,m))
        p1,m1=runs[0];p2,m2=runs[1]
        for k in ["backend","gpu","gl","samples","png"]:
            assert m1[k]==m2[k],(label,k,m1[k],m2[k])
        csv1,csv2=row_bytes(p1/"frames.csv"),row_bytes(p2/"frames.csv")
        assert len(csv1)==len(csv2)==1+m1["samples"],(label,len(csv1),len(csv2),m1["samples"])
        assert [r[:7] for r in csv1]==[r[:7] for r in csv2],(label,"csv deterministic fields",csv1,csv2)
        counts["csv_data_rows"]+=m1["samples"]
        n1={p.name for p in p1.iterdir()};n2={p.name for p in p2.iterdir()}
        assert n1==n2,(label,n1,n2)
        assert len([s for s in n1 if s.endswith(".png")])==(m1["samples"] if m1["png"] else 0)
        sha=hashlib.sha256()
        for filename in sorted(n1):
            for kind in ["png","grid"]:
                if filename.endswith("."+kind):
                    a=(p1/filename).read_bytes(); b=(p2/filename).read_bytes()
                    assert a==b,(label,filename,len(a),len(b))
                    sha.update(a)
                    counts[kind+"_bytes"]+=len(a);counts[kind+"_files"]+=1
        results.append({"case":label,"samples":m1["samples"],"graphics":m1["gpu"],"image_grid_transcript_sha256":sha.hexdigest()})
    data=json.dumps({"baseline":pin,"cases":results,"matches":counts,"timing_metrics":"Schema/range checks only; timing and RSS are not deterministic."},indent=2)
    print(data)
    if args.out:args.out.write_text(data+"\n")
