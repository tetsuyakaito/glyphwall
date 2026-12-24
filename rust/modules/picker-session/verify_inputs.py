#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import argparse,hashlib,json,subprocess as sp,sys,tempfile
from pathlib import Path
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('reference',type=Path);p.add_argument('checkout',type=Path);a=p.parse_args();m=a.checkout.resolve()/'modules';s=m/'picker-session/port_controller.py';orig=a.reference.resolve()/'gui/Controller.cpp'
 with tempfile.TemporaryDirectory() as td:
  t=Path(td);settings=t/'settings';ticket=t/'ticket';both=t/'both'
  def port(script,i,o):sp.run([sys.executable,'-B',script,i,o],check=True)
  port(m/'picker-settings/qt/port_controller.py',orig,settings);port(m/'picker-ticket/port_controller.py',orig,ticket);port(m/'picker-ticket/port_controller.py',settings,both)
  hashes={}
  for name,f in [('original',orig),('settings',settings),('ticket',ticket),('settings_ticket',both)]:
   out=t/(name+'.cpp');port(s,f,out);hashes[name]={'input':sha(f),'output':sha(out)}
  unknown=t/'unknown';unknown.write_bytes(orig.read_bytes()+b' ');out=t/'refused';assert sp.run([sys.executable,'-B',s,unknown,out],capture_output=True).returncode and not out.exists()
  same=t/'same';same.write_bytes(orig.read_bytes());assert sp.run([sys.executable,'-B',s,same,same],capture_output=True).returncode and sha(same)==sha(orig)
  assets=a.checkout/'original-ui-assets';files=[x for x in assets.rglob('*') if x.is_file()]
  assert len(files)==39 and all(sha(f)==sha(a.reference/f.relative_to(assets)) for f in files)
  print(json.dumps({'admitted':hashes,'refused':2,'original_ui_assets':len(files)},sort_keys=True))
if __name__=='__main__':main()
