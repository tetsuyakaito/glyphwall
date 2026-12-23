// SPDX-License-Identifier: GPL-3.0-or-later
#include <glyphfall/app.hpp>
#include <glyphfall/media.hpp>
#include <glyphfall/scene.hpp>
#include <glyphfall/offscreen.hpp>
#include <algorithm>
#include <chrono>
#include <fstream>
#include <iostream>
#include <map>
#include <optional>
#include <numeric>
#include <set>
using namespace gf;
#define Stream SyncStream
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
struct Peer {
    size_t id;
    void reply(Json data) { trace.push_back(data); }
};
using Client = std::shared_ptr<Peer>;
struct SyncStream {
    Decoder decoder;
    explicit SyncStream(const Path& p):decoder(p){}
    string error(){return {};}
    Picture at(double sec){return decoder.at(sec);}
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
struct Playlist{
    int minutes=0;
    string output;
    std::vector<Path> files;
    std::optional<Settings> settings;
    std::vector<size_t> order;
    size_t index=0,position=0;
    void openAt(const Path&){throw std::runtime_error("unexercised playlist");}
    void open(const Path&){throw std::runtime_error("unexercised playlist");}
    void advance(bool){throw std::runtime_error("unexercised playlist");}
    void deal(bool){throw std::runtime_error("unexercised playlist");}
    void save(){}
};
struct Request{
    std::shared_ptr<Playback> next;
    string output;
    Client reply;
    std::unique_ptr<Playlist> playlist;
};
struct Engine{
    Path root;
    Motion motion;
    explicit Engine(const Path& p):root(p),motion(root){}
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
};
string hex(const unsigned char* data,size_t size){
    string out;out.reserve(size*2);
    for(size_t i=0;i<size;i++){
        constexpr char symbols[]="0123456789abcdef";
        out.push_back(symbols[data[i]>>4]);out.push_back(symbols[data[i]&15]);
    }
    return out;
}
string raw_pixels(const Scene& scene){
    scene.front->bind();
    const auto w=scene.size.w,h=scene.size.h;
    const size_t stride=w*4;
    std::vector<unsigned char> rgba(stride*h);
    glReadPixels(0,0,w,h,GL_RGBA,GL_UNSIGNED_BYTE,rgba.data());
    checkGL("pixels");
    for(int row=0;row<h/2;row++)
        std::swap_ranges(rgba.begin()+row*stride,rgba.begin()+(row+1)*stride,rgba.begin()+(h-1-row)*stride);
    return hex(rgba.data(),rgba.size());
}
string raw_grids(const Scene& scene){
    string output;
    glMemoryBarrier(GL_TEXTURE_UPDATE_BARRIER_BIT);
    for(const auto& g:{scene.old,scene.first,scene.last}){
        const int32_t size[]={g.cols,g.rows};
        output+=hex(reinterpret_cast<const unsigned char*>(size),sizeof size);
        if(!g.cells)continue;
        std::vector<float> data(size_t(g.cols)*g.rows*4);
        glBindTexture(GL_TEXTURE_2D,g.cells);
        glGetTexImage(GL_TEXTURE_2D,0,GL_RGBA,GL_FLOAT,data.data());
        checkGL("grid readback");
        output+=hex(reinterpret_cast<const unsigned char*>(data.data()),data.size()*sizeof(float));
    }
    return output;
}
Json draw(Engine& e,const string& name){
    auto& s=e.screens.at(name);
    if(!s.source||!s.scene)return nullptr;
    const auto stamp=e.now();
    auto& p=*s.source;
    auto age=seconds(p.origin,stamp);
    double elapsed=(s.dirty&&s.scene->settings.effect!=Effect::None&&age<.002)?0.:std::max(0.,age);
    auto frame=e.paused&&s.picture?s.picture:p.stream->at(elapsed);
    if(!frame)return nullptr;
    double animation=std::max(0.,seconds(s.transitionOrigin,stamp));
    s.scene->draw(frame,s.dirty&&animation<.002?0.:animation);
    glFinish();
    const auto& stage=s.scene->state;
    Json result={p.id,frame->pts,stage.a,stage.b,stage.mix,stage.t,stage.phase,raw_pixels(*s.scene),raw_grids(*s.scene)};
    s.picture=frame;s.dirty=false;s.shown=stamp;
    return result;
}
Json run(const Json& input,const Path& root){
    Engine e(root);
    auto out=Json::array();
    for(const auto& op:input){
        trace=Json::array();
        Clock::ticks=op.value("t",int64_t{});
        Json error, value;
        try{
            auto command=op.value("op",string{});
            if(command=="outputs"){
                std::vector<Output> outputs;
                for(auto& o:op["outputs"]){
                    auto size=o[1].get<std::array<int,2>>();
                    outputs.push_back({o[0].get<string>(),{size[0],size[1]}});
                }
                e.updateOutputs(outputs);
            }else if(command=="set"||command=="adjust"){
                auto options=Options(op["args"].get<Args>());
                if(command=="set")e.select(std::make_shared<Peer>(0),options);
                else e.adjust(options);
            }else if(command=="prepare")e.prepare();
            else if(command=="pause"){
                auto a=op["command"].get<string>();
                e.manual=a=="toggle"?!e.manual:a=="pause";e.pause(e.manual);
            }else if(command=="draw")value=draw(e,op["output"].get<string>());
        }catch(const std::exception& exc){error=exc.what();}
        out.push_back({error,trace,value});
    }
    return out;
}
int main(int argc,char** args){
    Offscreen offscreen;
    for(string line;std::getline(std::cin,line);)std::cout<<run(Json::parse(line),args[1]).dump()<<"\n";
}
