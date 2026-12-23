#!/usr/bin/env python3
"""Compile unchanged clock/queue bodies from the pinned C++ commit and compare."""
import fractions
import hashlib
import json
from pathlib import Path
import random
import subprocess as sp
import sys
import tempfile

ROOT=Path(__file__).resolve().parents[1]
PIN='0f116dcf5f874911bbeea8f7b94891472deda453'
SOURCE_HASH='14ad86008240167b0465ea8627c356d110ac9a549e6d884eb226b85e169a3f14'
MIN=-(2**63)

def run(argv): sp.run(argv,check=True)
def cpp_fixture(ref):
    src=sp.check_output(['git','-C',ref,'show',PIN+':media/media.cpp'])
    assert hashlib.sha256(src).hexdigest()==SOURCE_HASH
    cpp=src.decode()
    def inc(name): return (ROOT/'tests'/('oracle_'+name+'.inc')).read_text()
    driver=inc('driver').replace('/* NEXT_TIME */',
        next(line.strip() for line in cpp.splitlines() if 'time = std::max(target, queue.back().end)' in line)
        .replace('std::max(target,','std::max(stream.p->target,'))
    return (inc('head')+cpp[cpp.index('    void lookAhead()'):cpp.index('    Picture pixels()')]+
        cpp[cpp.index('    Sample sample(double target)'):cpp.index('};\n} // namespace')]+
        inc('tail')+cpp[cpp.index('Picture Decoder::at'):cpp.index('struct Stream::Impl')]+
        inc('main')+cpp[cpp.index('Picture Stream::at'):cpp.index('} // namespace gf')]+driver)

def data_for(mediafile):
    result=json.loads(sp.check_output(['ffprobe','-v','error','-select_streams','v:0','-show_streams','-show_frames',
        '-show_entries','stream=time_base,duration_ts,start_pts,r_frame_rate:frame=best_effort_timestamp,duration,pkt_duration',
        '-of','json',mediafile]))
    s=result['streams'][0]
    frames=[(int(f.get('best_effort_timestamp',MIN)),int(f.get('duration',f.get('pkt_duration',0)))) for f in result['frames']]
    rate=s['r_frame_rate']
    return (float(fractions.Fraction(s['time_base'])),int(s.get('duration_ts',MIN)),int(s.get('start_pts',MIN)),
        0 if rate=='0/0' else float(fractions.Fraction(rate)),frames)

def make_data(real):
    rng=random.Random(42100)
    data=[]
    cases=0
    clocks=0
    queues=0
    def scenario(tick,dur,start,rate,frames,times):
        nonlocal cases,clocks
        assert len(frames)
        data.append('clock '+ ' '.join(map(str,(tick,dur,start,rate,len(frames),len(times)))))
        data.extend(f'{ts} {dr}' for ts,dr in frames)
        data.append(' '.join(map(str,times)))
        cases+=len(times)
        clocks+=1
    def queue(target,frames,queries):
        nonlocal cases,queues
        data.append(f'queue {target} {len(frames)} {len(queries)}')
        data.extend(' '.join(map(str,row)) for row in frames)
        data.append(' '.join(map(str,queries)))
        cases+=len(queries)
        queues+=1
    edge=[-3,0,1e-12,.02,.0333,.07,.19,.199999989,.199999991,.2,.20000001,.23,.49,.49999999,.5,1,2.9,3,5.5,17,700.2,864.5,1e6]
    for real_fixture in real:
        scenario(*real_fixture,edge+[0,'nan','inf','-inf',1e7])
    scenario(.001,1000,3022,25.,[(3022,100),(3122,400),(3522,300),(3822,199)],edge)
    scenario(.001,MIN,MIN,25.,[(MIN,0),(0,0),(0,-3),(40,60),(20,100)],edge)
    scenario(.001,MIN,MIN,0.,[(10,0),(MIN,0),(19,0),(345,0)],edge)
    scenario(.001,1,MIN,60.,[(MIN,1)],edge+[1e8,'nan'])
    scenario(.01,MIN,MIN,0.,[(2,0),(2,0)],edge)
    for _ in range(200):
        tick=rng.choice([1/1000,1/90000,1/30,1/60,.1,1/24000,1/15360,.0125])
        start=rng.choice([MIN,0,233,9007199254740991])
        dur=rng.choice([MIN,0,1,69,1000,400000])
        rate=rng.choice([0,12,24000/1001,24,25,30,30000/1001,50,59.94,60,120])
        frames=[]
        stamp=rng.choice([MIN,-500,0,1,12564,9007199254740991,9007199254740992])
        for f in range(rng.randint(1,30)):
            frames.append((rng.choice([MIN,stamp]),rng.randint(-1,30)))
            if stamp!=MIN:
                stamp+=rng.randint(-2,50)
        scenario(tick,dur,start,rate,frames,sorted(edge+[rng.random()*10 for _ in range(40)])+[0,'nan',3200000])
    queue(0,[],[1,100,'nan','inf','-inf'])
    for i in range(1,5):
        queue(.2,[(j,j*.1,(j+1)*.1) for j in range(i)],
              [0,'nan','-inf','inf','.299999989','.299999991','.3',.65,-1,1e8])
    for _ in range(50):
        n=rng.randint(1,4)
        frames=[(i,float(i)*.098,(i+1)*.098) for i in range(n)]
        queue(rng.uniform(-1,1),frames,[rng.uniform(-1,1) for _ in range(10)]+['nan','inf','-inf'])
    return ('\n'.join(data)+'\n').encode(),cases,clocks,queues

