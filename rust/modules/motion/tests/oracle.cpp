#include <glyphfall/core.hpp>
#include "motion/columns.hpp"
#include <bit>
#include <cstdio>
int main() {
 using namespace gf;
 for(int duration:{0,170,5000,59999}) for(int width:{640,1920,3840})
 for(int cols:{0,8,90,200,1024}) for(int start:{8,80,210}) for(auto effect:{Effect::Fall,Effect::Wipe,Effect::None}) {
  Settings s; s.durationMs=duration; s.cols=cols; s.startCols=start; s.effect=effect;
  for(int i=-2;i<=34;i++) { const auto x=stage(double(i)*duration/32000.,s,{width,1080});
  std::printf("S %d %d %08x %016llx %s\n",x.a,x.b,std::bit_cast<uint32_t>(x.mix),(unsigned long long)std::bit_cast<uint64_t>(x.t),x.phase.c_str()); }
 }
 for(int count:{1,8,90,320,1024}) for(uint32_t seed:{0,42,2147483647}) for(int i=-2;i<=22;i++) {
  std::vector<motion::Column> values; motion::columns(values,count,seed,double(i)/20.);
  for(auto x:values) std::printf("C %08x %08x %08x %08x\n",std::bit_cast<uint32_t>(x.offset),std::bit_cast<uint32_t>(x.trail),std::bit_cast<uint32_t>(x.previous),std::bit_cast<uint32_t>(x.lag));
 }
}
