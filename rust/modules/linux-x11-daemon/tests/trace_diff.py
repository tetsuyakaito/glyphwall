#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Byte-compare the actual Linux trace serializer and the pinned C++ trace statements.
No compositor, IPC, or display needed. Run with an unmodified original checkout.
"""
import hashlib, os, random, struct, subprocess as sp, sys, tempfile
from pathlib import Path

PIN = '0f116dcf5f874911bbeea8f7b94891472deda453'
module = Path(__file__).resolve().parents[1]
def section(text, prefix, terminator):
    assert text.count(prefix) == 1
    return prefix + text.split(prefix,1)[1].split(terminator,1)[0] + '\n}'
def main(reference):
    assert sp.check_output(['git','-C',reference,'rev-parse','HEAD'],text=True).strip()==PIN
    s = sp.check_output(['git','-C',reference,'show',PIN+':src/daemon.cpp'],text=True)
    op = section(s, 'if (auto file = std::getenv("GLYPHFALL_TRACE")) {', '\n        }')
    row = section(s,'                    if (trace.is_open()) {','\n                    }')
    cpp=r'''
#include <algorithm>
#include <bit>
#include <cstdint>
#include <cstdlib>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <string>
double seconds(int64_t a,int64_t b){return double(b-a)/1e9;}
int main(){
 std::ofstream trace; try{OPEN}catch(const std::exception& e){std::cerr<<e.what();return 1;}
 struct State{bool dirty;int64_t shown,due;double presentMs;} s{};
 struct Output{std::string name;} o;struct Play{uint64_t id;} play;
 struct Scene{struct{const char* phase;} state;} scene{{"steady"}};
 struct Pixel{double pts;} pixel;auto frame=&pixel;
 std::string hex;uint64_t elbits,ptsbits,swapbits;int64_t ns,submit_ns;int missed;
 const int64_t stamp=0,dispatch=0;const double period=1.;
 while(std::cin>>play.id>>hex>>elbits>>ptsbits>>ns>>submit_ns>>swapbits>>s.dirty>>missed){
  o.name.clear();if(hex!="-")for(size_t i=0;i<hex.size();i+=2)o.name.push_back(static_cast<char>(std::stoul(hex.substr(i,2),nullptr,16)));
  double elapsed=std::bit_cast<double>(elbits);frame->pts=std::bit_cast<double>(ptsbits);s.presentMs=std::bit_cast<double>(swapbits);
  int64_t start=submit_ns;s.shown=-ns;s.due=-int64_t(missed)*1000000000;
  ROW
 }
}
'''.replace('OPEN',op).replace('ROW',row)
    rust=r'''
#[path="TRACE"] mod trace;
use std::{io::{self,BufRead},path::Path};
fn main(){
 let p=std::env::args_os().nth(1).unwrap();let mut trace=match trace::Trace::open(Path::new(&p)){Ok(t)=>t,Err(e)=>{eprint!("{e}");std::process::exit(1)}};
 for l in io::stdin().lock().lines(){let l=l.unwrap();let w=l.split_whitespace().collect::<Vec<_>>();let h=w[1];
  let name=if h=="-"{String::new()}else{let bytes=(0..h.len()).step_by(2).map(|i|u8::from_str_radix(&h[i..i+2],16).unwrap()).collect();String::from_utf8(bytes).unwrap()};
  let real=|i:usize|f64::from_bits(w[i].parse().unwrap());let ns=|i:usize|w[i].parse::<i64>().unwrap() as f64/1e9;
  let dirty=w[7]=="1";trace.frame(trace::Frame{output:&name,id:w[0].parse().unwrap(),phase:"steady",elapsed:real(2),pts:real(3),
  interval_ms:if dirty{0.}else{1000.*ns(4)},submit_ms:1000.*ns(5),swap_ms:real(6),missed:if dirty{0}else{w[8].parse().unwrap()}});
 }
}
'''.replace('TRACE',(module/'src/trace.rs').as_posix())
    bits=lambda f:struct.unpack('>Q',struct.pack('>d',f))[0]
    rng=random.Random(46); examples=[0.,-0.,1.,-1.,10000000000.,9999999999.999,0.00009999999999999,0.00001234567890123,1.234567890123,-1.234567890123e+203,float('inf'),float('-inf')]
    nums=[bits(n) for n in examples]+[1,0x8000000000000001,0x7ff8000000000000,0xfff8000000000000]+[rng.getrandbits(64) for _ in range(1008)]
    names=['','eDP-1','left"aux','HDMI\\1','line\nbreak','tab\t夜','\x00 + 🎮','quote" and slash\\','\\\\']
    values=[]
    for i,n in enumerate(nums):
        name=names[i%len(names)].encode().hex() or '-'
        values.append(f'{i} {name} {n} {nums[(i+3)%len(nums)]} {rng.randrange(10**9)} {rng.randrange(10**6)} {nums[(i+9)%len(nums)]} {i%2} {rng.randrange(40)}\n')
    fixture=''.join(values).encode()
    with tempfile.TemporaryDirectory(prefix='glyphfall-linux-trace-') as temp:
        d=Path(temp);(d/'oracle.cpp').write_text(cpp);(d/'probe.rs').write_text(rust)
        sp.run([os.environ.get('CXX','c++'),'-std=c++20',d/'oracle.cpp','-o',d/'oracle'],check=True)
        sp.run(['rustc','--edition=2021',d/'probe.rs','-o',d/'probe'],check=True)
        logs=[]
        for name in ['oracle','probe']:
            p=d/(name+'.csv');args=[d/name]+([p] if name=='probe' else []);env=dict(os.environ,GLYPHFALL_TRACE=str(p))
            sp.run(args,input=fixture,env=env,check=True)
            logs.append(p.read_bytes())
            bad=d/'missing'/'trace.csv';args=[d/name]+([bad] if name=='probe' else [])
            err=sp.run(args,input=b'',env=dict(env,GLYPHFALL_TRACE=str(bad)),capture_output=True)
            assert err.returncode==1 and err.stderr==b'Cannot open GLYPHFALL_TRACE'
        assert logs[0]==logs[1], next((i for i,(a,b) in enumerate(zip(*logs)) if a!=b),min(map(len,logs)))
        print(f'{len(values)} trace records + header byte-identical to pinned C++ on Linux ({len(logs[0])} bytes); both failed only initial invalid open. SHA256 {hashlib.sha256(logs[0]).hexdigest()}')
if __name__=='__main__':main(Path(sys.argv[1]).resolve())
