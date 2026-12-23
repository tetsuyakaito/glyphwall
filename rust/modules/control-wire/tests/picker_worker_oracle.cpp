// SPDX-License-Identifier: GPL-3.0-or-later
#include "PickerPipeRust.hpp"
#include <cassert>
#include <iostream>
#include <tuple>

constexpr int ERROR_FILE_NOT_FOUND = 2, ERROR_TIMEOUT = 1460;
struct QString {
    std::string text;
    static QString fromStdString(std::string s){return {std::move(s)};}
    static QString fromUtf8(const char* s){return {s};}
};
struct Reply {
    gf::Json data;
    QString error;
    bool absent=false, timeout=false;
    auto values() const { return std::tie(data,error.text,absent,timeout); }
};
struct Fixture { uint32_t kind, code; std::string payload; };
static Fixture fixture;
static gf::Args sent;
static uint32_t timeout_used;
namespace gf {
Json request(const Args& args, int timeout) {
    sent=args; timeout_used=timeout;
    if(fixture.kind==GLYPHFALL_PIPE_SYSTEM)
        throw std::system_error(int(fixture.code),std::system_category(),fixture.payload);
    if(fixture.kind==GLYPHFALL_PIPE_MESSAGE) throw std::runtime_error(fixture.payload);
    return Json::parse(fixture.payload);
}
} // namespace gf
extern "C" int32_t glyphfall_picker_windows_request(size_t argc, const GlyphfallPipeBytes* argv,
   uint32_t timeout, void* ctx, GlyphfallPipeReceive receive) {
    sent.clear(); timeout_used=timeout;
    for(size_t i=0;i<argc;i++) sent.emplace_back((const char*)argv[i].ptr,argv[i].len);
    receive(ctx,fixture.kind,fixture.code,
            {(const unsigned char*)fixture.payload.data(),fixture.payload.size()});
    return GLYPHFALL_PIPE_OK;
}
#include "workers.inc"

int main() {
    const std::vector<gf::Args> args = {
        {"status"}, {"status","--json"}, {"set","C:/壁紙/photo one.png"},
        {"adjust","--fps","30"}, {"next"}, {"stop"}
    };
    const std::vector<Fixture> fixtures = {
        {0,0,R"({"ok":true})"},{0,0,R"({"outputs":[]})"},{0,0,R"({"error":"broken"})"},
        {0,0,R"({"error":"タイムアウト 🕒"})"},{0,0,R"({"error":1460})"},{0,0,R"({"error":null})"},
        {0,0,R"({"a":4,"error":"","ok":true})"},{0,0,R"({"other":"雪"})"},
        {1,2,"Connect to Glyphfall daemon"},{1,5,"Connect to Glyphfall daemon"},
        {1,1460,"Daemon timed out"},{1,109,"Read control packet"},
        {2,0,"Invalid Glyphfall control endpoint"},{2,0,"Control packet exceeds 64 KiB"},
        {2,0,"Wrong interactive session"}
    };
    unsigned count=0;
    for(const auto& a:args) for(const auto& f:fixtures) {
        fixture=f;
        const auto cpp=original(a);
        assert(sent==a);
        const auto timeout=timeout_used;
        assert(timeout==(a.front()=="status"?1500:8000));
        const auto replaced=rust_bridge(a);
        assert(cpp.values()==replaced.values());
        assert(sent==a && timeout_used==timeout);
        assert(replaced.absent==(f.kind==1 && f.code==2));
        assert(replaced.timeout==(f.kind==1 && f.code==1460));
        ++count;
    }
    const auto bad=rust_bridge({});
    assert(bad.error.text=="Missing command" && !bad.absent && !bad.timeout);
    std::cout<<count<<"/"<<count<<" comparisons match: full JSON, error text, absent, timeout, argv, timeout budget\n";
    std::cout<<"Additional guard: empty args rejected before transport\n";
}
