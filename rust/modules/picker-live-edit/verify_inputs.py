#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import hashlib,sys,json,subprocess as sp,tempfile
from pathlib import Path
R,B=map(lambda s:Path(s).resolve(),sys.argv[1:]);M=B/'modules';L=M/'picker-live-edit';orig=R/'gui/Controller.cpp'
def h(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(*args):sp.run([sys.executable,'-B',*args],check=True)
assert sp.check_output(['git','-C',R,'rev-parse','HEAD'],text=True).strip()=='0f116dcf5f874911bbeea8f7b94891472deda453'
assert not sp.check_output(['git','-C',R,'status','--porcelain'])
with tempfile.TemporaryDirectory() as d:
 t=Path(d);s=t/'settings';p=t/'ticket';u=t/'session';full=t/'full';single=t/'single'
 run(M/'picker-settings/qt/port_controller.py',orig,s);run(M/'picker-ticket/port_controller.py',s,p);run(M/'picker-session/port_controller.py',p,u)
 run(L/'make_controller.py',u,full);run(L/'make_controller.py',orig,single);bad=t/'bad';bad.write_bytes(orig.read_bytes()+b' ');no=t/'refused'
 for i,o in [(bad,no),(bad,bad)]:
  assert sp.run([sys.executable,'-B',L/'make_controller.py',i,o],capture_output=True).returncode!=0
 assert not no.exists() and bad.read_bytes()==orig.read_bytes()+b' '
 assets=[f for f in (B/'original-ui-assets').rglob('*') if f.is_file()]
 assert len(assets)==39 and all(h(x)==h(R/x.relative_to(B/'original-ui-assets')) for x in assets)
 print(json.dumps(dict(original=h(orig),full_session_input=h(u),full_live_output=h(full),original_live_output=h(single),assets=39,rejections=2)))
