#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import argparse,hashlib,json,os,random,subprocess,tempfile
from pathlib import Path
p=argparse.ArgumentParser()
p.add_argument('reference',type=Path)
p.add_argument('--target-dir',type=Path)
a=p.parse_args()
pin='0f116dcf5f874911bbeea8f7b94891472deda453'
assert subprocess.check_output(['git','-C',a.reference,'rev-parse','HEAD'],text=True).strip()==pin
cpp=subprocess.check_output(['git','-C',a.reference,'show',f'{pin}:src/daemon.cpp'],text=True)
helper=cpp[cpp.index('double seconds(Time'):cpp.index('Time after(')]
body=cpp[cpp.index('    void armRotation()'):cpp.index('    Time now() const')]
shift=cpp[cpp.index('            if (rotateAt != Time{})'):cpp.index('            std::set<Playback*> changed;')]
i=cpp.index('            delay =\n                std::min(delay, int(std::clamp(std::ceil(seconds(now(), rotateAt)')
delay=cpp[i:cpp.index('        auto stamp = now();',i)]
oracle=r'''
#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <iostream>
#include <memory>
#include <vector>
using Clock=std::chrono::steady_clock;
using Time=Clock::time_point;
'''+helper+r'''
class Engine {
public:
    Time value{},rotateAt{};
    std::unique_ptr<int> retry;
    size_t failedSteps=0;
    struct{int minutes;std::vector<int> files;}playlist;
    Time now()const{return value;}
'''+body+r'''
    void shift(int64_t n) {
        auto delta=Clock::duration(n);
'''+shift+r'''
    }
    int delay_for(int delay) const {
'''+delay+r'''
        return delay;
    }
};
int main(){
    Engine e;
    int op,minutes,bound;
    int64_t now,delta;
    size_t n;
    while(std::cin>>op>>minutes>>now>>n>>delta>>bound){
        e.playlist.minutes=minutes;e.value=Time(Clock::duration(now));e.playlist.files.resize(n);
        e.retry=std::make_unique<int>(0);
        if(op==0)e.armRotation();
        if(op==1)e.skipBroken();
        if(op==2)e.shift(delta);
        std::cout<<e.rotateAt.time_since_epoch().count()<<' '<<e.failedSteps<<' '<<!e.retry<<' '<<e.delay_for(bound)<<'\n';
    }
}
'''
root=Path(__file__).resolve().parents[1]
target=a.target_dir.resolve() if a.target_dir else root/'target'
rng=random.Random(420)
cases=[]
for n in (0,1,2,3,7,32):
 for minutes in (0,1,525600):
  tick=1_333_333_333
  cases.append((0,minutes,tick,n,0,1000))
  cases.extend((1,minutes,tick+i*1_000_000_000,n,0,1000) for i in range(n+4))
  cases.extend((2,minutes,tick,n,offset,1000) for offset in [0,16_000_001,50_000_000_000])
  if minutes:
   cases.append((0,minutes,tick,n,0,1000))
   for m in range(1000):
    now=tick+minutes*60_000_000_000-m*1_000_000
    cases.extend((3,minutes,now+offset,n,0,1000) for offset in [-1,0,1])
for _ in range(18000):
 cases.append((rng.randrange(4),rng.choice([0,1,2,5,60,525600]),rng.randrange(4*10**12),
  rng.randrange(8),rng.randrange(4*10**10),rng.choice([4,17,1000])))
payload=''.join(' '.join(map(str,row))+'\n' for row in cases).encode()
with tempfile.TemporaryDirectory() as t:
 t=Path(t)
 (t/'oracle.cpp').write_text(oracle)
 subprocess.run([os.environ.get('CXX','c++'),'-std=c++20','-O2',t/'oracle.cpp','-o',t/'oracle'],check=True)
 subprocess.run(['cargo','build','--offline','--locked','--release','--manifest-path',root/'Cargo.toml',
  '--example','rotation','--target-dir',target],check=True)
 cpp_out=subprocess.check_output([t/'oracle'],input=payload)
 rust_out=subprocess.check_output([target/'release/examples/rotation'],input=payload)
 if cpp_out!=rust_out:
  for row,l,r in zip(cases,cpp_out.splitlines(),rust_out.splitlines()):
   if l!=r: raise ValueError((row,l,r))
  raise ValueError("output length")
 assert len(cpp_out.splitlines())==len(cases)
 print(json.dumps(dict(pinned=pin,cases=len(cases),fields_per_case=4,
    original_fragments_sha256=hashlib.sha256((helper+body+shift+delay).encode()).hexdigest(),
    results_sha256=hashlib.sha256(cpp_out).hexdigest()),indent=2))
