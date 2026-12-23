#!/usr/bin/env python3
"""Compile functions from the pinned C++ git object and compare raw output bytes."""
from pathlib import Path
import subprocess as sp, tempfile, itertools as it, hashlib, os, sys, random
root=Path(__file__).resolve().parents[1]
pin='0f116dcf5f874911bbeea8f7b94891472deda453'
ref=Path(sys.argv[1])
def run(args,**kw): return sp.run(args,check=True,**kw)
src=sp.check_output(['git','-C',ref,'show',pin+':media/media.cpp'])
assert hashlib.sha256(src).hexdigest()=='14ad86008240167b0465ea8627c356d110ac9a549e6d884eb226b85e169a3f14'
s=src.decode()
o=s[s.index('void orient('):s.index('// A decoded frame is shared')]
p=s.index('        if (frame->alpha_mode ==')
alpha=s[p:s.index('#endif',p)]
with tempfile.TemporaryDirectory() as tmp:
    tmp=Path(tmp)
    (tmp/'oracle.cpp').write_text((root/'tests/oracle_head.inc').read_text()+o+
        'void unpremultiply(std::shared_ptr<Frame>& out, AVFrame* frame){const size_t bytes=out->rgba.size();\n'+alpha+'}\n'+(root/'tests/oracle_tail.inc').read_text())
    run(['g++','-std=c++17','-O2',tmp/'oracle.cpp','-o',tmp/'oracle'])
    run(['rustc','--edition=2021','-O','--crate-type','rlib','--crate-name','glyphfall_media_postprocess',root/'src/lib.rs','-o',tmp/'libglyphfall_media_postprocess.rlib'])
    run(['rustc','--edition=2021','-O',root/'tests/probe.rs','--extern','glyphfall_media_postprocess='+str(tmp/'libglyphfall_media_postprocess.rlib'),'-o',tmp/'candidate'])
    # Decode an actual local FFV1 file before passing RGBA through both transformations.
    run(['ffmpeg','-v','error','-f','lavfi','-i','testsrc=size=32x18:rate=1','-frames:v','1','-c:v','ffv1','-threads','1',tmp/'test.mkv'])
    run(['ffmpeg','-v','error','-i',tmp/'test.mkv','-frames:v','1','-threads','1','-f','rawvideo','-pix_fmt','rgba',tmp/'frame.rgba'])
    assert (tmp/'frame.rgba').stat().st_size == 32*18*4
    identity=(65536,0,0,65536); rotate=(0,-65536,65536,0)
    cases=[]
    for axes in it.product((-1,0,1), repeat=4):
        mat=tuple(x*65536 for x in axes)
        for w,h in [(1,1),(1,7),(9,1),(17,13),(32,18)]:
            for fs,cs,fm,cm in [(36,36,mat,rotate),(35,36,identity,mat),(-1,64,identity,mat),(12,0,mat,rotate)]:
                for prem in [0,1]:
                    cases.append((w,h,prem,fs,cs,int((w,h)==(32,18)),11,7,*fm,*cm))
    for fs,cs in it.product((-1,0,1,35,36,37,64),repeat=2):
        cases.append((13,17,1,fs,cs,0,16,15,*rotate,*identity))
    cases.extend([(256,256,j,36,36,0,5,3,*rotate,*identity) for j in (0,1)])
    rng=random.Random(98347);axes=[(-2**31,-65536,-1,0,1,65536,2**31-1)]*4
    for _ in range(500):
        fm=[rng.choice(a) for a in axes];cm=[rng.choice(a) for a in axes]
        cases.append((5,2,rng.randrange(2),rng.choice([-1,34,36]),rng.choice([-1,35,36]),0,7,11,*fm,*cm))
    data=''.join(' '.join(map(str,row))+'\n' for row in cases).encode()
    original=sp.check_output([tmp/'oracle',tmp/'frame.rgba'],input=data)
    candidate=sp.check_output([tmp/'candidate',tmp/'frame.rgba'],input=data)
    assert original==candidate, 'C++ and Rust results differ'
    at=0;good=0;bad=0;pix=0
    for row in cases:
        if original[at]:
            good+=1; pix+=row[0]*row[1]; at+=1+4+4+8+4*row[0]*row[1]
        else: bad+=1; at+=1
    assert at==len(original)
    print(f'Pin {pin}; {len(cases)} cases; {good} outputs with {pix} RGBA pixels; {bad} expected invalid-matrix errors; dimensions, SAR bits and all output RGBA bytes match.')
    print('Includes actual FFmpeg-decoded test frame, all 81 sign patterns, per-frame versus coded metadata precedence, every channel/alpha pair, and 500 seeded arbitrary signed coefficients.')
    print('Output SHA256:',hashlib.sha256(original).hexdigest())
