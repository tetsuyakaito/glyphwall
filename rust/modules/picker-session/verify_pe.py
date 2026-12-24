#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Static verification only: full experimental Windows link, actual consuming object and independent Rust leaf."""
import argparse,hashlib,json,re,subprocess as sp,tempfile
from pathlib import Path
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def text(*cmd):return sp.check_output(cmd,text=True)
def main():
 ap=argparse.ArgumentParser()
 for k in ('build','rustc','nm','objdump','prior_gui_receipt'):ap.add_argument(k,type=Path)
 a=ap.parse_args();b,rs,nm,od,receipt=(p.resolve() for p in vars(a).values());lane=Path(__file__).resolve().parent
 source=b/'Controller.cpp';leaf=b/'session_state.obj';sym='gf_picker_session_step_v1';ticket='gf_picker_preview_ticket_step_v1'
 paths=list(b.rglob('glyphfall-gui.exe'));assert len(paths)==1,paths
 exe=paths[0];objs=list(b.rglob('Controller.cpp.obj'));assert len(objs)==1,objs;obj=objs[0]
 def symbols(p,kind):
  rows=[v.split() for v in text(nm,'-g',p).splitlines()]
  return [z[-1] for z in rows if len(z)>=2 and z[-2]==kind]
 assert symbols(leaf,'T').count(sym)==1 and not symbols(leaf,'U')
 assert symbols(obj,'U').count(sym)==1 and symbols(obj,'U').count(ticket)==1 and symbols(exe,'T').count(sym)==1 and symbols(exe,'T').count(ticket)==1
 pe=text(od,'-p',exe);assert 'pei-x86-64' in pe and not any('session' in s.lower() for s in re.findall(r'DLL Name: (.*)',pe))
 prior=json.loads(receipt.read_text());prior_sha=prior['files']['glyphfall-gui.exe'];assert re.fullmatch('[0-9a-f]{64}',prior_sha) and prior_sha!=sha(exe)
 with tempfile.TemporaryDirectory() as td:
  other=Path(td)/'session_state.obj'
  sp.run([rs,'--edition=2021','--crate-name','glyphfall_picker_session','--target','x86_64-pc-windows-gnu','--crate-type','lib','--emit=obj','-C','opt-level=2','-C','panic=abort',lane/'session.rs','-o',other],check=True)
  assert sha(other)==sha(leaf)
 print(json.dumps(dict(elf_executed=False,windows_executed=False,windows_staged=False,complete_gui_pe_sha256=sha(exe),gui_bytes=exe.stat().st_size,original_seven_receipt_names_different_pe=prior_sha,source_sha256=sha(source),consumer_sha256=sha(obj),session_leaf_sha256=sha(leaf),recompiled_leaf_matches=True,consumer_session_reference=True,final_session_defined=True,consumer_ticket_reference=True,final_ticket_defined=True,undefined_leaf_symbols=0,imports=sorted(re.findall(r'DLL Name: (.*)',pe)))))
if __name__=='__main__':main()
