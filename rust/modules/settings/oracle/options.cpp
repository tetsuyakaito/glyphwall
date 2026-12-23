// Driver only; compile this against the unmodified upstream control/options.cpp.
#include <glyphfall/app.hpp>
#include <iostream>
#include <bit>
#include <charconv>
#include <cmath>
#include <set>
#include <stdexcept>
// Exercise the Windows-specific whitelist on Linux without changing standard headers.
// This is not a Windows runtime test.
#ifdef GLYPH_TEST_WINDOWS_WHITELIST
#define _WIN32 1
#endif
#include "control/options.cpp"
int main(){
    std::string line;
    while(std::getline(std::cin,line)){
      try {
        const auto d=gf::Json::parse(line); gf::Json result;
        if(d[0]=="config")result=gf::serializeSettings(gf::parseConfig(d.at(1)));
        else if(d[0]=="overlay")result=gf::serializeSettings(gf::parseSettings(d.at(2),gf::parseConfig(d.at(1))));
        else if(d[0]=="args"||d[0]=="windows"){const gf::Options o(d.at(1).get<gf::Args>());result={{"command",o.command},{"paths",o.paths},{"values",o.values},{"settings",gf::serializeSettings(gf::parseSettings(o.values))}};}
        else if(d[0]=="number")result=std::bit_cast<uint64_t>(gf::number(d.at(1).get<std::string>(),d.at(2),d.at(3)));
        else if(d[0]=="integer")result=gf::integer(d.at(1).get<std::string>(),d.at(2),d.at(3));
        else throw std::invalid_argument("Invalid probe case");
        std::cout<<gf::Json({{"ok",result}}).dump()<<"\n";
      }catch(const std::exception& e){std::cout<<gf::Json({{"error",e.what()}}).dump()<<"\n";}
    }
}
