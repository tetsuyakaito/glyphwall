// SPDX-License-Identifier: GPL-3.0-or-later
#include <glyphfall/control.hpp>
#include <cstdlib>
#include <iostream>

namespace gf {
Path resourceRoot() { return "C:/Glyph assets"; }
int mode(std::string label, const Options& o, const Path& r, int code) {
    std::cout << label << " " << Json{{"paths",o.paths},{"root",utf8(r)},{"values",o.values}}.dump() << "\n";
    return code;
}
int capture(const Options& o,const Path& root) {return mode("capture",o,root,23);}
int daemon(const Options& o,const Path& root) {
    if (o.get("backend","auto")!="auto" && o.get("backend","auto")!="windows")
        throw std::invalid_argument("Expected backend auto or windows");
    return mode("daemon",o,root,24);
}
Json request(const Args& args, int timeoutMs) {
    std::cerr<<"mock: "<<Json{{"args",args},{"ms",timeoutMs}}.dump()<<"\n";
    if(std::getenv("MOCK_FAILURE")) throw std::runtime_error("Invalid Glyphfall control endpoint");
    return Json::parse(std::getenv("MOCK_REPLY"));
}
#include "windows_client.inc"
} // namespace gf