with tempfile.TemporaryDirectory() as t:
    tmp=Path(t)
    (tmp/'oracle.cpp').write_text(cpp_fixture(sys.argv[1]))
    run(['g++','-std=c++17','-O2','-ffp-contract=off',tmp/'oracle.cpp','-o',tmp/'oracle'])
    run(['rustc','--edition=2021','-O','--crate-type=rlib','--crate-name=glyphfall_media_clock',
        '--cfg','feature="oracle-probe"',ROOT/'src/lib.rs','-o',tmp/'libglyphfall_media_clock.rlib'])
    run(['rustc','--edition=2021','-O','--crate-name=clock_probe',ROOT/'tests/probe.inc',
        '--extern','glyphfall_media_clock='+str(tmp/'libglyphfall_media_clock.rlib'),'-o',tmp/'probe'])
    real=[]
    for name in ['vfr.mp4','cfr.mkv','still.png']:
        args=['-frames:v','1','-threads','1'] if name=='still.png' else ['-t','1.2','-threads','1']
        if name=='vfr.mp4':
            args += ['-vf','select=not(mod(n\\,3))+not(mod(n\\,7))','-fps_mode','vfr','-c:v','mpeg4']
        if name=='cfr.mkv':
            args += ['-c:v','ffv1']
        run(['ffmpeg','-v','error','-f','lavfi','-i','testsrc=size=40x20:rate=30',*args,tmp/name])
        real.append(data_for(tmp/name))
    assert len(real[0][4])>5 and len(set(b[0]-a[0] for a,b in zip(real[0][4],real[0][4][1:])))>1
    assert len(real[1][4])>15 and len(real[2][4])==1
    data,records,scenarios,queues=make_data(real)
    expect=sp.check_output([tmp/'oracle'],input=data)
    actual=sp.check_output([tmp/'probe'],input=data)
    if expect!=actual:
        a=expect.splitlines()
        b=actual.splitlines()
        for i,(x,y) in enumerate(zip(a,b)):
            if x!=y: raise AssertionError(f'row {i}: expected {x!r}, got {y!r}')
        raise AssertionError(f'output line count mismatch: {len(a)} != {len(b)}')
    assert len(actual.splitlines())==records
    print(f'{PIN}: {records} exact query results across {scenarios} clock and {queues} queue scenarios')
    print('Clock includes frame identity, PTS/duration/FPS bits, still flag, holds, read/seek/conversion counts and seek timestamps.')
    print('Queue includes frame identity, target bits, remaining count and next worker time.')
    print('Three original FFmpeg fixture types (variable-frame MP4, fixed-rate MKV, PNG) plus seeded adversarial timing.')
    print('Output SHA256:',hashlib.sha256(actual).hexdigest())
