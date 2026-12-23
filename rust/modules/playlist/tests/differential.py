#!/usr/bin/env python3
"""Run the C++/Rust Playlist comparison against a pinned source tree (Linux)."""
import os, pathlib, subprocess, sys, tempfile, shutil, random
from pathlib import Path
P = Path(__file__).resolve().parents[1]
REF = Path(sys.argv[1]).resolve()
PIN = "0f116dcf5f874911bbeea8f7b94891472deda453"
def sh(*args,**kw): return subprocess.check_output(list(map(str,args)), **kw)
def probe(exe,args): return sh(exe,*args)
def generate_cpp(base):
    s=sh("git","-C",REF,"show",PIN+":src/daemon.cpp").decode()
    body=s[s.index("struct Playlist {"):s.index("    void restore() {")]+"};"
    before="static std::mt19937 rng(std::random_device{}());"
    assert body.count(before)==1
    body=body.replace(before,"auto& rng = test_rng;")
    header="""#include <algorithm>
#include <filesystem>
#include <iostream>
#include <optional>
#include <numeric>
#include <random>
#include <set>
#include <vector>
namespace fs=std::filesystem;
using Path=fs::path;
std::string utf8(const Path& p){ return p.string(); }
struct Settings {};
static std::mt19937 test_rng;
"""
    cpp = header+body+'''
void emit(Playlist& p) {
    std::cout<<p.index<<":"<<p.position<<":";
    for (auto i:p.order) std::cout<<i<<",";
    std::cout<<"\\n";
}
int main(int argc,char**argv) {
  Playlist p;
  try {
    if (std::string(argv[1])=="walk" || std::string(argv[1])=="walkopen") {
      test_rng.seed(std::stoul(argv[2]));
      if(std::string(argv[1])=="walk") {
        p.files.resize(std::stoul(argv[3])); p.index=std::stoul(argv[4]);
      } else p.openAt(argv[3]);
      for (char c:std::string(argv[5])) {
        if (c=='I') p.deal(true); else p.advance(c=='N');
        emit(p);
      }
    } else {
      if(std::string(argv[1])=="at") p.openAt(argv[2]); else p.open(argv[2]);
      std::cout<<p.directory.string()<<"\\n"<<p.index<<"\\n";
      for(auto& f:p.files) std::cout<<f.string()<<"\\n";
    }
  } catch(const std::exception& e) { std::cout<<"ERR "<<e.what()<<"\\n"; }
}'''
    src=base/"cpp.cc";src.write_text(cpp);subprocess.run(["g++","-std=c++20","-O2",str(src),"-o",str(base/"cpp")],check=True)
def generate_rust(base):
    # Private same-module test harness only. Public crate remains unmodified.
    t=(P/"src/lib.rs").read_text()+"""
fn emit_deck(p: &Playlist) {
    use std::fmt::Write;
    let mut buf = format!("{}:{}:",p.index,p.position);
    for v in &p.order { write!(buf,"{},",v).unwrap(); }
    println!("{}",buf);
}
fn run() -> Result<(),String> {
    let a: Vec<_> = std::env::args_os().collect();
    let arg = |i: usize| a[i].to_str().unwrap();
    let mut p = Playlist::default();
    if arg(1)=="walk" || arg(1)=="walkopen" {
        let mut r = ShuffleSource::seeded(arg(2).parse().unwrap());
        if arg(1)=="walk" {
            p.files.resize(arg(3).parse().unwrap(),PathBuf::new());
            p.index=arg(4).parse().unwrap();
        } else { p.open_at(Path::new(&a[3]))?; }
        for c in arg(5).bytes() {
            if c==b'I' { p.deal(true,&mut r)?; } else { p.advance(c==b'N',&mut r)?; }
            emit_deck(&p);
        }
    } else {
        if arg(1)=="at" { p.open_at(Path::new(&a[2]))?; } else { p.open(Path::new(&a[2]))?; }
        use std::os::unix::ffi::OsStrExt;
        use std::io::{Write,stdout};
        let mut out = stdout().lock();
        out.write_all(p.directory.as_os_str().as_bytes()).unwrap();
        writeln!(out,"\\n{}",p.index).unwrap();
        for f in &p.files { out.write_all(f.as_os_str().as_bytes()).unwrap(); writeln!(out).unwrap(); }
    }
    Ok(())
}
fn main() { if let Err(e) = run() { println!("ERR {e}"); } }
"""
    src=base/"rust.rs";src.write_text(t)
    subprocess.run(["rustc","--edition=2021","-O",str(src),"-o",str(base/"rust")],check=True)
