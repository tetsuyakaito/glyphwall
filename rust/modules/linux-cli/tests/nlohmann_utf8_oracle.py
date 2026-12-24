#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Socket-free, byte-level nlohmann 3.11.3 oracle for the linked client's intentional wire-only replacement."""
import hashlib, itertools, json, os, subprocess, sys, tempfile
from pathlib import Path
includes,output=Path(sys.argv[1]).resolve(),Path(sys.argv[2]).resolve()
source=(Path(__file__).resolve().parents[1]/'src/unix_json.rs').resolve()
with tempfile.TemporaryDirectory() as tmp:
    root=Path(tmp)
    cpp=r'''#include <iostream>
#include <string>
#include <nlohmann/json.hpp>
static_assert(NLOHMANN_JSON_VERSION_MAJOR==3 && NLOHMANN_JSON_VERSION_MINOR==11 && NLOHMANN_JSON_VERSION_PATCH==3);
int main(){std::string line; while(std::getline(std::cin,line)){
 std::string bytes;for(std::size_t i=0;i<line.size();i+=2)bytes+=char(std::stoi(line.substr(i,2),nullptr,16));
 try{auto body=nlohmann::json(bytes).dump(-1,' ',false,nlohmann::json::error_handler_t::replace);auto decoded=nlohmann::json::parse(body).get<std::string>();constexpr char hex[]="0123456789abcdef";for(unsigned char c:decoded) std::cout<<hex[c>>4]<<hex[c&15];std::cout<<'\n';}catch(const std::exception&e){std::cout<<e.what()<<'\n';}}}'''
    rs='#[path = '+json.dumps(str(source))+'] mod target;\n'+r'''use std::io::{self,BufRead};
fn main(){for line in io::stdin().lock().lines(){let line=line.unwrap();let bytes=(0..line.len()).step_by(2).map(|i|u8::from_str_radix(&line[i..i+2],16).unwrap()).collect::<Vec<_>>();println!("{}",target::wire_text(&bytes).as_bytes().iter().map(|b|format!("{b:02x}")).collect::<String>());}}'''
    (root/'oracle.cpp').write_text(cpp); (root/'adapter.rs').write_text(rs)
    subprocess.run(['c++','-std=c++17','-O2','-I'+str(includes),root/'oracle.cpp','-o',root/'cpp'],check=True)
    subprocess.run(['rustc','--edition=2021','-O',root/'adapter.rs','-o',root/'rust'],check=True)
    boundary=[0,0x41,0x7f,0x80,0x8f,0x90,0x9f,0xa0,0xbf,0xc0,0xc1,0xc2,0xdf,0xe0,0xed,0xef,0xf0,0xf4,0xf5,0xff]
    rows=[b'']+[bytes([k]) for k in range(256)]
    rows.extend(bytes(v) for v in itertools.product(range(256), repeat=2))
    rows.extend(b'x/'+bytes(v) for v in itertools.product(boundary, repeat=3))
    rows.extend(bytes([lead,*seq]) for lead in (0xf0,0xf1,0xf3,0xf4,0xf5) for seq in itertools.product([0x41,0x7f,0x80,0x8f,0x90,0xbf,0xf4,0xff],repeat=3))
    rows.extend([x.encode() for x in ['🌸','夜','a\\x00b','�','\ue000\ue1ff']])
    content='\n'.join(v.hex() for v in rows).encode()+b'\n'
    results=[subprocess.check_output([root/n],input=content).splitlines() for n in ('cpp','rust')]
    assert len(results[0])==len(results[1])==len(rows)
    bad=[(v.hex(),p.decode(),q.decode()) for v,p,q in zip(rows,*results) if p!=q]
    record=dict(cases=len(rows),matched=len(rows)-len(bad),mismatches=bad[:20],serializer='nlohmann/json 3.11.3 error_handler_t::replace dump, wire text, no network',source_sha256=hashlib.sha256(source.read_bytes()).hexdigest(),input_sha256=hashlib.sha256(content).hexdigest())
    output.write_text(json.dumps(record,indent=2)+'\n');print(record);assert not bad
