// SPDX-License-Identifier: GPL-3.0-or-later
#include <glyphfall/control.hpp>
#include <cstring>
#include <iostream>
#include <sys/socket.h>
#include <chrono>
#include <algorithm>
using gf::Json;
static std::string sent, incoming;
extern "C" ssize_t __wrap_send(int,const void* p,size_t n,int) {sent.assign(static_cast<const char*>(p),n);return n;}
extern "C" ssize_t __wrap_recv(int,void* p,size_t n,int){std::memcpy(p,incoming.data(),std::min(n,incoming.size()));return incoming.size();}
namespace windows_codec {
using HANDLE = int; using DWORD = unsigned long; using Clock = std::chrono::steady_clock;
constexpr DWORD limit=65536;
DWORD transfer(HANDLE,char* p,DWORD n,bool writes,Clock::time_point){
    if(writes) {sent.assign(p,n); return n;}
    if(incoming.empty()||incoming.size()>n)throw std::runtime_error("Empty, incomplete or oversized control packet");
    std::memcpy(p,incoming.data(),incoming.size());return incoming.size();
}
#include "win-codec.inc"
}
Json run(const Json& i) {
    const auto op = i.at("op").get<std::string>();
    const auto win = i.at("t")=="win";
    incoming=i.value("s",std::string{}); sent.clear();
    gf::Peer original(-1); // The send/receive wrappers capture packets in memory.
    if(op=="request"){
        Json p={{"version",1},{"args",i.at("args")}};
        if(win)windows_codec::send(0,p.dump(),{});else original.reply(p);
        return sent;
    }
    if(op=="reply"||op=="error"){
        original.reply(op=="error"?Json{{"error",incoming}}:Json::parse(incoming));return sent;
    }
    auto data=win?windows_codec::receive(0,{}):gf::readReply(-1);
    if(op=="decode")return data;
    if(op=="unwrap"){auto options=gf::controlOptions(data);(void)options;return data.at("args");}
    throw std::runtime_error("unknown test operation");
}
int main(){
    std::string line;while(std::getline(std::cin,line)){
        try{auto result=run(Json::parse(line));std::cout<<Json{{"ok",result}}.dump()<<'\n';}
        catch(const std::exception& e){std::cout<<Json{{"err",e.what()}}.dump()<<'\n';}
    }
}
