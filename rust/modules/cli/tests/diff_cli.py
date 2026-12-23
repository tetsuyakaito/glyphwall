#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare return code and both byte streams from the pinned C++ and real Rust frontends.
Backend hooks record dispatch or path serialization rather than applying wallpapers."""
import argparse,json,os,pathlib,random,shutil,subprocess,tempfile,hashlib
from collections import Counter
P=pathlib.Path
parser=argparse.ArgumentParser()
parser.add_argument('reference',type=P)
parser.add_argument('settings',type=P)
parser.add_argument('--nlohmann-include',type=P,help='folder containing nlohmann/json.hpp')
parser.add_argument('--out',type=P)
args=parser.parse_args()
cli=P(__file__).resolve().parents[1]
ref=args.reference.resolve();sett=args.settings.resolve()
pin='0f116dcf5f874911bbeea8f7b94891472deda453'
assert subprocess.check_output(['git','-C',ref,'rev-parse','HEAD'],text=True).strip()==pin
def run(cmd,**kw):return subprocess.run(cmd,check=True,**kw)
with tempfile.TemporaryDirectory(prefix='glyphwall-cli-diff-') as tmp:
 t=P(tmp); (t/'src').mkdir();(t/'bin').mkdir();(t/'empty').mkdir()
 cpp=t/'bin'/'glyphfall-cpp';rs=t/'bin'/'glyphfall-rust'
 run(['g++','-std=c++20','-O1','-DGF_VERSION="1.0.3"','-DGF_ROOT="/example/source"',
 '-I'+str(ref/'include'),*(['-I'+str(args.nlohmann_include.resolve())] if args.nlohmann_include else []),
 ref/'src/main.cpp',ref/'src/resources.cpp',ref/'control/options.cpp',cli/'tests/oracle/cpp_dispatch.cpp','-o',cpp])
 (t/'Cargo.toml').write_text('[package]\nname="glyphwall-cli-probe"\nversion="0.1.0"\nedition="2021"\n[dependencies]\nglyphwall-cli={path='+json.dumps(str(cli))+'}\nglyphwall-settings={path='+json.dumps(str(sett))+'}\n')
 shutil.copyfile(cli/'tests/oracle/rust_dispatch.rs',t/'src/main.rs')
 run(['cargo','build','--offline','--manifest-path',t/'Cargo.toml','--target-dir',t/'target'])
 shutil.copyfile(t/'target/debug/glyphwall-cli-probe',rs);rs.chmod(0o755)
 base=os.environ.copy();base.pop('GLYPHFALL_ROOT',None);base['LC_ALL']='C'
 issues=[];counts=Counter();dig=hashlib.sha256()
 def check(cat,av,env=None):
  pre=(base|env) if env else base
  def result(x):
   p=subprocess.run([x,*av],cwd=t/'empty',capture_output=True,env=pre,timeout=3)
   return (p.returncode,p.stdout,p.stderr)
  c,r=result(cpp),result(rs)
  if c!=r:issues.append([cat,av,[c[0],repr(c[1]),repr(c[2])],[r[0],repr(r[1]),repr(r[2])]])
  counts[cat]+=1
  dig.update(json.dumps([cat,av,c[0],c[1].decode(errors="replace").replace(str(t),"<tmp>"),c[2].decode(errors="replace").replace(str(t),"<tmp>")],ensure_ascii=False).encode()+b'\n')
 for av in [[],['--version'],['--version','extra'],['bad','--help'],['--version','--help'],['set','--','--help'],['daemon','--help'],['status','--version'],['-h'],['']]:check('precedence',av)
 commands={'capture':[],'daemon':[],'adjust':[],'set':['a'],'playlist':['b'],'next':[],'prev':[],'rotation':['--interval-minutes','3'],'status':[],'pause':[],'resume':[],'toggle':[],'stop':[],'retry':[]}
 options=[['--mono'],['--color'],['--no-spaces'],['--spaces'],['--json'],['--replay'],['--restore'],['--bench'],['--old-mono'],['--fit','cover'],['--transition','wipe'],['--direction','right-to-left'],['--duration-ms','1234'],['--cols','auto'],['--start-cols','80'],['--max-cols','200'],['--seed','-0'],['--fps','080'],['--interval-minutes','0'],['--output','Display 1'],['--to','./α.mp4'],['--from','./x'],['--times','0,1.5'],['--dir','/tmp/y'],['--seconds','3.5'],['--size','800x600'],['--old-cols','30'],['--old-time','0'],['--backend','wayland'],['--invalid']]
 for c,paths in commands.items():
  check('command',[c]+paths)
  for opt in options:check('option-by-command',[c]+opt+paths)
 for path in ['a b','./','./a','a//b','a/b/','a//.//b/../c///','///','//two///slashes','🦀/日本語.png','"space".png','line\nnew.png','..','--mono','-','',r'A\B']:
  for c in ['set','playlist']:check('path',[c,'--',path])
 for path in ['','relative/root','/custom/α','/a//b///']:
  for c in ['capture','daemon']:check('resource-override',[c],{'GLYPHFALL_ROOT':path})
 (t/'shaders/ascii').mkdir(parents=True);(t/'shaders/ascii/analyze.comp').touch()
 for c in ['capture','daemon']:check('installed-layout',[c])
 rng=random.Random(18551)
 for _ in range(250):
  c=rng.choice(['set','playlist','adjust','next','prev','capture','daemon','status','rotation'])
  subset=rng.sample(options,rng.randrange(0,6))
  check('mixed-options',[c]+sum(subset,[])+commands[c])
 result=dict(reference=pin,tests=sum(counts.values()),counts=dict(counts),mismatches=len(issues),oracle_transcript_sha256=dig.hexdigest(),issues=issues[:10],scope='Linux UTF-8 CLI process entry and option parser, dispatch and argument forwarding. Capture, daemon and IPC backends are test probes, not exercised.')
 doc=json.dumps(result,indent=2,ensure_ascii=False);print(doc)
 if args.out:args.out.write_text(doc+'\n')
 if issues:raise SystemExit(1)
