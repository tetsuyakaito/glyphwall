#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import argparse,hashlib,json,os,subprocess as sp
from pathlib import Path
def run(*cmd,**kw):return sp.run(cmd,check=True,**kw)
def main():
 p=argparse.ArgumentParser()
 for k in ['reference','sysroot_usr','rustc','out']:p.add_argument(k,type=Path)
 a=p.parse_args();r,s,rs,o=[v.resolve() for v in vars(a).values()];o.mkdir(parents=True,exist_ok=True);L=Path(__file__).resolve().parent
 assert sp.check_output(['git','-C',r,'rev-parse','HEAD'],text=True).strip()=='0f116dcf5f874911bbeea8f7b94891472deda453' and not sp.check_output(['git','-C',r,'status','--porcelain'])
 qt=s/'include/x86_64-linux-gnu/qt6';incs=[s/'include',qt,*[qt/('Qt'+k) for k in ['Core','Gui','Quick','Qml']],r/'include',r/'gui',L]
 flags=['c++','-std=c++20','-fPIC','-O0','-g0','-DQT_NO_DEBUG','-DGF_ROOT="'+str(r)+'"',*['-I'+str(i) for i in incs]]
 orig=r/'gui/Controller.cpp';run('python3','-B',L/'make_controller.py',orig,o/'Controller.cpp')
 from concurrent.futures import ThreadPoolExecutor
 common=[L/'oracle.cpp',r/'control/options.cpp',r/'control/socket.cpp',r/'src/resources.cpp',r/'motion/timeline.cpp']
 for k in ['Controller','Preview']:
  f=o/('moc_'+k+'.cpp');run(s/'lib/qt6/libexec/moc',r/('gui/'+k+'.hpp'),'-o',f);common.append(f)
 def comp(pair):
  f,n=pair;run(*flags,'-c',f,'-o',o/(n+'.o'))
 with ThreadPoolExecutor(2) as pool:list(pool.map(comp,[(f,f.stem) for f in common]+[(orig,'cpp'),(o/'Controller.cpp','rust')]))
 run(rs,'--edition=2021','--crate-name','gf_live','--crate-type','lib','--emit=obj','-C','opt-level=2','-C','panic=abort','-C','relocation-model=pic',L/'live_edit.rs','-o',o/'leaf.o')
 sha=lambda f:hashlib.sha256(f.read_bytes()).hexdigest();results={}
 for k in ['cpp','rust']:
  run('c++',o/(k+'.o'),*[o/(f.stem+'.o') for f in common],*([o/'leaf.o'] if k=='rust' else []),*['-l:libQt6'+n+'.so.6' for n in ['Quick','Qml','Gui','Core']],'-ldl','-lpthread','-o',o/k)
  home=o/'private-home';home.mkdir(mode=0o700,exist_ok=True)
  env={**os.environ,'HOME':str(home),'XDG_CONFIG_HOME':str(home),'XDG_STATE_HOME':str(home),'XDG_RUNTIME_DIR':str(home),'XDG_CACHE_HOME':str(home),'QT_QPA_PLATFORM':'offscreen','QT_QUICK_BACKEND':'software','DISPLAY':'','WAYLAND_DISPLAY':str(home/'no-live-socket')}
  x=run(o/k,env=env,capture_output=True,timeout=35,cwd=home);t=o/(k+'.json');t.write_bytes(x.stdout);results[k]=json.loads(x.stdout)
 assert results['cpp']==results['rust'] and sha(o/'cpp.json')==sha(o/'rust.json')
 rows=results['cpp'];assert len(rows)==14
 def adjust(i):return [cmd for cmd in rows[i]['commands'] if cmd[0]=='adjust']
 for i in (0,1,2,3,6,12,13):assert adjust(i)[0]==['adjust','--cols','250','--fps','17'],(i,adjust(i))
 for i in (4,5,7,8,9,10,11):assert not adjust(i),i
 for i in (3,13):assert len(adjust(i))==2 and adjust(i)[1]==['adjust','--fps',('19' if i==3 else '32')]
 def state(i,step):return next(s for s in rows[i]['states'] if s['step']==step)
 assert state(0,'ack')['status']=='Live · Wallpaper updated'
 assert state(1,'ack')['msg']=='write failed' and state(2,'ack')['msg']=='Missing settings acknowledgement.'
 assert not state(3,'old-failure')['error'] and not state(12,'cancelled-ack')['error'] and not state(13,'stale-malformed-ack')['error']
 assert state(3,'retry-while-inflight')['cmds']==state(3,'newer')['cmds']
 assert state(6,'first-expiry')['busy'] and not state(6,'busy-retry')['busy']
 print(json.dumps(dict(scenarios=len(rows),snapshots=sum(len(r['states']) for r in rows),signals=sum(len(r['signals']) for r in rows),commands=sum(len(r['commands']) for r in rows),live_adjustments=sum(len(adjust(i)) for i in range(len(rows))),transcript=sha(o/'cpp.json'),rust_transcript=sha(o/'rust.json'),real_single_shot_timer_ms=220,cpp_controller=sha(orig),adapted_controller=sha(o/'Controller.cpp'))))
if __name__=='__main__':main()
