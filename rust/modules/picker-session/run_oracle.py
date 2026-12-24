#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Build and run the real pinned Controller/Library/FolderState against a scripted transport."""
import argparse,hashlib,json,os,shutil,subprocess as sp
from pathlib import Path
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(*args,**kw):return sp.run(args,check=True,**kw)
def main():
 p=argparse.ArgumentParser(description=__doc__)
 for k in ['reference','sdk','built_objects','out','rustc']:p.add_argument(k,type=Path)
 a=p.parse_args();ref,sdk,ob,o,rs=(x.resolve() for x in vars(a).values());lane=Path(__file__).resolve().parent;o.mkdir(parents=True,exist_ok=True)
 pin='0f116dcf5f874911bbeea8f7b94891472deda453'
 assert sp.check_output(['git','-C',ref,'rev-parse','HEAD'],text=True).strip()==pin and not sp.check_output(['git','-C',ref,'status','--porcelain','--untracked-files=all'])
 hdr=sdk/'include/x86_64-linux-gnu/qt6';inc=[sdk/'include',hdr,*[hdr/('Qt'+k) for k in ('Core','Gui','Qml','Quick','Concurrent')],ref/'gui',ref/'include',lane]
 flags=['c++','-std=c++20','-O0','-g0','-fPIC','-DQT_NO_DEBUG',*['-I'+str(k) for k in inc]]
 original=ref/'gui/Controller.cpp';run('python3','-B',lane/'port_controller.py',original,o/'Controller.cpp')
 run(rs,'--edition=2021','--crate-name','gf_session','--crate-type','lib','--emit=obj','-C','opt-level=2','-C','panic=abort','-C','relocation-model=pic',lane/'session.rs','-o',o/'leaf.o')
 run(*flags,'-c',lane/'controller_oracle.cpp','-o',o/'driver.o')
 # Compile actual Qt folder history/model straight from pinned source (not substituted implementations).
 for k in ['Library','FolderState']:run(*flags,'-c',ref/('gui/'+k+'.cpp'),'-o',o/(k+'.o'))
 libs=['-L'+str(ob/'native-libs'),'-L'+str(sdk/'lib/x86_64-linux-gnu'),*['-l:libQt6'+k+'.so.6' for k in ['Quick','Qml','Gui','Core']],*['-l'+n for n in ['avformat','avcodec','avutil','swscale','dl','pthread']]]
 for name,src in [('cpp',original),('rust',o/'Controller.cpp')]:
  run(*flags,'-c',src,'-o',o/(name+'.o'))
  run('c++',o/(name+'.o'),o/'driver.o',o/'Library.o',o/'FolderState.o',*[ob/('picker/moc_'+k+'.o') for k in ['Controller','Library','Preview']],*[ob/('cpp/'+n+'.cpp.o') for n in ['control-options','control-socket','src-resources','motion-timeline','media-media']],*([o/'leaf.o'] if name=='rust' else []),*libs,'-o',o/name)
 home=o/'only-private-synthetic-files';home.mkdir(mode=0o700,exist_ok=True);media=home/'media';media.mkdir(exist_ok=True);config=home/'config';state=home/'state';runtime=home/'run';runtime.mkdir(mode=0o700,exist_ok=True)
 for n in 'abc':shutil.copyfile(ref/'examples/media/landscape.png',media/(n+'.png'))
 for f,data in [(state/'glyphfall/playlist.json','{"test":"keep original playlist"}\n'),(config/'glyphfall/config.json','{"fps":30}\n')]:
  f.parent.mkdir(parents=True,exist_ok=True);f.write_text(data)
 env={**os.environ,'HOME':str(home),'XDG_RUNTIME_DIR':str(runtime),'XDG_CONFIG_HOME':str(config),'XDG_STATE_HOME':str(state),'QT_QPA_PLATFORM':'offscreen','QT_QUICK_BACKEND':'software','WAYLAND_DISPLAY':str(home/'no-socket'),'DISPLAY':''}
 hist=state/'glyphfall/picker.json';runs={}
 for k in ['cpp','rust']:
  if hist.is_file():hist.unlink()
  r=sp.run([o/k,media],capture_output=True,env=env,timeout=40)
  if r.returncode:raise ValueError((k,r.returncode,r.stderr.decode(errors='replace')))
  (o/(k+'-transcript.json')).write_bytes(r.stdout);runs[k]=json.loads(r.stdout)
 assert runs['cpp']==runs['rust'] and sha(o/'cpp-transcript.json')==sha(o/'rust-transcript.json')
 j=runs['cpp'];A={s['step']:s for s in j['states']};calls=j['commands'];histnames=set()
 for s in A.values():
  assert s['config_bytes']=='{"fps":30}\n' and s['playlist_bytes']=='{"test":"keep original playlist"}\n'
  h=json.loads(s['history_bytes']);assert h['directory']==str(media);histnames.add(Path(h['selected']).name)
 assert histnames=={'a.png','b.png','c.png'}
 def eq(l,r):
  assert {k:v for k,v in A[l].items() if k!='step'}=={k:v for k,v in A[r].items() if k!='step'}
 eq('initial','invalid-same-ignored');eq('max-pending','busy-ignored')
 assert A['max-ack']['minutes']==525600 and A['zero-ack']['minutes']==0
 assert A['legacy-interval']['message']=='Restart the daemon for folder rotation.' and ['playlist',str(media)] in calls
 assert A['offline-start']['message']=='Apply a file from a folder to start shuffling.' and A['offline-off']['message']=='Automatic changes off.'
 assert A['online-interval']['minutes']==7 and A['online-interval']['count']==3
 assert calls[A['file-apply-dispatched']['commands']-1][-2:]==['--interval-minutes','0']
 assert calls[A['folder-apply-dispatched']['commands']-1][-2:]==['--interval-minutes','7']
 assert calls[A['modern-playlist-pending']['commands']-1][:4]==['playlist',str(media),'--interval-minutes','7']
 for n,want in [('natural-follow-b','b'),('browse-elsewhere-no-follow','c'),('nav-explicit-follow','b'),('nav-selection-won','c'),('pending-follows-live','a'),('nonnav-clears-follow','a'),('rendering-suppresses-follow','b')]:
  assert Path(A[n]['selected']).name==want+'.png',(n,A[n])
 assert A['malformed-status']['error'] and not A['malformed-status']['online'] and A['inactive-playlist']['count']==0
 assert sum(e[0]=='follow' for e in j['events'][A['rendering-suppresses-follow']['events']:A['reentrant-follow']['events']])>=2
 print(json.dumps(dict(steps=len(A),random_steps=420,command_count=len(calls),signals=len(j['events']),follow_signals=sum(e[0]=='follow' for e in j['events']),history_writes=sum(e[0]=='history' for e in j['events']),distinct_persisted_selections=sorted(histnames),transcript_cpp=sha(o/'cpp-transcript.json'),transcript_rust=sha(o/'rust-transcript.json'),original_controller=sha(original),patched_controller=sha(o/'Controller.cpp'),pin=pin)))
if __name__=='__main__':main()
