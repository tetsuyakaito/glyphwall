#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import hashlib,json,os,random,subprocess,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
PIN="0f116dcf5f874911bbeea8f7b94891472deda453"
ref=Path(sys.argv[1]).resolve()
assert subprocess.check_output(["git","-C",ref,"rev-parse","HEAD"],text=True).strip()==PIN
source=subprocess.check_output(["git","-C",ref,"show",PIN+":src/daemon.cpp"],text=True)
helpers=source[source.index("double seconds(Time"):source.index("void writeState")]
elapsed=source[source.index("                auto elapsed ="):source.index("                auto frame = paused",source.index("                auto elapsed ="))]
period=source[source.index("                double hz ="):source.index("                if (update) {")]
advance=source[source.index("                if (s.dirty)\n                    s.due = stamp;"):source.index("                s.dirty = false;",source.index("                if (s.dirty)\n                    s.due = stamp;"))]
animation=source[source.index("                    auto animationTime ="):source.index("                    display.submit(",source.index("                    auto animationTime ="))]
delay=source[source.index("                delay = std::min(delay, std::max(0, int(std::ceil(seconds(now(), s.due)"):source.index("\n        }\n        return delay;",source.index("                delay = std::min(delay, std::max(0, int(std::ceil(seconds(now(), s.due)"))]
src="""
#include <iostream>
#include <cmath>
#include <chrono>
#include <bit>
#include <cstdint>
#include <algorithm>
using Clock=std::chrono::steady_clock;
using Time=Clock::time_point;
"""+helpers+"""
enum class Effect{None, Fall};
struct {Time origin;struct{int fps;}settings;} play;
struct {struct {Effect effect;}settings;void draw(int,double t){a=t;}double a;}scene;
struct {bool dirty;Time transitionOrigin,due;int late=0;} s;
struct {double rate;double fps()const{return rate;}} stream;
struct {int fpsCap;} decision;
int main(){
 int dirty,done,e,delay;int64_t clock,p,o,d,post;int frame=0;
 while(std::cin>>dirty>>done>>e>>clock>>p>>o>>d>>play.settings.fps>>decision.fpsCap>>stream.rate>>delay>>post){
    Time stamp{Clock::duration(clock)};
    auto now=[post](){return Time{Clock::duration(post)};};
    play.origin=Time{Clock::duration(p)};scene.settings.effect=e?Effect::Fall:Effect::None;
    s.dirty=dirty;s.transitionOrigin=Time{Clock::duration(o)};s.due=Time{Clock::duration(d)};s.late=0;
"""+elapsed+period+animation+advance+delay+"""
    std::cout<<std::bit_cast<uint64_t>(elapsed)<<' '<<std::bit_cast<uint64_t>(scene.a)<<' '
      <<std::bit_cast<uint64_t>(period)<<' '<<skipped<<' '<<s.due.time_since_epoch().count()<<' '<<delay<<'\\n';
 }
}
"""
rng=random.Random(421)
pairs=[]
def row(dirty,done,transition,clock,p,o,d,hz,cap,media,delay,post_cost):
    pairs.append((dirty,done,transition,clock,p,o,d,hz,cap,media,delay,clock+post_cost))
clock=20_000_000_000
for dirty in range(2):
 for done in range(2):
  for trans in range(2):
   for age in [-1,0,1,1_999_999,2_000_000,2_000_001,1_000_000_000]:
    for ma in [0,1,12,24000/1001,60,120]:
     for cap in [0,5,17,240]:
      for post in (0,15_000_000,17_000_000):
       row(dirty,done,trans,clock,clock-age,clock-age,clock-age,60,cap,ma,1000,post)
for _ in range(21900):
 clock=rng.randrange(1,10**13)
 p=clock-rng.randrange(-2_000_000,9_000_000_000)
 o=clock-rng.randrange(-2_000_000,9_000_000_000)
 d=clock-rng.randrange(-2_000_000,9_000_000_000)
 row(rng.randrange(2),rng.randrange(2),rng.randrange(2),clock,p,o,d,rng.randrange(1,241),
     rng.randint(0,240),rng.choice([0.,0.25,24000/1001,48.,120.,240.]),rng.choice([4,16,1000]),rng.choice([0,1,5_000_000,15_000_000,17_000_000,20_000_001,100_000_000]))
payload=("".join(" ".join(map(str,r))+"\n" for r in pairs)).encode()
with tempfile.TemporaryDirectory() as d:
 t=Path(d)
 (t/"cpp.cpp").write_text(src)
 subprocess.run([os.environ.get("CXX","c++"),"-O2","-std=c++20",t/"cpp.cpp","-o",t/"oracle"],check=True)
 subprocess.run(["cargo","build","--offline","--locked","--release","--manifest-path",ROOT/"Cargo.toml","--example","cadence"],check=True)
 rust_payload=("".join(" ".join([*("true" if n else "false" for n in r[:3]),*map(str,r[3:])])+"\n" for r in pairs)).encode()
 orig=subprocess.check_output([t/"oracle"],input=payload)
 rust=subprocess.check_output([ROOT/"target/release/examples/cadence"],input=rust_payload)
 if orig!=rust:
   for r,(a,b) in zip(pairs,zip(orig.splitlines(),rust.splitlines())):
    if a!=b:raise ValueError((r,a,b))
   raise ValueError("output length")
 assert len(orig.splitlines())==len(pairs)
 print(json.dumps(dict(cases=len(pairs),fields_per_case=6, post_present_clock=True,oracle_fragments_sha256=hashlib.sha256((helpers+elapsed+period+advance+animation+delay).encode()).hexdigest(),
    output_sha256=hashlib.sha256(orig).hexdigest(),pinned=PIN),indent=2))
