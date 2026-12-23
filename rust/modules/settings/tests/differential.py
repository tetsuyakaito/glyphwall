#!/usr/bin/env python3
"""Test exact success values, errors, ordering and IEEE bits vs original C++."""
import argparse, collections, json, math, pathlib, random, struct, subprocess
p=argparse.ArgumentParser()
p.add_argument('oracle');p.add_argument('windows_oracle');p.add_argument('rust')
p.add_argument('--stress',action='store_true')
a=p.parse_args(); r=random.Random(773914)
data=[]
def add(kind,*args):
    data.append(json.dumps([kind,*args],ensure_ascii=False,allow_nan=False))
base={'duration-ms':6000,'cols':88,'seed':312,'mono':True,'spaces':True,'direction':'right-to-left','fit':'contain','transition':'wipe'}
for obj in [None,True,[],4,-0.0,'',{},base,{'cols':'auto'}, {'BAD':None, 'cols':'auto'}, {'fit':'bad','aa':'x'}, {'seed':2,'z':''}, {'fps':1,'cols':1024}, {'no-spaces':True}, {'color':False}]:
    add('config',obj);add('overlay',base,obj)
for k,lo,hi in [('duration-ms',0,60000),('cols',8,1024),('start-cols',8,1024),('max-cols',8,1024),('fps',1,240),('seed',0,2147483647)]:
    for v in [lo-1,lo,lo+1,hi-1,hi,hi+1,str(lo),str(hi),'-0',0.0,1.0,'01','+1','\x001',' 1','1 ','1e2','1.5','auto',None,True,[],{},[1,False,1e-14],{'ℕ':'含"\u0001'},18446744073709551616,300000000000000000000000000000000000]:
        add('config',{k:v});add('overlay',base,{k:v})
for k in ['transition','direction','fit','mono','color','spaces','no-spaces','unrelated']:
    for v in ['fall','wipe','none','left-to-right','right-to-left','cover','contain','true','false','True','0',0,1,False,True,None, {},[1,2]]:
        add('config',{k:v});add('overlay',base,{k:v})
for k in ['integer','number']:
    for s in ['.5','5.','-.2','+0','+.3','1e2','1e+2','2e-324','3e-324','1e-323','0e-9999','1e9999','1e-9999','Infinity','NaN','0x1p2','--3','+2','0','-0','-0.0','1 2','12\x00garbage',' 12','12 ','1_0','１２','',str(2**31),str(-2**31),'00000000000000000000000001']:
        add(k,s,-2**31,2**31-1)
cmds='capture set playlist next prev daemon adjust status rotation pause resume stop toggle retry missing'.split()
names='transition duration-ms start-cols cols max-cols direction fps seed fit mono color spaces no-spaces replay json bench old-mono restore from to dir size times seconds old-time old-cols backend output interval-minutes unknown --'.split()
values=['p','--','--mono','true','false','8','9','x','123','0',' 1','','fall','auto','right-to-left','525600','--bad','-1']
for os in ['args','windows']:
    add(os,[])
    for c in cmds:
        path=['photo with spaces.jpg'] if c in ('set','playlist') else []
        for name in names:
            for tail in [[],['3'],['--'+name],['x','--'+name,'y']]:
                add(os,[c,*path,'--'+name,*tail])
        for tail in [[],['--','-leading'],['--mono','--color'],['--spaces','--no-spaces'],['--max-cols','7'],['-1'],['--cols','auto','--mono']]:
            add(os,[c,*path,*tail])
    n=2200
    for _ in range(n):
        c=r.choice(cmds); row=[c]
        if c in ('set','playlist') and r.random()<.7:row.append(r.choice(['カナ','ab cd','p','--','--ab']))
        for _ in range(r.randrange(0,6)):
            if r.random()<.85:row.append('--'+r.choice(names))
            if r.random()<.65:row.append(r.choice(values))
        add(os,row)
if a.stress:
    fl=[math.ldexp(1.0,i) for i in range(-1074,1024)]
    fl.extend(f for _ in range(60000) if math.isfinite(f:=struct.unpack('>d',r.randbytes(8))[0]))
    for f in fl:add('config',{'seed':f})
    data.extend(['["config",{"seed":-0}]','["config",{"seed":1e-999}]'])
def probe(path,rows):
    proc=subprocess.run([path],text=True,input='\n'.join(rows)+'\n',stdout=subprocess.PIPE,check=True)
    return [json.loads(s) for s in proc.stdout.splitlines()]
bad=0; counts=collections.Counter()
for name, oracle in [('linux',a.oracle),('windows',a.windows_oracle)]:
    cases=[x for x in data if x.startswith('["windows"')==(name=='windows')]
    for start in range(0,len(cases),10000):
        batch=cases[start:start+10000];lhs=probe(oracle,batch);rhs=probe(a.rust,batch)
        assert len(batch)==len(lhs)==len(rhs)
        for case,c,s in zip(batch,lhs,rhs):
            counts[json.loads(case)[0]]+=1
            if c!=s:
                if bad<10: print('DIFF',case,c,s)
                bad+=1
print(f'{sum(counts.values())} cases, {bad} mismatches',dict(counts))
raise SystemExit(bool(bad))
