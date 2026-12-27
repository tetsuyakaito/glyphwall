#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import argparse,hashlib,json,os,random,subprocess,tempfile
from pathlib import Path
p=argparse.ArgumentParser()
p.add_argument('reference',type=Path)
p.add_argument('nlohmann_include',type=Path)
p.add_argument('--target-dir',type=Path)
a=p.parse_args()
pin='0f116dcf5f874911bbeea8f7b94891472deda453'
assert subprocess.check_output(['git','-C',a.reference,'rev-parse','HEAD'],text=True).strip()==pin
source=subprocess.check_output(['git','-C',a.reference,'show',f'{pin}:src/daemon.cpp'],text=True)
start=source.index('    void save() const')
save_list=source[start:source.index('\n};',start)]
start=source.index('    static Json fileNames')
save_session=source[start:source.index('#ifdef _WIN32\n    void restoreSession',start)]
oracle=r'''
#include <glyphfall/app.hpp>
#include <iostream>
#include <map>
#include <optional>
using namespace gf;
Json saved;
Path xdgPath(bool state){return state?"archive/playlist.json":"archive/config.json";}
void writeState(const Path& path,const Json& value){
    saved[path.filename()=="session.json"?"session":"playlist"]=value;
}
struct Playlist {
    Path directory;
    std::vector<Path> files;
    size_t index=0;
    int minutes=0;
    std::optional<Settings> settings;
    std::vector<size_t>order;
    size_t position=0;
'''+save_list+r'''
};
struct Playback{Path path;Settings settings;};
struct Screen{std::shared_ptr<Playback> source;};
struct Engine{
    std::map<std::string,Screen>screens;
    std::shared_ptr<Playback>common;
    Playlist playlist;
    bool manual=false;
    std::string lastError;
#define _WIN32
'''+save_session+r'''
#undef _WIN32
};
int main(){
  for(std::string line;std::getline(std::cin,line);){
    auto q=Json::parse(line);
    saved={{"session",nullptr},{"playlist",nullptr}};
    Engine engine;
    engine.manual=q.at("manual").get<bool>();
    Playlist& deck=engine.playlist;
    deck.directory=q.at("directory").get<std::string>();
    for(const auto& name : q.at("files"))deck.files.push_back(deck.directory/name.get<std::string>());
    deck.index=q.at("index").get<size_t>();
    deck.minutes=q.at("minutes").get<int>();
    deck.order=q.at("history").get<std::vector<size_t>>();
    deck.position=q.at("position").get<size_t>();
    auto settings=parseConfig(q.at("settings"));
    if(q.at("playlist").get<bool>())deck.settings=settings;
    if(q.at("active").get<bool>()){
        auto p=std::make_shared<Playback>(Playback{q.at("source").get<std::string>(),settings});
        engine.screens["Primary display"].source=p;
    }
    if(!deck.files.empty())deck.save();
    engine.saveSession();
    std::cout<<saved.dump()<<'\n';
  }
}
'''
root=Path(__file__).resolve().parents[1]
target=a.target_dir.resolve() if a.target_dir else root/'target'
rng=random.Random(775)
names=['Rain 1.PNG','Japanese 月.mp4','red-fish.webp','My clip 2.mkv','glyphs.jpeg','海馬.webm','still.jpg']
cases=[]
for i in range(12000):
 n=rng.randrange(len(names)+1)
 files=rng.sample(names,n)
 playlist=bool(n and rng.randrange(2))
 index=rng.randrange(n) if n else 0
 order=list(range(n));rng.shuffle(order)
 position=order.index(index) if n else 0
 directory=rng.choice(['C:/Wallpapers','C:/Users/Example/壁紙','D:/Glyphfall Folder'])
 settings={k:rng.choice(v) for k,v in {
    'transition':['none','wipe','fall'],'duration-ms':[0,1,5000,60000],'start-cols':[8,80,1024],
    'cols':[90,160,1024],'max-cols':[80,200,1024],'fit':['cover','contain'],
    'direction':['right-to-left','left-to-right'],'mono':[True,False],'spaces':[True,False],
    'seed':[0,42,2147483647],'fps':[1,23,60,240]
 }.items() if rng.randrange(2)}
 cases.append(dict(directory=directory,files=files,index=index,minutes=rng.choice([0,1,10,525600]) if playlist else 0,
       active=bool(rng.randrange(2)),manual=bool(rng.randrange(2)),playlist=playlist,settings=settings,
       position=position,history=order,source=directory+'/'+(files[index] if n else 'plain.png')))
data=''.join(json.dumps(q,ensure_ascii=False,separators=(',',':'))+'\n' for q in cases).encode()
with tempfile.TemporaryDirectory() as t:
 t=Path(t)
 (t/'oracle.cpp').write_text(oracle)
 (t/'options.cpp').write_bytes(subprocess.check_output(['git','-C',a.reference,'show',f'{pin}:control/options.cpp']))
 subprocess.run([os.environ.get('CXX','c++'),'-std=c++20','-O2',t/'oracle.cpp',t/'options.cpp',
    '-I',a.reference/'include','-I',a.nlohmann_include,'-o',t/'oracle'],check=True)
 subprocess.run(['cargo','build','--offline','--locked','--release','--manifest-path',root/'Cargo.toml',
    '--example','state_shape','--target-dir',target],check=True)
 original=subprocess.check_output([t/'oracle'],input=data)
 rust=subprocess.check_output([target/'release/examples/state_shape'],input=data)
 if original!=rust:
    for c,l,r in zip(cases,original.splitlines(),rust.splitlines()):
        if l!=r:raise ValueError((c,l,r))
    raise ValueError("output length mismatch")
 assert len(original.splitlines())==len(cases)
 print(json.dumps(dict(pinned=pin,cases=len(cases),
    session_records=sum(c['active'] for c in cases),playlist_records=sum(bool(c['files']) for c in cases),
    original_fragments_sha256=hashlib.sha256((save_list+save_session).encode()).hexdigest(),
    json_bytes_sha256=hashlib.sha256(original).hexdigest()),indent=2))
