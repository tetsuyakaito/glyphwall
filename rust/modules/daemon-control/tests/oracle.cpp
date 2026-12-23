// SPDX-License-Identifier: GPL-3.0-or-later
#include <glyphfall/control.hpp>
#include <glyphfall/policy.hpp>
#include <cmath>
#include <fstream>
#include <iostream>
#include <optional>
#include <map>
using namespace gf;
using std::string;
int quit=0;
struct Trace { Json rows=Json::array(); const Json& q; };
struct Desktop {
    Trace& t;
    unsigned i=0;
    void dispatch(int fd,int timeout){
        t.rows.push_back({"dispatch",fd,timeout});
        if(t.q.value("stop_dispatch",0u)==++i)quit=1;
    }
};
struct TestPeer {
    size_t i; Trace& t;
    void reply(Json response){t.rows.push_back({"reply",i,response.dump()});}
};
struct MockSocket {
    int fd=42; unsigned i=0; Trace& t;
    void acceptOne(auto fun) {
        auto index=i++;
        t.rows.push_back({"accept",index});
        const auto inputs=t.q.value("inputs",Json::array());
        if(index>=inputs.size()||inputs[index].is_null()) return;
        auto p=std::make_shared<TestPeer>(index,t);
        const auto& v=inputs[index];
        try {
            if(v.contains("transport_error"))throw std::runtime_error(v["transport_error"].get<string>());
            fun(p,controlOptions(v));
        }catch(const std::exception& e){p->reply({{"error",e.what()}});}
    }
};
struct MockEngine {
    Trace& t;
    std::shared_ptr<TestPeer> delayed;
    unsigned n=0;
    int tick(){
        t.rows.push_back({"tick",++n});
        if(delayed){delayed->reply({{"prepared",true}});delayed.reset();}
        auto signal=t.q.value("signal_check",0u);
        if(t.q.value("stop_tick",0u)==n)quit=1;
        return std::array<int,4>{4,1000,5,0}[(n-1)%4];
    }
    void command(std::shared_ptr<TestPeer> peer, const Options& o){
        t.rows.push_back({"command",o.command,o.paths,o.values});
        if(o.command=="stop")quit=1;
        if(o.command=="adjust")throw std::runtime_error("Engine rejected adjustment");
        if(o.command=="set"){delayed=peer;return;}
        peer->reply({{"ok",true}});
    }
};
Json loop(const Json& q){
    Trace t{Json::array(),q};
    Desktop desktop{t};
    MockSocket socket{42,0,t};
    MockEngine engine{t};
    // Simulate the asynchronous signal becoming pending at the specified
    // predicate position, without changing the loop body below.
    struct CheckQuit {
        const Json& q; unsigned i=0;
        explicit operator bool(){return quit || q.value("signal_check",0u)==++i;}
    } _check{q};
    quit=q.value("already_quit",false);
#define quit _check
#define Client std::shared_ptr<TestPeer>
#include "loop.inc"
#undef quit
#undef Client
    return t.rows;
}

const char* gpu=nullptr;
#define GL_RENDERER 1
const char* glGetString(int){return gpu;}
struct ActiveBackend {string name;string backend(){return name;}};
struct Scene {Stage state;};
struct FakeStream {bool isStill;bool still(){return isStill;}};
struct FakePlay {Path path;Settings settings;std::unique_ptr<FakeStream> stream;uint64_t id;};
struct Screen {
    std::unique_ptr<Scene> scene;
    std::unique_ptr<FakePlay> source;
    Size size;
    double fps,presentMs,position;
    uint64_t frames,late;
    std::unique_ptr<Frame> picture;
};
struct Playlist {Path directory;std::vector<int> files;size_t index;int minutes;string output;std::optional<Settings> settings;};
struct Pending {struct {Path path;} play; decltype(play)* next=&play;};
struct StatusState {
    std::map<string,Screen> screens;
    ActiveBackend display;
    bool paused,manual;
    Decision decision;
    std::unique_ptr<Pending> pending;
    uint64_t request;
    string lastError;
    Playlist playlist;
#include "status.inc"
};
Json status(const Json& q){
    StatusState st;
    st.display.name=q.value("backend",string{});
    auto g=q.value("gpu",string{});
    gpu=g.c_str();
    st.paused=q.value("paused",false);
    st.manual=q.value("manual",false);
    st.decision.reason=q.value("reason",string{});
    st.decision.unload=q.value("unloaded",false);
    st.decision.fpsCap=q.value("fps_cap",0);
    st.request=q.value("request",uint64_t{});
    st.lastError=q.value("error",string{});
    st.playlist.directory=pathFromUtf8(q.value("folder",string{}));
    st.playlist.files.resize(q.value("count",size_t{}));
    st.playlist.index=q.value("index",size_t{});
    st.playlist.minutes=q.value("minutes",0);
    st.playlist.output=q.value("playlist_output",string{});
    if(q.value("active",false))st.playlist.settings=Settings{};
    if(auto p=q.value("pending",string{});!p.empty()){
        st.pending=std::make_unique<Pending>();
        st.pending->play.path=pathFromUtf8(p);
    }
    for(const auto& [key,v]:q["screens"].items()){
        auto& s=st.screens[key];
        s.size={v.value("w",0),v.value("h",0)};
        s.fps=v.value("fps",0.0);
        s.presentMs=v.value("present",0.0);
        s.position=v.value("position",0.0);
        s.frames=v.value("frames",uint64_t{});
        s.late=v.value("late",uint64_t{});
        if(v.contains("picture")){
            s.picture=std::make_unique<Frame>();
            s.picture->pts=v["picture"].get<double>();
        }
        if(v.contains("playback")){
            const auto& p=v["playback"];
            s.source=std::make_unique<FakePlay>();
            s.source->path=pathFromUtf8(p.value("source",string{}));
            s.source->id=p.value("id",uint64_t{});
            s.source->settings=parseConfig(p["settings"]);
            if(p.contains("still"))s.source->stream=std::make_unique<FakeStream>(FakeStream{p["still"].get<bool>()});
        }
        if(v.contains("stage")){
            const auto& g=v["stage"];
            s.scene=std::make_unique<Scene>();
            s.scene->state={g.value("a",0),g.value("b",0),g.value("mix",0.f),g.value("t",0.),g.value("phase",string{})};
        }
    }
    return st.status();
}
namespace fs=std::filesystem;
Path config_file;
Path gf::xdgPath(bool){return config_file;}
Json config(const Json&q){
    config_file=pathFromUtf8(q["file"].get<string>());
    try{
        auto o=Options(q["args"].get<Args>());
#include "config.inc"
        return serializeSettings(defaults);
    }catch(const std::exception& e){return {{"error",e.what()}};}
}
int main(){
    for(string line;std::getline(std::cin,line);){
        auto q=Json::parse(line);
        auto name=q["kind"].get<string>();
        auto answer=name=="status"?status(q):name=="config"?config(q):loop(q);
        std::cout<<answer.dump()<<"\n";
    }
}
