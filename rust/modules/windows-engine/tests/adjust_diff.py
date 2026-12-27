#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import argparse, hashlib, json, os, random, subprocess, tempfile
from pathlib import Path

HERE=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser()
p.add_argument('reference',type=Path)
p.add_argument('json_include',type=Path)
p.add_argument('--target-dir',type=Path,default=HERE/'target')
a=p.parse_args()
reference=a.reference.resolve()
PIN='0f116dcf5f874911bbeea8f7b94891472deda453'
if subprocess.check_output(['git','-C',reference,'rev-parse','HEAD'],text=True).strip()!=PIN:
    raise ValueError('Wrong reference revision')
source=subprocess.check_output(['git','-C',reference,'show',f'{PIN}:src/daemon.cpp'],text=True)
adjust=source[source.index('    void adjust('):source.index('    void select(Client')]
oracle=r'''
#include <glyphfall/app.hpp>
#include <iostream>
#include <map>
#include <optional>
#include <stdexcept>
using namespace gf;
namespace gf {
struct Renderer::Impl {};
Renderer::Renderer(const Path&) : p(std::make_unique<Impl>()) {}
Renderer::~Renderer() = default;
}
struct Playback { Settings settings; };
struct SceneMock {
    unsigned* iterations;
    bool fail;
    std::optional<Settings>* changed;
    std::unique_ptr<Renderer> prepare(Picture, Settings) const {
        ++*iterations;
        if(fail) throw std::runtime_error("prepare rejected");
        return std::make_unique<Renderer>("");
    }
    void handoff(std::unique_ptr<Renderer>, Settings draw){*changed=draw;}
};
struct Screen{
    std::shared_ptr<Playback> source;
    std::unique_ptr<SceneMock> scene;
    Picture picture;
    bool dirty=false;
    int due=0,transitionOrigin=0;
};
struct Daemon{
    std::map<std::string, Screen> screens;
    struct P {std::optional<Settings> settings;std::string output;}playlist;
    bool pending=false,paused=false;
    std::shared_ptr<Playback> common;
    std::string lastError;
    int now(){return paused?1:9;}
'''+adjust+r'''
};
int main(){
 for(std::string line;std::getline(std::cin,line);){
    auto q=Json::parse(line);Daemon d;
    d.pending=q.at("pending").get<bool>();d.paused=q.at("paused").get<bool>();
    unsigned n=0;std::optional<Settings> changed;
    auto& s=d.screens["Primary display"];
    if(q.at("active").get<bool>()){
        s.source=std::make_shared<Playback>(Playback{parseConfig(q.at("old"))});
        d.common=s.source;
        if(q.at("scene").get<bool>()) s.scene=std::make_unique<SceneMock>(SceneMock{&n,q.at("fail").get<bool>(),&changed});
    }
    Options o({"adjust"});
    o.values=q.at("patch");o.values["output"]=q.at("output");
    std::string err;
    try {d.adjust(o);}catch(const std::exception& e){err=e.what();}
    std::cout<<Json({{"current",s.source?serializeSettings(s.source->settings):Json(nullptr)},
      {"prepare", n},{"draw",changed?serializeSettings(*changed):Json(nullptr)},
      {"error",err}}).dump()<<'\n';
 }
}
'''
rng=random.Random(412)
keys={
    'transition':['fall','wipe','none'],'direction':['left-to-right','right-to-left'],
    'fit':['cover','contain'],'duration-ms':[0,1,2,4231,5000,60000],
    'start-cols':[8,15,80,200,1024],'max-cols':[8,15,80,200,1024],
    'cols':[8,15,80,200,1024],'fps':[1,12,24,60,240],'seed':[0,42,91,2147483647],
    'mono':[False,True],'spaces':[False,True],
}
known=dict(transition='wipe',direction='right-to-left',fit='contain',mono=True,spaces=True,
    cols=256,fps=60,seed=923)
edits={**keys,'cols':[*keys['cols'],'auto'],'color':[False,True],'no-spaces':[False,True]}
fixtures=[]
def add(active=True,pending=False,paused=False,scene=True,fail=False,output='',old=None,patch=None):
    fixtures.append(dict(active=active,pending=pending,paused=paused,scene=scene,fail=fail,output=output,
       old=known if old is None else old,patch={} if patch is None else patch))
for state in range(32):
 for output in ['','Primary display','other']:
  for key,values in edits.items():
   for value in values:
    add(*(bool(state&(1<<i)) for i in range(5)),output=output,patch={key:value})
for i in range(16000):
 old={k:rng.choice(v) for k,v in keys.items() if rng.randrange(2)}
 patch={k:rng.choice(v) for k,v in edits.items() if rng.randrange(4)==0}
 add(active=rng.random()>.05,pending=rng.random()<.08,paused=rng.random()<.33,
     scene=rng.random()>.05,fail=rng.random()<.13,
     output=rng.choice(['','','','Primary display','secondary']),old=old,patch=patch)
 add(old=old,patch=patch)
data=''.join(json.dumps(v,separators=(',',':'))+'\n' for v in fixtures).encode()
with tempfile.TemporaryDirectory() as d:
 d=Path(d)
 f=d/'oracle.cpp'
 f.write_text(oracle)
 options=d/'options.cpp'
 options.write_bytes(subprocess.check_output(['git','-C',reference,'show',f'{PIN}:control/options.cpp']))
 subprocess.run([os.environ.get('CXX','c++'),'-std=c++20','-O2',f,options,'-I',reference/'include',
    '-I',a.json_include.resolve(),'-o',d/'oracle'],check=True)
 subprocess.run(['cargo','build','--offline','--locked','--release','--manifest-path',HERE/'Cargo.toml',
    '--example','adjust','--target-dir',a.target_dir.resolve()],check=True)
 original=[json.loads(l) for l in subprocess.check_output([d/'oracle'],input=data).splitlines()]
 converted=[json.loads(l) for l in subprocess.check_output([a.target_dir/'release/examples/adjust'],input=data).splitlines()]
 if len(original)!=len(fixtures) or len(converted)!=len(fixtures):
    raise ValueError("Output length mismatch")
 for case,a,b in zip(fixtures,original,converted):
    if a!=b: raise ValueError((case,a,b))
 print(json.dumps(dict(pinned=PIN,cases=len(fixtures),fields_per_case=4,
    committed=sum(v['draw'] is not None for v in original),
    errors={e:sum(v['error']==e for v in original) for e in sorted({v['error'] for v in original} - {''})},
    adjust_source_sha256=hashlib.sha256(adjust.encode()).hexdigest()),indent=2))
