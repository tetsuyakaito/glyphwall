#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Build/run original and adapted actual Controller against identical controlled Qt events; no live desktop."""
import argparse,hashlib,json,os,shutil,subprocess as sp
from pathlib import Path
lane=Path(__file__).resolve().parent
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(*cmd):sp.run(cmd,check=True)
def main():
 p=argparse.ArgumentParser(description=__doc__)
 for n in ['reference','qt_sdk','qt_objects','out','rustc']:p.add_argument(n,type=Path)
 a=p.parse_args();ref,q,ob,o,rs=[v.resolve() for v in [a.reference,a.qt_sdk,a.qt_objects,a.out,a.rustc]]
 o.mkdir(parents=True,exist_ok=True)
 if sp.check_output(['git','-C',ref,'rev-parse','HEAD'],text=True).strip()!='0f116dcf5f874911bbeea8f7b94891472deda453' or sp.check_output(['git','-C',ref,'status','--porcelain','--untracked-files=all']):raise ValueError('need the clean pinned Controller')
 hdr=q/'include/x86_64-linux-gnu/qt6';inc=[q/'include',hdr,*[hdr/('Qt'+k) for k in ('Core','Gui','Qml','Quick')],ref/'gui',ref/'include',lane]
 flags=['c++','-std=c++20','-O0','-g0','-fPIC','-DQT_NO_DEBUG',*['-I'+str(k) for k in inc]]
 original=ref/'gui/Controller.cpp';run('python3','-B',lane/'port_controller.py',original,o/'Controller.cpp')
 run(rs,'--edition=2021','--crate-name','gf_ticket','--crate-type','lib','--emit=obj','-C','opt-level=2','-C','panic=abort','-C','relocation-model=pic',lane/'ticket.rs','-o',o/'leaf.o')
 run(*flags,'-c',lane/'controller_oracle.cpp','-o',o/'driver.o')
 for name,src in [('cpp',original),('rust',o/'Controller.cpp')]:
  run(*flags,'-c',src,'-o',o/(name+'.o'))
  run('c++',o/(name+'.o'),o/'driver.o',ob/'picker/moc_Controller.o',ob/'picker/moc_Preview.o',*[ob/('cpp/'+n+'.cpp.o') for n in ['control-options','control-socket','src-resources','motion-timeline']],*([o/'leaf.o'] if name=='rust' else []),'-L'+str(ob/'native-libs'),*['-l:libQt6'+k+'.so.6' for k in ['Quick','Qml','Gui','Core']],'-ldl','-lpthread','-o',o/name)
 statuses={}
 for k in ['cpp','rust']:
  home=o/'home';home.mkdir(mode=0o700,exist_ok=True);src=home/'source.png';alt=home/'other.png';shutil.copyfile(ref/'examples/media/landscape.png',src);shutil.copyfile(src,alt)
  env={**os.environ,'HOME':str(home),'XDG_RUNTIME_DIR':str(home),'XDG_CONFIG_HOME':str(home),'XDG_STATE_HOME':str(home),'QT_QPA_PLATFORM':'offscreen','QT_QUICK_BACKEND':'software','WAYLAND_DISPLAY':str(home/'does-not-exist'),'DISPLAY':''}
  r=sp.run([o/k,src,alt],capture_output=True,check=True,env=env,timeout=30)
  (o/(k+'-transcript.json')).write_bytes(r.stdout);statuses[k]=json.loads(r.stdout)
 if statuses['cpp']!=statuses['rust']:raise ValueError('semantic or signal transcript mismatch')
 s={i['step']:i for i in statuses['cpp']['states']}
 def unmodified(a,b):
  if {k:v for k,v in s[a].items() if k!='step'}!={k:v for k,v in s[b].items() if k!='step'}:raise ValueError('ignored event changed state: '+b)
 for a,b in [('start','wrong-generation-ignored'),('finished-ready','duplicates-ignored'),('replay','replay-stale-ignored'),('cancel-with-sync-frame','finish-after-cancel'),('geometry-invalidates','old-geometry-ignored'),('replace-reentrant-frame-before-new-start','replacement-old-finish')]:unmodified(a,b)
 assert s['initial-no-preview']['canApply'] and not s['initial-no-preview']['ready'] and s['no-preview-apply-pending']['busy']
 assert not s['no-preview-apply-ack']['busy'] and s['no-preview-apply-ack']['message']=='Selection accepted'
 assert s['finished-ready']['ready'] and s['finished-ready']['progress']==1 and not s['finished-ready']['rendering']
 assert s['cancel-with-sync-frame']['stale'] and not s['cancel-with-sync-frame']['ready'] and s['cancel-with-sync-frame']['note']=='current'
 assert s['finish-error']['error'] and 'decoder error' in s['finish-error']['message']
 assert s['file-change-invalidates']['error'] and 'File changed' in s['file-change-invalidates']['message']
 assert not s['geometry-invalidates']['ready'] and 'Output changed' in s['geometry-invalidates']['message']
 assert s['replace-reentrant-frame-before-new-start']['note']=='sync cancel callback' and s['replacement-finished']['ready']
 assert s['ready-apply-pending']['busy'] and not s['ready-apply-pending']['ready'] and s['ready-apply-ack']['ready']
 result=dict(snapshots=len(s),commands=len(statuses['cpp']['commands']),starts=len(statuses['cpp']['starts']),random_steps=420,explicit_ignored_event_pairs=6,sha256=sha(o/'cpp-transcript.json'),rust_sha256=sha(o/'rust-transcript.json'))
 print(json.dumps(result))
if __name__=='__main__':main()
