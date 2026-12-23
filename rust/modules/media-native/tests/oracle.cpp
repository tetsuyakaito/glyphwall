// Probe linked to the pinned C++ media.cpp. Native outputs are written byte for byte.
#include <glyphfall/media.hpp>
#include <iostream>
#include <stdexcept>
template<class T> void wr(const T& value){std::cout.write(reinterpret_cast<const char*>(&value),sizeof value);}
int main(int argc,char** argv) {
    if(argc<2)return 2;
    using namespace gf;
    try{
        Decoder d(argv[1]);
        wr(uint8_t(d.still()));
        wr(d.fps());
        Picture prev;
        for(int i=2;i<argc;i++){
            auto p=d.at(std::stod(argv[i]));
            wr(uint8_t(prev==p));wr(p->w);wr(p->h);wr(p->sar);wr(p->pts);wr(p->duration);
            std::cout.write(reinterpret_cast<const char*>(p->rgba.data()),p->rgba.size());
            prev=p;
        }
    }catch(const std::exception& e){std::cout<<"error: "<<e.what()<<'\n';}
}
