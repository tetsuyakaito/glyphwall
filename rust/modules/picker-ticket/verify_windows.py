#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Review the complete private PE (do not execute it) and require actual rejection by the six-profile verifier."""
import argparse,hashlib,json,re,subprocess as sp,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];LEASE=ROOT/'modules/picker-ticket'
def sha(f):return hashlib.sha256(f.read_bytes()).hexdigest()
def cmd(*x):return sp.check_output(x,text=True)
def main():
 p=argparse.ArgumentParser(description=__doc__)
 for k in ['build','reference','archive','cargo_inputs','component']:p.add_argument(k,type=Path)
 p.add_argument('--objdump',default='x86_64-w64-mingw32-objdump');p.add_argument('--nm',default='x86_64-w64-mingw32-nm');a=p.parse_args()
 b=a.build.resolve();ref=a.reference.resolve();exe=b/'glyphfall-gui.exe';cache=(b/'CMakeCache.txt').read_text()
 if 'GLYPHFALL_RUST_PREVIEW_TICKETS:BOOL=ON' not in cache:raise ValueError('not opt in')
 c=json.loads((b/'compile_commands.json').read_text());rows=[r for r in c if Path(r['file']).name=='Controller.cpp']
 target=b/'preview-ticket-rust/Controller.cpp';leaf=b/'preview-ticket-rust/preview_ticket.obj'
 if len(rows)!=1 or Path(rows[0]['file']).resolve()!=target:raise ValueError('not the compiled ticket Controller')
 obj=Path(rows[0]['directory'])/rows[0]['output'];sym='gf_picker_preview_ticket_step_v1'
 for f in [leaf,obj]:
  if 'pe-x86-64' not in cmd(a.objdump,'-f',f):raise ValueError('not a genuine Windows COFF object')
 if not re.search(r'\bU '+sym+'$',cmd(a.nm,'-u',obj),re.M):raise ValueError('Controller does not consume the reducer')
 for f in [leaf,exe]:
  if not re.search(r'\bT '+sym+'$',cmd(a.nm,'--defined-only',f),re.M):raise ValueError('reducer missing from '+str(f))
 if cmd(a.nm,'-u',leaf).strip():raise ValueError('no-heap leaf unexpectedly references external runtime')
 dump=cmd(a.objdump,'-p',exe)
 if 'Windows GUI' not in dump or 'pei-x86-64' not in dump:raise ValueError('not x64 GUI PE')
 sys.path.insert(0,str(ROOT/'modules/windows-picker-bridge/tests/settings'));from shared_pair import owner
 blocks=owner(dump,'glyphfall_picker_preview.dll',['gf_preview_run','gf_preview_free','gf_picker_settings_request','gf_picker_settings_free'])
 if any('ticket' in k.lower() for k in blocks) or 'glyphfall_picker_settings.dll' in blocks:raise ValueError('unexpected auxiliary DLL')
 if not {'qt6gui.dll','qt6qml.dll','qt6quick.dll','glyphfall_wire.dll','glyphfall_performance_model.dll'}<=set(blocks):raise ValueError('missing shared profile')
 with tempfile.TemporaryDirectory() as path:
  w=Path(path);s=w/'settings.cpp';t=w/'Controller.cpp';refsrc=ref/'gui/Controller.cpp'
  sp.run([sys.executable,'-B',ROOT/'modules/picker-settings/qt/port_controller.py',refsrc,s],check=True)
  sp.run([sys.executable,'-B',LEASE/'port_controller.py',s,t],check=True)
  if sha(t)!=sha(target):raise ValueError('different generated source')
  out=w/'would-be-six.json'
  args=[sys.executable,'-B',ROOT/'modules/windows-private-stage/make_six_receipt.py','--source',ROOT,'--archive',a.archive.resolve(),'--build',b,'--reference',ref,'--cargo',a.cargo_inputs.resolve(),'--component',a.component.resolve(),'--output',out,'--objdump',a.objdump,'--nm',a.nm]
  r=sp.run(args,capture_output=True,text=True)
  if r.returncode==0 or out.exists() or 'expected only the substituted Controller' not in r.stderr:raise ValueError('expected targeted six-profile refusal; got '+r.stderr[-380:])
  assets=list((ROOT/'original-ui-assets').rglob('*'));assets=[f for f in assets if f.is_file()]
  if len(assets)!=39 or not all(sha(f)==sha(ref/f.relative_to(ROOT/'original-ui-assets')) for f in assets):raise ValueError('original assets changed')
 print(json.dumps(dict(sha256=sha(exe),size=exe.stat().st_size,controller_sha256=sha(target),controller_object_sha256=sha(obj),leaf_sha256=sha(leaf),reference=cmd('git','-C',ref,'rev-parse','HEAD').strip(),qt_entrypoint_sha256=sha(ref/'gui/main.cpp'),asset_matches=len(assets),dll_imports=sorted(blocks),leaf_undefined_symbols=0,prior_six_receipt_refused='expected only the substituted Controller',executed_on_windows=False),indent=2))
if __name__=='__main__':main()
