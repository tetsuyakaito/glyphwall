// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <cstdint>
namespace gf_live_edit {
struct Result { std::uint64_t generation; std::uint32_t flight, action; };
static_assert(sizeof(Result)==16);
extern "C" Result gf_picker_live_edit_step_v1(std::uint64_t,std::uint32_t,std::uint32_t,std::uint32_t,std::uint64_t);
class State {
    Result state{};
    unsigned step(unsigned kind,unsigned f=0,std::uint64_t id=0) {
        state=gf_picker_live_edit_step_v1(state.generation,state.flight,kind,f,id);
        return state.action;
    }
 public:
    enum { None=0, Retry=1, Send=2 };
    void cancel(){step(0);}
    bool queue(bool wallpaper,bool supported){return step(1,wallpaper|(supported<<1))==Retry;}
    unsigned expiry(bool hasKeys,bool wallpaper,bool supported,bool busy){return step(2,wallpaper|(supported<<1)|(hasKeys<<2)|(busy<<3));}
    void dispatched(){step(4);}
    bool acknowledge(std::uint64_t request){return step(3,0,request)==3;}
    bool inFlight()const{return state.flight!=0;}
    std::uint64_t generation()const{return state.generation;}
};
}
