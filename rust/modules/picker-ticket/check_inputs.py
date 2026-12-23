#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Check both accepted pinned Controller compositions and actual negative cases."""
import argparse,hashlib,subprocess as s,sys,tempfile
from pathlib import Path
d=Path(__file__).resolve().parent
def run(*args):return s.run([sys.executable,'-B',*args],capture_output=True,text=True)
def main():
 p=argparse.ArgumentParser();p.add_argument('reference',type=Path);a=p.parse_args();ori=a.reference/'gui/Controller.cpp'
 with tempfile.TemporaryDirectory() as w:
  w=Path(w);base=w/'orig.cpp';base.write_bytes(ori.read_bytes());mod=w/'settings.cpp';out=w/'leaf.cpp'
  r=run(d.parent/'picker-settings/qt/port_controller.py',base,mod);r.check_returncode()
  for src in [base,mod]:
   run(d/'port_controller.py',src,out).check_returncode()
   if not b'gf_ticket::State previewState' in out.read_bytes():raise ValueError('missing actual leaf')
   before=src.read_bytes();r=run(d/'port_controller.py',src,src)
   if r.returncode==0 or src.read_bytes()!=before or 'refusing in-place' not in r.stderr:raise ValueError('in-place acceptance')
   bad=w/'untrusted.cpp';bad.write_bytes(before+b'// changed source');r=run(d/'port_controller.py',bad,out)
   if r.returncode==0 or 'unexpected Controller.cpp baseline' not in r.stderr:raise ValueError('accepted modified source')
   r=run(d/'port_controller.py',out,w/'doubled.cpp')
   if r.returncode==0 or (w/'doubled.cpp').exists():raise ValueError('accepted double application')
 print('PASS: 2 pinned Controller inputs, 6 rejections (in-place, changed source, double application per path).')
if __name__=='__main__':main()
