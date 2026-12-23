#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare the non-I/O preview decisions to expressions extracted from pinned C++."""
import hashlib, itertools, math, os, pathlib, random, re, struct, subprocess, sys, tempfile
here=pathlib.Path(__file__).resolve().parents[1]
repo=pathlib.Path(sys.argv[1]).resolve()
binary=pathlib.Path(sys.argv[2]).resolve()
baseline="0f116dcf5f874911bbeea8f7b94891472deda453"
assert subprocess.check_output(["git","-C",repo,"rev-parse","HEAD"],text=True).strip()==baseline
data=(repo/"gui/Preview.cpp").read_bytes()
assert hashlib.sha256(data).hexdigest()=="8f113945cc1698548f03a1e40636e9d0c8ec9e43c1aadc38471cd8ab58546009"
src=data.decode()
def extract(pattern):
    return re.search(pattern,src,re.DOTALL).group(1)
expr={}
expr["SIZE"]=extract(r'auto \[w, h\] = r.size;\s*if \((.*?)\)\s*throw')
expr["TRANS"]=extract(r'const double transition = ([^;]+);')
expr["END"]=extract(r'const double end = ([^;]+);')
expr["INTERVAL"]=extract(r'const double interval = ([^;]+);')
expr["PROGRESS"]=extract(r'double progress = ([^;]+);')
expr["DONE"]=extract(r'if \((elapsed >= end)\)')
expr["SEEK"]=extract(r'gf::Picture outgoing.*?if \((.*?)\)\s*return')
expr["ACCEPT"]=extract(r'if \(pic && \((.*?)\)\)\s*return pic;')
expr["DEADLINE"]=extract(r'start \+ Seconds\((std::min\(end, elapsed \+ interval\))\)')
expr["AFTER"]=extract(r'elapsed = (std::min\(end, Seconds\(Clock::now\(\) - start\)\.count\(\)\));').replace("Seconds(Clock::now() - start).count()", "actual")
expr["NOTE"]=extract(r'(if \(transition > 0\) \{\s*previous = outgoing\(r, job\);\s*note = [^;]+;\s*\})').replace("previous = outgoing(r, job);","")
proc=r'''
#include <algorithm>
#include <bit>
#include <cmath>
#include <cstdint>
#include <iomanip>
#include <iostream>
#include <string>
namespace gf { enum class Effect {None, Fall}; }
#define QStringLiteral(x) std::string(x)
struct Media { bool isStill; bool still() const {return isStill;} };
int main() {
 int w,h,none,ms,still,fps,previous,empty;
 uint64_t oldbits,ptsbits,durbits,elapsedbits,actualbits;
 while(std::cin>>std::dec>>w>>h>>none>>ms>>still>>fps>>previous>>empty>>std::hex>>oldbits>>ptsbits>>durbits>>elapsedbits>>actualbits) {
    const double oldTime=std::bit_cast<double>(oldbits),pts=std::bit_cast<double>(ptsbits),dur=std::bit_cast<double>(durbits),elapsed=std::bit_cast<double>(elapsedbits),actual=std::bit_cast<double>(actualbits);
    struct {std::string outgoing;double oldTime;} r{empty ? "" : "source", oldTime};
    struct {gf::Effect effect;int durationMs,fps;} s{none ? gf::Effect::None : gf::Effect::Fall,ms,fps};
    struct Frame {double pts,duration;} frame{pts,dur}; auto *pic=&frame;
    Media incoming{bool(still)},stream{bool(still)};
    const double transition=@TRANS@,end=@END@,interval=@INTERVAL@,progress=@PROGRESS@,deadline=@DEADLINE@,after=@AFTER@;
    std::string note; @NOTE@
    std::cout<<std::dec<<!(@SIZE@)<<' '<<!(@SEEK@)<<' '<<(@ACCEPT@)<<' '<<(@DONE@)<<' '<<(note=="Approx. outgoing"?1:note=="Neutral background"?2:0);
    for(double x:{transition,end,interval,progress,deadline,after})
      std::cout<<' '<<std::hex<<std::setw(16)<<std::setfill('0')<<std::bit_cast<uint64_t>(x);
    std::cout<<'\n';
 }
}
'''
for name,value in expr.items(): proc=proc.replace("@"+name+"@",value)
assert "@" not in proc
def bits(x): return struct.pack(">d",x).hex()
cases=[]
def add(w,h,none,ms,still,fps,previous,empty,old,pts,dur,elapsed,actual):
    cases.append(" ".join(map(str,(w,h,int(none),ms,int(still),fps,int(previous),int(empty),*map(bits,(old,pts,dur,elapsed,actual))))))
dims=(-2**31,-1,0,1,2,2047,2048,2049,4095,4096,4097,8191,8192,8193,2**31-1)
for w,h in itertools.product(dims,repeat=2): add(w,h,0,5000,0,30,1,0,0,0,1,0,1)
durations=(0,1,499,800,1200,2800,5000,60000)
for none,ms,still,fps in itertools.product((0,1),durations,(0,1),(-1,0,1,2,5,30,59,60,61,240)):
    end=(0 if none else ms/1000)+(0 if still else 3)
    for elapsed in (0.,end/2,math.nextafter(float(end),-math.inf),end,math.nextafter(float(end),math.inf)):
        add(640,360,none,ms,still,fps,1,0,0,0,1,elapsed,elapsed+0.75)
for old,pts,dur in itertools.product((-math.inf,-1.,-0.,0.,1e-8,1.,1.4,math.inf,math.nan),(-1.,0.,1.,1.4),(0.,1e-8,1/30,1.,math.inf)):
    for still,empty in itertools.product((0,1),repeat=2): add(640,360,0,5000,still,5,0,empty,old,pts,dur,0.,1.)
rng=random.Random(20261223)
for _ in range(10000):
    pts=rng.randrange(1000)/30; dur=rng.choice((.01,1/30,.5,2))
    old=rng.choice([pts-1e-8,pts,pts+dur-1e-8,math.nextafter(pts+dur-1e-8,-math.inf),math.nextafter(pts+dur-1e-8,math.inf),rng.random()*50])
    elapsed=rng.random()*63
    add(rng.randrange(1,8194),rng.randrange(1,8194),rng.randrange(2),rng.randrange(60001),rng.randrange(2),rng.randrange(1,241),rng.randrange(2),rng.randrange(2),old,pts,dur,elapsed,elapsed+rng.random()*2)
payload="\n".join(cases)+"\n"
with tempfile.TemporaryDirectory() as tmp:
    d=pathlib.Path(tmp); (d/"oracle.cpp").write_text(proc)
    subprocess.run([os.environ.get("CXX","c++"),"-std=c++20","-O2",d/"oracle.cpp","-o",d/"oracle"],check=True)
    def run(exe): return subprocess.run([exe],input=payload,text=True,capture_output=True,check=True).stdout.splitlines()
    expected,actual=run(d/"oracle"),run(binary)
    assert len(expected)==len(actual)==len(cases)
    for i,(a,b) in enumerate(zip(expected,actual)):
        if a!=b: raise AssertionError((i,cases[i],a,b))
print(f"PASS: {len(cases)} preview decisions, {len(cases)*11} checked fields (6 float64 bit patterns and 5 decisions per input).")
