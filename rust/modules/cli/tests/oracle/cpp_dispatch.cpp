// SPDX-License-Identifier: GPL-3.0-or-later
// Only backends are replaced. The pinned main, CLI parser and controlArguments are unchanged.
#include <glyphfall/control.hpp>
#include <iostream>
static void emit(const std::string& s){
    const char* digits="0123456789abcdef";
    for(unsigned char c:s) std::cout<<digits[c>>4]<<digits[c&15]; std::cout<<'\n';
}
namespace gf {
int capture(const Options&,const Path& root){std::cout<<"capture\n";emit(utf8(root));return 73;}
int daemon(const Options&,const Path& root){std::cout<<"daemon\n";emit(utf8(root));return 74;}
int client(const Options& o){auto args=controlArguments(o);std::cout<<"client\n";for(auto&s:args)emit(s);return 75;}
}
