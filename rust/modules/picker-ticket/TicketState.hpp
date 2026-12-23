// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <cstdint>
#include <type_traits>
namespace gf_ticket {
struct Step { std::uint64_t generation; std::uint32_t phase, accepted; };
static_assert(sizeof(Step)==16 && std::is_trivially_copyable_v<Step>);
extern "C" Step gf_picker_preview_ticket_step_v1(std::uint64_t,std::uint32_t,std::uint32_t,std::uint64_t);
class State {
    Step current{};
    Step get(std::uint32_t e,std::uint64_t id=0) const {return gf_picker_preview_ticket_step_v1(current.generation,current.phase,e,id);}
    Step set(std::uint32_t e,std::uint64_t id=0) {return current=get(e,id);}
 public:
    std::uint64_t advance(){return set(1).generation;}
    void begin(){set(2);}
    void clear(){set(3);}
    bool acceptsFrame(std::uint64_t id)const{return get(4,id).accepted!=0;}
    bool finish(std::uint64_t id){return set(5,id).accepted!=0;}
    void markReady(){set(6);}
    bool rendering()const{return get(7).accepted!=0;}
    bool ready()const{return get(8).accepted!=0;}
};
}
