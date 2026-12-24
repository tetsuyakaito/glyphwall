#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Run after run_oracle.py; native offscreen QML signal handlers, no actual user input/display or IPC."""
import hashlib,json,os,subprocess as sp,sys
from pathlib import Path
def h(p):return hashlib.sha256(p.read_bytes()).hexdigest()
ref,sdk,ob,o=map(lambda x:Path(x).resolve(),sys.argv[1:]);lane=Path(__file__).resolve().parent
hdr=sdk/'include/x86_64-linux-gnu/qt6';inc=[sdk/'include',hdr,*[hdr/('Qt'+k) for k in ('Core','Gui','Qml','Quick','Concurrent')],ref/'gui',ref/'include',lane]
sp.run(['c++','-std=c++20','-O0','-g0','-fPIC','-DQT_NO_DEBUG',*['-I'+str(k) for k in inc],'-c',lane/'qml_oracle.cpp','-o',o/'qml-driver.o'],check=True)
libs=['-L'+str(ob/'native-libs'),'-L'+str(sdk/'lib/x86_64-linux-gnu'),*['-l:libQt6'+k+'.so.6' for k in ['Quick','Qml','Gui','Core']],*['-l'+n for n in ['avformat','avcodec','avutil','swscale','dl','pthread']]]
home=o/'only-private-qml';media=o/'only-private-synthetic-files/media';runtime=home/'run';state=home/'state';runtime.mkdir(mode=0o700,exist_ok=True,parents=True);L=sdk/'lib/x86_64-linux-gnu/qt6'
env={**os.environ,'XDG_CONFIG_HOME':str(home/'config'),'XDG_STATE_HOME':str(state),'HOME':str(home),'XDG_RUNTIME_DIR':str(runtime),'XDG_CACHE_HOME':str(home/'cache'),'QT_QPA_PLATFORM':'offscreen','QT_QUICK_BACKEND':'software','QSG_RENDER_LOOP':'basic','QT_QUICK_CONTROLS_STYLE':'Basic','QT_PLUGIN_PATH':str(L/'plugins')+':/usr/lib/x86_64-linux-gnu/qt6/plugins','QML_IMPORT_PATH':str(L/'qml')+':/usr/lib/x86_64-linux-gnu/qt6/qml','QML_DISABLE_DISK_CACHE':'1','WAYLAND_DISPLAY':str(home/'no-socket'),'DISPLAY':''}
for k in ['cpp','rust']:
 exe=o/('qml-'+k);sp.run(['c++',o/(k+'.o'),o/'qml-driver.o',o/'Library.o',o/'FolderState.o',*[ob/('picker/'+n+'.o') for n in ['moc_Controller','moc_Library','moc_Preview','qrc']],*[ob/('cpp/'+n+'.cpp.o') for n in ['control-options','control-socket','src-resources','motion-timeline','media-media']],*([o/'leaf.o'] if k=='rust' else []),*libs,'-o',exe],check=True)
 hist=state/'glyphfall/picker.json'
 if hist.exists():hist.unlink()
 r=sp.run([exe,media],env=env,capture_output=True,timeout=30)
 if r.returncode:raise ValueError((r.returncode,r.stderr.decode(errors='replace')))
 (o/('qml-'+k+'.json')).write_bytes(r.stdout)
a=o/'qml-cpp.json';b=o/'qml-rust.json';assert a.read_bytes()==b.read_bytes()
rows=json.loads(a.read_text());assert rows[1]['busy'] and rows[1]['commands'][-1]==['rotation','--interval-minutes','17'] and rows[2]['interval']==17
assert ['next'] in rows[3]['commands'] and Path(rows[3]['selected']).name=='b.png'
assert rows[4]['commands'][:-1]==rows[3]['commands'] and rows[4]['commands'][-1]==['status','--json'] and Path(rows[4]['selected']).name=='a.png'
print(json.dumps(dict(steps=len(rows),controls=['interval.valueModified','next.clicked:active playlist','previous.clicked:local library'],cpp_sha256=h(a),rust_sha256=h(b),file_bytes_matched=True)))
