// SPDX-License-Identifier: GPL-3.0-or-later
#include <glyphfall/app.hpp>
#include <algorithm>
#include <chrono>
#include <fstream>
#include <random>
#include <unistd.h>
#include <iostream>
#include <map>
#include <optional>
#include <numeric>
#include <set>
using namespace gf;
#define Renderer MockRenderer
using std::string;
namespace fs=std::filesystem;
struct Clock{
    using duration=std::chrono::nanoseconds;
    using time_point=std::chrono::time_point<Clock>;
    static inline int64_t ticks;
    static time_point now(){return time_point(duration(ticks));}
};
using Time=Clock::time_point;
double seconds(Time a,Time b){return std::chrono::duration<double>(b-a).count();}
int64_t ticks(Time t){return t.time_since_epoch().count();}
static Json trace;
static uint64_t serial;
static bool stall,broken,opening;
static int reject_width;
static int64_t prepare_cost_ns,scene_cost_ns,handoff_cost_ns;
struct Peer{
    size_t id;
    void reply(Json data){trace.push_back({"reply",id,data});}
};
using Client=std::shared_ptr<Peer>;
struct Stream{
    uint64_t id;
    explicit Stream(const Path& p){
        trace.push_back({"open",utf8(p)});
        if(opening)throw std::runtime_error("Mock open failed");
        id=++serial;
    }
    string error(){return broken?"Mock decode failed":"";}
    Picture at(double sec){
        trace.push_back({"frame",id,sec});
        if(stall)return {};
        auto frame=std::make_shared<Frame>();frame->pts=double(id);return frame;
    }
};
struct Renderer{};
struct FakeMotion{};
struct Scene{
    Size size;
    Scene(const Path&,FakeMotion&,Size n):size(n){
        Clock::ticks+=scene_cost_ns;
        trace.push_back({"new",{size.w,size.h}});
    }
    std::unique_ptr<Renderer> prepare(Picture frame,Settings draw){
        Clock::ticks+=prepare_cost_ns;
        trace.push_back({"prepare",{size.w,size.h},frame?Json(uint64_t(frame->pts)):Json{},serializeSettings(draw)});
        if(size.w==reject_width)throw std::runtime_error("Mock prepare failed");
        return std::make_unique<Renderer>();
    }
    void handoff(std::unique_ptr<Renderer>,Settings draw){
        Clock::ticks+=handoff_cost_ns;
        trace.push_back({"handoff",{size.w,size.h},serializeSettings(draw)});
    }
};
struct Playback{
    Path path;
    Settings settings;
    std::shared_ptr<Stream> stream;
    Time origin;
    uint64_t id;
};
struct Screen{
    std::unique_ptr<Scene> scene;
    std::shared_ptr<Playback> source;
    Time due{},shown{},transitionOrigin{};
    Size size;
    bool dirty=false;
    Picture picture;
};
struct Output{string name;Size size;};
static Path state_file;
static std::mt19937 test_rng(93811);
static Path xdgPath(bool){return state_file;}
#include "persist.inc"
#include "playlist.inc"
struct Request{
    std::shared_ptr<Playback> next;
    string output;
    Client reply;
    std::unique_ptr<Playlist> playlist;
};
struct Engine{
    Path root;
    FakeMotion motion;
    Settings defaults;
    std::map<string,Screen> screens;
    std::shared_ptr<Playback> common;
    std::unique_ptr<Request> pending;
    string lastError;
    Playlist playlist;
    uint64_t request=0;
    bool paused=false,manual=false;
    Time frozen{},rotateAt{};
    std::unique_ptr<Playlist> retry;
    size_t failedSteps=0;
    void saveSession(){}
#include "engine.inc"
    static Json folder(const Playlist* p){
        if(!p)return nullptr;
        Json settings=p->settings?serializeSettings(*p->settings):Json{};
        return {utf8(p->directory),p->files,p->index,p->order,p->position,p->minutes,settings,p->output};
    }
    static Json playback(const std::shared_ptr<Playback>& p){
        if(!p)return nullptr;
        return {utf8(p->path),serializeSettings(p->settings),p->stream->id,ticks(p->origin),p->id};
    }
    Json snapshot(){
        Json out=Json::array();
        for(auto&[name,s]:screens)
            out.push_back({name,{s.size.w,s.size.h},s.scene?Json{s.scene->size.w,s.scene->size.h}:Json{},
                playback(s.source),ticks(s.due),ticks(s.shown),ticks(s.transitionOrigin),s.dirty,
                s.picture?Json(uint64_t(s.picture->pts)):Json{}});
        return {{"screens",out},{"common",playback(common)},
            {"pending",pending?Json{pending->output,playback(pending->next),pending->reply?Json(pending->reply->id):Json{},folder(pending->playlist.get())}:Json{}},
            {"request",request},{"last_error",lastError},{"paused",paused},{"frozen",ticks(frozen)},{"manual",manual},
            {"rotation",ticks(rotateAt)},{"minutes",playlist.minutes},
            {"playlist",playlist.settings?serializeSettings(*playlist.settings):Json{}},{"playlist_out",playlist.output},{"retry",folder(retry.get())},
            {"failed_steps",failedSteps},{"deck",{utf8(playlist.directory),playlist.files,playlist.index,playlist.order,playlist.position}}};
    }
};
Json run(const Json& input,const Path& default_state){
    Engine e;
    state_file=default_state;
    test_rng.seed(93811);
    try{e.playlist.restore();}catch(const std::exception& exc){e.lastError=exc.what();}
    serial=0;stall=broken=opening=false;reject_width=-1;
    auto out=Json::array();
    size_t i=0;
    for(const auto& op:input){
        trace=Json::array();
        Clock::ticks=op.value("t",int64_t{});
        prepare_cost_ns=op.value("prepare_ns",int64_t{});
        scene_cost_ns=op.value("scene_ns",int64_t{});
        handoff_cost_ns=op.value("handoff_ns",int64_t{});
        Json error,event;
        try{
            auto command=op.value("op",string{});
            if(command=="outputs"){
                std::vector<Output> outputs;
                for(auto& o:op["outputs"]){
                    auto s=o[1].get<std::array<int,2>>();
                    outputs.push_back({o[0].get<string>(),{s[0],s[1]}});
                }
                e.updateOutputs(outputs);
            }else if(command=="set"||command=="playlist"||command=="next"||command=="prev"||command=="adjust"||command=="rotation"){
                auto options=Options(op["args"].get<Args>());
                if(command=="adjust")e.adjust(options);
                else if(command=="rotation")e.rotation_cmd(options);
                else e.select(op.value("quiet",false)?nullptr:std::make_shared<Peer>(i),options);
            }else if(command=="tick")event=e.tick_rotation();
            else if(command=="restore"){
                state_file=op.contains("file")?pathFromUtf8(op["file"].get<string>()):default_state;
                try{e.playlist.restore();}catch(const std::exception& exc){e.lastError=exc.what();}
            }else if(command=="saved"){
                std::ifstream f(default_state);
                if(f)f>>event;
            }else if(command=="reload"){
                e=Engine{};
                serial=0;stall=broken=opening=false;reject_width=-1;
                test_rng.seed(93811);state_file=default_state;
                try{e.playlist.restore();}catch(const std::exception& exc){e.lastError=exc.what();}
            }else if(command=="prepare")e.prepare();
            else if(command=="pause"){
                auto action=op["command"].get<string>();
                e.manual=action=="toggle"?!e.manual:action=="pause";
                e.pause(e.manual);
            }else if(command=="cancel")e.cancel(op["reason"].get<string>());
            else if(command=="fixture"){
                stall=op.value("stall",false);
                broken=op.value("error",false);
                opening=op.value("open",false);
                reject_width=op.value("reject",-1);
            }else if(command=="seed"){
                e.playlist.minutes=2;e.playlist.settings=Settings{};
                e.playlist.output=op["output"].get<string>();e.rotateAt=Clock::now();
                e.lastError="Previous failure";
            }else if(command=="drop_scene"){
                auto result=e.screens.find(op["output"].get<string>());
                if(result!=e.screens.end())result->second.scene.reset();
            }
        }catch(const std::exception& exc){error=exc.what();}
        out.push_back({error,e.snapshot(),trace,event});
        i++;
    }
    return out;
}
int main(int argc,char** argv){
    const Path base=argc>1?argv[1]:"target";
    size_t i=0;
    for(string line;std::getline(std::cin,line);)std::cout<<run(Json::parse(line),base/("state-"+std::to_string(i++)+".json")).dump()<<"\n";
}
