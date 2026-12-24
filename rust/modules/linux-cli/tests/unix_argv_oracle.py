#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Linux subprocess comparison against pinned C++; no display or connection to a running daemon.
Run in a fresh directory: C++ Rust --scratch DIR --assets DIR --fixture PNG --evidence FILE.
Optional private Unix peer compares actual replacement-encoded request bytes (if permitted).
"""
import argparse, hashlib, json, os, resource, socket, subprocess, sys, tempfile
from pathlib import Path

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('cpp',type=Path); p.add_argument('rust',type=Path)
    for k in ('scratch','assets','fixture','evidence'): p.add_argument('--'+k,required=True,type=Path)
    p.add_argument('--baseline',action='store_true')
    a=p.parse_args(); a.scratch.mkdir(mode=0o700)
    base=a.scratch.resolve(); runtime=base/'private'; runtime.mkdir(mode=0o700)
    invalidruntime=base/'nonexistent'
    env={k:v for k,v in os.environ.items() if k in ('PATH','LD_LIBRARY_PATH','LIBGL_DRIVERS_PATH','LIBGL_ALWAYS_SOFTWARE','EGL_PLATFORM')}
    env.update(HOME=str(base),XDG_RUNTIME_DIR=str(invalidruntime),XDG_CONFIG_HOME=str(base),XDG_CACHE_HOME=str(base),XDG_STATE_HOME=str(base),GLYPHFALL_ROOT=str(a.assets.resolve()),RUST_BACKTRACE='0',LANG='C.UTF-8',LIBGL_ALWAYS_SOFTWARE='1',LP_NUM_THREADS='1',EGL_PLATFORM='surfaceless')
    def nocore(): resource.setrlimit(resource.RLIMIT_CORE,(0,0))
    def run(exe,args,custom=None):
        r=subprocess.run([os.fsencode(exe.resolve()),*args],cwd=base,env={**env,**(custom or {})},capture_output=True,timeout=12,preexec_fn=nocore)
        return (r.returncode,r.stdout,r.stderr)
    def digest(b):return hashlib.sha256(b).hexdigest()
    def streams(t):return dict(code=t[0],stdout_sha256=digest(t[1]),stderr_hex=t[2].hex(),stderr_display=t[2].decode('utf-8','backslashreplace')[:300])
    rows=[]
    def compare(k,args,control=None):
        left=run(a.cpp,args,control); right=run(a.rust,args,control)
        rows.append(dict(case=k,argv_hex=[v.hex() for v in args],match=left==right,cpp=streams(left),rust=streams(right)))
    rawtypes=[b'\xff',b'\x80',b'\xe2\x82',b'\xc0\x80',b'\xe2\x82x',b'\xf4\x90\x80\x80',b'normal\xc3\xa9-\xff-\xef\xbf\xbd','\ue000\ue1ff🌸'.encode()+b'\xff']
    for idx,v in enumerate(rawtypes):
        for name,args in (('help-after',[v,b'--help']),('help-before',[b'--help',v]),('help-after-double-dash',[b'capture',b'--',v,b'--help']),
            ('version',[b'--version',v]),('help-over-version',[b'--version',v,b'--help']),('unknown-first',[b'unknown',v]),('byte-command',[b'cmd'+v]),
            ('byte-option',[b'status',b'--'+v]),('no-paths',[b'status',v]),('after-delimiter',[b'status',b'--',b'--'+v]),
            ('integer',[b'set',b'file',b'--fps',v]),('ignored-prior-to-unknown',[b'set',v,b'--oops']),
            ('missing-option-value',[b'capture',b'--to',b'--'+v]),('interval',[b'rotation',b'--interval-minutes',v]),
            ('enum',[b'next',b'--transition',v]),('duplicate',[b'set',v,b'--mono',b'--mono']),
            ('valid-client-path',[b'set',v]),('valid-playlist-path',[b'playlist',v]),('valid-output',[b'adjust',b'--output',v]),
            ('capture-required',[b'capture',b'--to',v]),('capture-size',[b'capture',b'--dir',b'not-created',b'--to',v,b'--size',b'80x'+v]),
            ('capture-times',[b'capture',b'--dir',b'not-created',b'--to',b'none',b'--times',b'0,'+v]),
            ('daemon-runtime-before-backend',[b'daemon',b'--backend',v])):
            compare(f'{idx:02d}/{name}',args)
    for idx,args in enumerate(([],[b'--help'],[b'--version'],[b'unknown'],[b'status',b'--version'],[b'--help','日本語 🌸'.encode()],['あ'.encode(),b'--check'])):
        compare('utf8-control/'+str(idx),args)
    assert not (base/'not-created').exists()
    # A genuine U+FFFD lookalike must never be opened in place of raw 0xFF.
    real=b'input-\xff.png'; previous=b'previous-\xfe.png'
    image=a.fixture.read_bytes()
    for f in (real,previous): (base/os.fsdecode(f)).write_bytes(image)
    (base/os.fsdecode(b'input-\xef\xbf\xbd.png')).write_bytes(b'not a PNG, deliberate decoy')
    collision='\ue000\ue1ff🌸'.encode()+b'\xff.png'
    (base/os.fsdecode(collision)).write_bytes(image)
    import shutil
    success_cases=[('native-in-out',real,[],b'output-\xfe'),('mixed-source',collision,[],b'output-\xff'),
                   ('native-from-to',real,[b'--from',previous,b'--old-time',b'0.0'],b'output-\x80'),
                   ('unused-old-options',real,[b'--old-time',b'\xff',b'--old-cols',b'\x81'],b'output-\x90')]
    for label,source,opts,directory in success_cases:
        args=[b'capture',b'--size',b'128x96',b'--cols',b'16',b'--times',b'0',b'--to',source,b'--dir',directory,*opts]
        observed=[]
        for exe in (a.cpp,a.rust):
            r=run(exe,args);target=base/os.fsdecode(directory);png=target/'000000.png'
            if r[0]==0:
                from PIL import Image
                with Image.open(png) as im: rgba=digest(im.convert('RGBA').tobytes())
                metrics=json.loads(r[1]); footprint=sorted(os.listdir(target))
                observed.append(dict(code=0,pixels_sha256=rgba,size=[128,96],samples=metrics['samples'],files=footprint,stderr=r[2].decode(errors='backslashreplace')))
            else: observed.append(streams(r))
            if target.exists(): shutil.rmtree(target)
        rows.append(dict(case=label,argv_hex=[v.hex() for v in args],match=observed[0]==observed[1] and observed[0]['code']==0,cpp=observed[0],rust=observed[1]))
    for label,args in [('missing-native-file',[b'--to',b'does-not-exist-\xff.png']),('old-time-native',[b'--to',real,b'--from',previous,b'--old-time',b'1\xfe']),('old-cols-native',[b'--to',real,b'--from',previous,b'--old-cols',b'23\xff'])]:
        compare(label,[b'capture',b'--size',b'128x96',b'--times',b'0',b'--dir',b'failures',*args])
    # Only the private test endpoint is used. Compare the original replacement-encoded wire request.
    peer_note=None
    try:
        peer=socket.socket(socket.AF_UNIX,socket.SOCK_SEQPACKET)
        peer.bind(str(runtime/'glyphfall.sock'));peer.listen(1);peer.settimeout(3)
    except OSError as exc: peer_note=dict(skipped=True,errno=exc.errno,reason=str(exc))
    else:
        for j,v in enumerate(rawtypes):
            for cmd in ((b'set',b'raw/'+v),(b'playlist',b'///raw//'+v),(b'adjust',b'--output',b'out-'+v)):
                args=list(cmd);results=[]
                for exe in (a.cpp,a.rust):
                    proc=subprocess.Popen([os.fsencode(exe.resolve()),*args],cwd=base,env={**env,'XDG_RUNTIME_DIR':str(runtime)},stdout=subprocess.PIPE,stderr=subprocess.PIPE)
                    try:
                        sock,_=peer.accept()
                        with sock:
                            sock.settimeout(2); wire=sock.recv(65536)
                            if wire: sock.send(b'{"result":true}')
                    except socket.timeout: wire=None
                    out,err=proc.communicate(timeout=5);results.append((proc.returncode,out,err,wire))
                rows.append(dict(case=f'json-peer-{j}-{os.fsdecode(args[0])}',match=results[0]==results[1] and results[0][0]==0 and bool(results[0][3]),cpp=streams(results[0]),rust=streams(results[1]),cpp_wire_hex=(results[0][3] or b'').hex(),rust_wire_hex=(results[1][3] or b'').hex()))
        peer.close();peer_note=dict(skipped=False,transport='own AF_UNIX SOCK_SEQPACKET; no external socket')
    rep=dict(checks=len(rows),matched=sum(x['match'] for x in rows),peer=peer_note,cpp_sha256=digest(a.cpp.read_bytes()),rust_sha256=digest(a.rust.read_bytes()),fixture_sha256=digest(image),rows=rows)
    a.evidence.write_text(json.dumps(rep,indent=2)+'\n');print(f"matched {rep['matched']}/{rep['checks']}; peer={peer_note}")
    if not a.baseline and rep['matched']!=rep['checks']:
        for x in rows:
            if not x['match']: print('DIFF',x['case'],x['cpp'],x['rust'])
        sys.exit(1)
if __name__=='__main__': main()
