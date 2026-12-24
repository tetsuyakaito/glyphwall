// SPDX-License-Identifier: GPL-3.0-or-later
#include <cstdlib>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>
static std::string tried,reject;
namespace gf {
namespace native {
struct Backend{};
std::unique_ptr<Backend> fake(const std::string& name){
    if(!tried.empty())tried+=",";
    tried+=name;
    if(name==reject)throw std::runtime_error("Mock "+name+" refused");
    return std::make_unique<Backend>();
}
std::unique_ptr<Backend> wayland(){return fake("wayland");}
std::unique_ptr<Backend> x11(){return fake("x11");}
}
class Desktop {
    struct Impl;
    std::unique_ptr<Impl> p;
  public:
    explicit Desktop(std::string);
    ~Desktop();
    std::string backend()const;
};
#include "desktop_policy.inc"
}
int main(int argc,char** argv) {
    reject=argv[2];
    try{
        gf::Desktop desktop(argv[1]);
        std::cout<<desktop.backend();
    }catch(const std::exception& e){std::cout<<"ERR:"<<e.what();}
    std::cout<<"|"<<tried<<"\n";
}
