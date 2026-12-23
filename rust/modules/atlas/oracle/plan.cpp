#include <glyphfall/core.hpp>
#include <algorithm>
#include <bit>
#include <cmath>
#include <cstdint>
#include <iostream>
namespace gf {
#include "scene_part.inc"
#include "strike_part.inc"
void plan(Size size,int cols,Frame f,bool contain,int limit){
    struct Params { bool contain; } s{contain};
    if(size.w<=0||size.h<=0||cols<=0||cols>limit){std::cout<<"Invalid grid width or output size\n";return;}
    int64_t rows=(int64_t(size.h)*cols+2LL*size.w-1)/(2LL*size.w);
    if(rows>limit){std::cout<<"Grid height exceeds OpenGL texture limit\n";return;}
    auto cw=strikeWidth(size.w,cols);
#include "geometry_part.inc"
    auto bits=[](float x){return std::bit_cast<uint32_t>(x);};
    std::cout<<"ok "<<cols<<" "<<rows<<" "<<cw<<" "<<2*cw<<" "<<2<<" "<<(cols+7)/8<<" "<<(rows+7)/8<<" "<<bits(1.f/cols)<<" "<<bits(float(cellHeight))<<" "<<bits(float(x))<<" "<<bits(float(y))<<" "<<bits(float(std::max(0.,std::log2(footprint))))<<"\n";
}
}
int main(){std::string op;while(std::cin>>op){if(op=="P"){
  int w,h,cols,fw,fh,num,den,contain,limit;std::cin>>w>>h>>cols>>fw>>fh>>num>>den>>contain>>limit;
  gf::Frame f;f.w=fw;f.h=fh;f.sar=double(num)/den;gf::plan({w,h},cols,f,contain,limit);
}else{
  int w,h,seed,mode,delta,sar;std::cin>>w>>h>>seed>>mode>>delta>>sar;
  gf::Frame a,b;a.w=b.w=w;a.h=b.h=h;a.sar=1.;b.sar=sar?2.:1.;a.rgba.resize(w*h*4);b.rgba.resize(w*h*4);
  uint32_t rng=seed;for(size_t i=0;i<a.rgba.size();i++){rng=rng*1664525+1013904223;uint8_t r=rng>>24;
    uint8_t x=0,y=0;
    switch(mode){case 0:x=y=r;break;case 1:x=r;y=std::clamp(int(r)+delta,0,255);break;
    case 2:x=i%4==3?255:0;y=i%4==3?255:delta;break;case 3:x=i%4==3?0:r;y=i%4==3?0:(r^255);break;
    default:x=r;y=i%4==3?uint8_t(r+delta):(r^255);}
    a.rgba[i]=x;b.rgba[i]=y;
  }
  std::cout<<int(gf::sceneCut(a,b))<<"\n";
}}}