def run(root):
    cpp,rust=root/"cpp",root/"rust"
    generate_cpp(root);generate_rust(root)
    cases = []
    for seed in [0,1,42,5489,0x80000000,0xffffffff]:
        for n in [0,1,2,3,4,5,8,11,17,64]:
            for initial in sorted({0,max(n-1,0),n//2}):
                if not n:
                    cases.append(("walk",seed,n,initial,"N"));continue
                commands = "IPPP"+"N"*(n*4+3)+"P"*(n*2+5)+"N"*n+"I"
                cases.append(("walk",seed,n,initial,commands))
                cases.append(("walk",seed,n,initial,"NPNNPPNPNPPNNP"))
    for n in [254,255,256,257,623,624,625,65535,65536,65537,70000]:
        cases.append(("walk",0x7bada55,n,n//3,"INP"))
    media=root/"folder";media.mkdir();empty=root/"empty";empty.mkdir()
    for f in ["a.png","b.JPEG","c.JpG","10.MKV","2.mp4","Zeta.WebP","water.webM","é.mp4","日.png",".a.jpg",".png","no.mp4.txt","skip","skip.gif","last."]:
        (media/f).touch()
    # Exercise Unix arbitrary byte names as well as ordinary Unicode.
    open(os.fsencode(media)+b"/byte-\xff.jpg","wb").close()
    (media/"folder.jpg").mkdir()
    (media/"zLINK.jpeg").symlink_to(media/"b.JPEG")
    (media/"gone.png").symlink_to(media/"missing.none")
    link=root/"alias";link.symlink_to(media)
    for d in [media,link,empty,root/"missing",media/"b.JPEG"]:
        cases.append(("folder",d))
    for f in ["a.png","10.MKV","é.mp4",".a.jpg","nonexistent.png","skip","folder.jpg","gone.png"]:
        cases.extend([("at",media/f),("at",link/f)])
    cases += [("at","b.JPEG"),("at",media/"b.JPEG"),("at",media/".png"),("at",root/"empty"/"none")]
    cases += [("at",str(media)+suffix) for suffix in ["/a.png/","/a.png/./","/.","/folder.jpg/..","/","/a.png/.","/./a.png","/folder.jpg/../a.png","/folder.jpg/../../folder/a.png"]]
    # Supported file metadata errors must abort the folder scan, but dangling
    # and ENOTDIR symlinks still count as non-files. Unsupported loops must not
    # even trigger a metadata lookup (extension filtering happens first).
    for name, target in [("ignored.txt", "ignored.txt"), ("gone.png", "missing"),
                         ("notdir.png", "regular/child"), ("loop.jpg", "loop.jpg")]:
        edge=root/("metadata-"+name); edge.mkdir()
        (edge/"valid.png").touch(); (edge/"regular").touch()
        (edge/name).symlink_to(target)
        cases += [("folder",edge),("at",edge/"valid.png")]
    locked=root/"metadata-denied"; locked.mkdir()
    secret=root/"locked-target"; secret.mkdir(); (secret/"a.png").touch()
    (locked/"valid.png").touch(); (locked/"denied.png").symlink_to(secret/"a.png")
    # Root can traverse mode-000 directories; skip this fixture under root.
    secret.chmod(0)
    if not os.access(secret, os.X_OK):
        cases.extend([("folder",locked),("at",locked/"valid.png")])
    cases += [("walkopen",123,media/"é.mp4",0,"INNNNPPPNNNNP"*9)]
    counts={"commands":0,"state_snapshots":0,"error_results":0,"filesystem_results":0}
    try:
        for args in cases:
            a=probe(cpp,args);b=probe(rust,args)
            if a!=b:
                raise SystemExit(f"DIFFERENCE {args!r}: C++ {a[:300]!r}, Rust {b[:300]!r}")
            counts["commands"]+=1
            if args[0].startswith("walk"):
                counts["state_snapshots"] += len([l for l in a.splitlines() if not l.startswith(b"ERR ")])
            else: counts["filesystem_results"]+=1
            counts["error_results"]+=a.count(b"ERR ")
    finally:
        secret.chmod(0o700)
    print("PIN",PIN)
    for k,v in counts.items(): print(k,v)
    print("PASS byte-identical C++ and Rust output")
if __name__=="__main__":
    with tempfile.TemporaryDirectory(prefix="playlist-diff-") as tmp: run(Path(tmp))
