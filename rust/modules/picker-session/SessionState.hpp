// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <cstdint>
#include <type_traits>
namespace gf_session {
struct Data {std::int32_t minutes,applyMinutes,count,rotation,follow;};
struct Result {Data state;std::int32_t action;};
static_assert(sizeof(Data)==20&&alignof(Data)==4&&sizeof(Result)==24&&std::is_trivially_copyable_v<Result>);
extern "C" Result gf_picker_session_step_v1(Data,std::uint32_t,std::uint32_t,std::int32_t,std::int32_t);
class State{
    Data s{};
    int step(unsigned e,unsigned flags=0,int a=0,int b=0){auto r=gf_picker_session_step_v1(s,e,flags,a,b);s=r.state;return r.action;}
 public:
    State(){step(0);}
    int minutes()const{return s.minutes;} int applyMinutes()const{return s.applyMinutes;}
    int count()const{return s.count;} bool rotates()const{return s.rotation!=0;}
    void capability(bool v){step(1,v);}
    void status(bool connected,bool busy,int count,int interval){step(2,connected|(busy<<1),count,interval);}
    enum Interval{Ignore,Send,Restart,Start,Off};
    Interval choose(int n,bool connected,bool busy){return static_cast<Interval>(step(3,connected|(busy<<1),n));}
    void snapshot(bool folder){step(4,folder);}
    void acknowledged(bool navigate,bool same){step(5,navigate|(same<<1));}
    // Emit before clearFollow, retaining synchronous slot ordering.
    int plan(bool connected,bool busy,bool present,bool rendering,bool changed,bool selectedBefore,bool hadBefore){
        return step(6,connected|(busy<<1)|(present<<2)|(rendering<<3)|(changed<<4)|(selectedBefore<<5)|(hadBefore<<6));}
    void clearFollow(){step(7);}
};
}
