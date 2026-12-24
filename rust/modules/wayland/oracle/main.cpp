#include "mock.hpp"
#include "wayland.cpp"
#include "desktop_native.inc"
#include <iostream>
using gf::native::Wayland;
void snap(Wayland& w){
    for(auto o:w.outputs())std::cout<<"output "<<o.name<<" "<<o.size.w<<" "<<o.size.h<<" "<<int(o.ready)<<"\n";
}
void run(int s){
    auto w=std::make_unique<Wayland>();w->connect();snap(*w);
    w->begin("eDP-1");if(s==7)mock_phase(7);w->present("eDP-1");snap(*w);
    mock_phase(1);w->dispatch(55,31);snap(*w);
    w->begin("WL-9");w->present("WL-9");snap(*w);
    for(int p:{2,3,4}){mock_phase(p);w->dispatch(55,31);snap(*w);}
    w->begin("WL-9");w->present("WL-9");
    mock_phase(5);w->dispatch(55,31);snap(*w);
}
int main(int argc,char** argv){
    int s=std::stoi(argv[1]);mock_fixture(s);
    try{run(s);}
    catch(const std::exception& e){std::cout<<"error "<<e.what()<<"\n";}
}
