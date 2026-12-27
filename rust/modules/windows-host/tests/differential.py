#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import collections, hashlib, json, os, random, subprocess, sys, tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
REF=Path(sys.argv[1]).resolve()
PIN='0f116dcf5f874911bbeea8f7b94891472deda453'
assert subprocess.check_output(['git','-C',REF,'rev-parse','HEAD'],text=True).strip()==PIN
original=subprocess.check_output(['git','-C',REF,'show',PIN+':platform/windows.cpp']).decode()
source=original[original.index('DWORD owner(HWND'):original.index('} // namespace\n\nstruct Desktop::Impl')]
rng=random.Random(0x612AD)
def node(pid=10,parent=0,nxt=0,cls=0,layer=0,vis=1,known=1,late=0,rect=(0,0,1920,1080)):
 return [pid,parent,nxt,cls,layer,vis,known,late,*rect]
def fixture(classic=False):
 # hwnd order: Progman, DefView, WorkerW, wallpaper surface.
 return [[99,1,1,1,4,3 if classic else 1,2,3,2,3,1,1,0,0,0,1920,1080],
         [node(nxt=3 if classic else 0),node(parent=1,nxt=0 if classic else 4,cls=1,layer=0 if classic else 1),
          node(parent=0 if classic else 1,cls=2),node(pid=99,parent=3 if classic else 1,nxt=0 if classic else 3)]]
def cases():
 for classic in (False,True):
  label='classic' if classic else 'raised'
  yield label+' valid',fixture(classic)
  for j in range(4):
   for field,vs in [(0,[0,10,99,11]),(1,range(5)),(2,range(5)),(3,range(3)),(4,[0,1]),(5,[0,1]),(6,[0,1]),(7,[0,1]),(8,[-1,0,1]),(9,[-1,0,1]),(10,[1919,1920,1921]),(11,[1079,1080,1081])]:
    for v in vs:
     case=fixture(classic);case[1][j][field]=v;yield label+' perturb',case
  for bits in range(32):
   for phase in range(4):
    for flip in range(3):
     case=fixture(classic)
     for k,n in enumerate(case[1]): n[7]=int(bool(bits & (1<<k)))
     if bits & 16: case[0][1]=2
     case[0][10:13]=[phase&1,(phase>>1)&1,flip]
     yield label+' retries',case
 for n in [510,511,512,513,514]:
  case=fixture();nodes=case[1]
  for i in range(n):nodes.append(node(parent=1,nxt=len(nodes)+2))
  nodes[-1][2]=3; nodes[1][2]=5
  yield 'sibling traversal limit',case
 for num in (4094,4095,4096,4097,4098):
  case=fixture(True);nodes=case[1]
  for k in range(num-2): nodes.append(node(pid=77,nxt=len(nodes)+2))
  nodes[-1][2]=1;case[0][3]=5;yield 'top-level traversal limit',case
 for _ in range(2400):
  classic=rng.randrange(2);case=fixture(classic);args,nodes=case
  for _ in range(rng.randrange(1,9)):
   j=rng.randrange(4);k=rng.randrange(12)
   nodes[j][k]=rng.choice([0,10,99,20] if k==0 else list(range(5)) if k in (1,2) else [0,1,2] if k==3 else [0,1] if k<=7 else [-100,0,1,1920,1080,2050])
  for _ in range(rng.randrange(4)):
   k=rng.randrange(13);args[k]=rng.choice([0,10,99] if k==0 else [0,1] if k in (10,11) else [0,1,2] if k==12 else list(range(5)))
  if rng.randrange(5)==0:
   dx,dy=rng.randrange(-10000,10000),rng.randrange(-10000,10000)
   args[13:]=[args[13]+dx,args[14]+dy,args[15]+dx,args[16]+dy]
   for n in nodes: n[8:]=[n[8]+dx,n[9]+dy,n[10]+dx,n[11]+dy]
  yield 'combined mutation',case
cases=list(cases())
def serialize(case):
 h,n=case;return ' '.join(map(str,[len(n)]+h+[v for entry in n for v in entry]))+'\n'
payload=''.join(serialize(c) for _,c in cases).encode()
with tempfile.TemporaryDirectory() as tmp:
 t=Path(tmp)
 oracle=t/'oracle.cpp';oracle.write_text((ROOT/'tests/oracle_head.inc').read_text()+source+(ROOT/'tests/oracle_tail.inc').read_text())
 subprocess.run([os.environ.get('CXX','c++'),'-std=c++20','-O2',oracle,'-o',t/'oracle'],check=True)
 subprocess.run(['cargo','build','--manifest-path',ROOT/'Cargo.toml','--locked','--bin','shell-probe','--target-dir',t/'cargo'],check=True)
 def run(prog): return subprocess.run([prog],input=payload,capture_output=True,check=True).stdout
 cpp=run(t/'oracle');rust=run(t/'cargo/debug/shell-probe')
 if cpp!=rust:
  for i,(a,b) in enumerate(zip(cpp.splitlines(),rust.splitlines())):
   if a!=b: raise ValueError((i,cases[i][0],a,b))
  raise ValueError('output length differs')
 rows=[list(map(int,r.split())) for r in rust.splitlines()]
 assert len(rows)==len(cases) and all(len(row)==15 for row in rows)
 assert rows[0][5]==1 and rows[0][10:15]==[1,2,3,1,0]
 assert any(x[10:15]==[3,2,3,1,0] for x in rows)
 assert {row[-1] for row in rows}=={0,1,2}
 print(json.dumps(dict(pinned_commit=PIN,oracle_functions_sha256=hashlib.sha256(source.encode()).hexdigest(),host_graphs=len(rows),
  compared_fields_per_graph=15,output_sha256=hashlib.sha256(rust).hexdigest(),
  valid_given_hosts=sum(x[5] for x in rows),valid_discovered_hosts=sum(x[13] for x in rows),
  discovery_returned=sum(bool(x[10]) for x in rows),split_calls_histogram=dict(collections.Counter(x[-1] for x in rows)),
  suites=dict(collections.Counter(k for k,_ in cases)),native_explorer_tested=False),indent=2))
