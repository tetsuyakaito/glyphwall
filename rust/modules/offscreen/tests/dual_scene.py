#!/usr/bin/env python3
from pathlib import Path
import argparse,subprocess,json,hashlib,os
rust_root=Path(__file__).resolve().parents[1]
parser=argparse.ArgumentParser(description="Compare two concurrent scenes against the pinned C++ oracle")
parser.add_argument("reference", type=Path)
parser.add_argument("cpp_probe", type=Path)
parser.add_argument("rust_probe", type=Path)
parser.add_argument("output", type=Path)
args=parser.parse_args()
pinned=args.reference.resolve(strict=True)
assert subprocess.check_output(["git","-C",str(pinned),"rev-parse","HEAD"],text=True).strip()=="0f116dcf5f874911bbeea8f7b94891472deda453"
assert not subprocess.check_output(["git","-C",str(pinned),"status","--porcelain"])
for rel in [*(p.relative_to(pinned) for p in (pinned/"shaders").rglob("*") if p.is_file()), Path("fonts/mono.ttf")]:
    assert (pinned/rel).read_bytes()==(rust_root/rel).read_bytes(),rel
records=args.output.resolve()
records.mkdir(parents=True,exist_ok=False)
commands=[]; draws=[]
def c(*args): commands.append(' '.join(map(str,args)))
def d(output,pic,t): c('O',output); c('D',pic,t);draws.append((output,pic,t))
for p in [(0,83,47,1,1,9,0),(1,47,77,1,1,43,1),(2,83,47,1,1,9,2),(3,79,63,4,3,97,3),(4,256,160,1,1,24,4)]:
 c('P',*p)
c('S',0,256,160);c('H',0,0,2800,8,55,200,42,0)
c('S',1,188,106);c('H',1,1,2800,10,61,200,-7,13)
for t in [0,110000,580000,1249999,1250000,1550000,1675000,2100000,2390000,2699999,2700000,2800000]:
 d(0,0,t);d(1,1,t)
# One scene changes source and other is still drawing/refining; interrupt transition.
c('O',0);c('H',3,0,2800,10,61,200,-7,13)
d(0,3,420000);d(1,1,3000000)
c('O',0);c('H',4,1,2800,8,69,200,22,9)
for t in [0,170000,660000,1250000,2115000,2800000]:
 d(0,4,t);d(1,1,3000000+t)
# Shared source on both outputs; same-size distinct pixels, then drop one and resize other.
c('O',1);c('H',4,2,0,8,69,200,22,9)
d(1,4,0);d(0,4,3000000)
c('O',0);c('H',0,2,0,9,40,200,35,0);d(0,0,0);d(1,4,1000000)
d(0,2,3000000);d(1,4,1400000);d(0,2,3000000);d(0,3,3500000);d(1,4,1800000)
c('X',0);d(1,4,2000000)
c('S',0,160,96);c('H',1,2,0,10,30,200,42,2);d(0,1,0);d(1,4,2000000)
c('X',1);d(0,1,3000000);c('S',1,256,160);c('H',2,0,2800,8,55,200,42,0)
for t in [0,560000,1550000,2150000,2800000]:
 d(1,2,t);d(0,1,3000000+t)
data=('\n'.join(commands)+'\n').encode()
(records/'fixture.txt').write_bytes(data)
actual=args.rust_probe.resolve(strict=True)
tag="dual-output"
ref=args.cpp_probe.resolve(strict=True)
env=os.environ.copy()
env.pop('GLYPHFALL_REFINE_BLEND',None)
runs=[]; dirs=[]
for name,exe,assets in [('cpp',ref,pinned),('rust',actual,rust_root)]:
 dpath=records/(tag+'-'+name);dpath.mkdir();dirs.append(dpath)
 p=subprocess.run([exe,assets,dpath],input=data,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=env,timeout=35)
 (dpath/'stdout.txt').write_bytes(p.stdout);(dpath/'stderr.txt').write_bytes(p.stderr)
 p.check_returncode();runs.append(p.stdout)
assert runs[0]==runs[1], 'stage/driver mismatch'
assert len(runs[0].splitlines())==len(draws)+2
pixels=gridbytes=0; nonblank=0
for i,draw in enumerate(draws):
 for ext in ['rgba','grid']:
  x,y=[(dpath/f'{i}.{ext}').read_bytes() for dpath in dirs]
  assert x==y,(i,draw,ext,len(x),len(y))
  if ext=='rgba':
   pixels+=len(x)//4
   nonblank+=any(x[0::4])
  else:gridbytes+=len(x)
report=dict(tag=tag,frames=len(draws),rgba_pixels=pixels,grid_bytes=gridbytes,nonblank=nonblank,driver=runs[0].decode().splitlines()[:2],fixture_sha256=hashlib.sha256(data).hexdigest())
assert nonblank>len(draws)*.8
(records/(tag+'-compare.json')).write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
