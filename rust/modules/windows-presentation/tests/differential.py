#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import collections, hashlib, json, os, random, subprocess, sys, tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]; ref=Path(sys.argv[1]).resolve()
PIN='0f116dcf5f874911bbeea8f7b94891472deda453'
assert subprocess.check_output(['git','-C',ref,'rev-parse','HEAD'],text=True).strip()==PIN
original=subprocess.check_output(['git','-C',ref,'show',PIN+':platform/windows.cpp']).decode()
proc=original[original.index('    static LRESULT CALLBACK procedure'):original.index('    explicit Impl(')]
refresh=original[original.index('    void refresh() {'):original.index('\n};\n\nDesktop::Desktop')]
failed=original[original.index('    void failed(const char* reason) {'):original.index('    bool create() {')]
lifecycle=original[original.index('std::vector<Output> Desktop::outputs'):original.index('void Desktop::dispatch')]
delay=original[original.index('    auto remaining = '):original.index('    // The ordinary Windows wait')]
pieces=[proc,failed,refresh,lifecycle,delay]
src=''
for stage,part in zip(['head','empty','empty','mid','tail'],pieces):
 if stage!='empty':src+=(ROOT/f'tests/oracle_{stage}.inc').read_text()
 src+=part
src+=(ROOT/'tests/oracle_end.inc').read_text()
rng=random.Random(0x612DE5)
normal='''n false
o
p
u 1920 1080
a
o
u 1920 1080
p
l
r
f 125
r
f 125
t 2250000000
o
f 127
l
r
u 1920 1080
p
i
b -1920 0 0 1080
r
u 1920 1080
p
b -1920 0 0 1200
i
r
u 1920 1080
y
r
u 1920 1200
p
k
r
p
h
o'''.splitlines()
cases=[*normal]
for w in (True,False):
 for f in [31, 29, 27, 23, 15, 47, 63, 62, 127, 511, 510]:
  cases.extend(['n '+str(w).lower(),f'f {f}','a','u 1920 1080','p','o','i','h','p','k','r','y','d 0','d -1'])
cases+=['n false','f 62','a','d -1']
# Every successful attach resets the exponential backoff. This failed attach
# sequence reaches its 15 second ceiling, then shell and explicit retry wake it.
t=0
for backoff in [250,500,1000,2000,4000,8000,15000,15000,15000]:
 t+=backoff*1_000_000
 cases += [f't {t-1}','d -1','r',f't {t}','d -1','r','d -1']
cases+=['f 63','l','r','u 1920 1080','p','f 191','o','j false','i','r','u 1920 1080','p','n true',
 'a','z 768 512','p','z 0 512','o','h','a','p']
for w in [False,True]*50:
 cases.append('n '+str(w).lower())
 t=0
 for i in range(300):
   op=rng.choice('ttrrrfafouupphyiilkkjezzfbd')
   if op=='t':
      t+=rng.choice([0,1,999_999,1_000_000,120_000_000,250_000_000,2_000_000_000,16_000_000_001])
      op=f't {t}'
   elif op=='f': op=f'f {rng.choice([0,63,127,191,511,rng.randrange(512)])}'
   elif op=='u': op=f'u {rng.choice([1920,960,0,1440])} {rng.choice([1080,600,0,1200])}'
   elif op=='z': op=f'z {rng.choice([1920,960,0,1440])} {rng.choice([1080,600,0,1200])}'
   elif op=='b': op='b '+' '.join(map(str,rng.choice([(0,0,1920,1080),(-1920,0,0,1080),(0,0,0,0),(-1024,-50,416,1150)])))
   elif op=='j': op+=rng.choice([' true',' false'])
   elif op=='d': op+=f' {rng.choice([-1,0,1,17,15001,20,150])}'
   cases.append(op)
payload=('\n'.join(cases)+'\n').encode()
with tempfile.TemporaryDirectory() as d:
 t=Path(d)
 oracle=t/'oracle.cpp';oracle.write_text(src)
 subprocess.run([os.environ.get('CXX','c++'),'-std=c++20','-O2',oracle,'-o',t/'oracle'],check=True)
 subprocess.run(['cargo','build','--locked','--manifest-path',ROOT/'Cargo.toml','--bin','presentation-probe','--target-dir',t/'cargo'],check=True)
 def run(p): return subprocess.run([p],input=payload,capture_output=True,check=True).stdout
 a=run(t/'oracle');b=run(t/'cargo/debug/presentation-probe')
 if a!=b:
  for i,(expected,actual) in enumerate(zip(a.splitlines(),b.splitlines())):
   if expected!=actual: raise ValueError(dict(index=i,ops=cases[max(0,i-12):i+1],original=expected.decode(),rust=actual.decode()))
  raise ValueError('output lengths differ')
 lines=b.decode().splitlines()
 assert len(lines)==len(cases)
 errors=collections.Counter(int(row.split()[4]) for row in lines)
 assert errors.keys()==set(range(7)),errors
 print(json.dumps(dict(pinned_commit=PIN,steps=len(lines),fields_per_step=10,
   exercised_operations=dict(collections.Counter(x.split()[0] for x in cases)),
   errors=errors,oracle_sha256=hashlib.sha256(''.join(pieces).encode()).hexdigest(),
   output_sha256=hashlib.sha256(b).hexdigest(),live_windows_run=False),indent=2))
