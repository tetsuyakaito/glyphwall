#include <glyphfall/core.hpp>
#include <ft2build.h>
#include FT_FREETYPE_H
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <iostream>
#include <numeric>
using GLuint=uint32_t;
namespace gf {
#include "reference_parts.inc"
}
template<class T> void dump(const T &v){std::cout.write(reinterpret_cast<const char*>(&v),sizeof(v));}
int main(int argc,char**argv){try{
  if(std::string(argv[1])=="abi"){
    for(auto n:{offsetof(FT_FaceRec,face_flags),offsetof(FT_FaceRec,units_per_EM),offsetof(FT_FaceRec,max_advance_width),offsetof(FT_FaceRec,glyph),offsetof(FT_GlyphSlotRec,bitmap),offsetof(FT_GlyphSlotRec,bitmap_left),offsetof(FT_GlyphSlotRec,bitmap_top),offsetof(FT_Bitmap,rows),offsetof(FT_Bitmap,width),offsetof(FT_Bitmap,pitch),offsetof(FT_Bitmap,buffer),sizeof(FT_Bitmap)})std::cout<<n<<" ";return 0;
  }
  if(std::string(argv[1])=="strike"){for(int w=1;w<=8193;w++)for(int c:{1,2,3,7,11,16,31,32,64,80,96,100,143,192,200,256,511,640,8192})dump(gf::strikeWidth(w,c));return 0;}
  auto a=gf::makeAtlas(argv[1],std::stoi(argv[2]));gf::Typeface t(a);
  dump(a.cw);dump(a.ch);dump(a.pad);std::cout.write(reinterpret_cast<const char*>(a.pixels.data()),a.pixels.size());
  for(const auto&g:a.glyphs){dump(g.ink);dump(g.cx);dump(g.cy);dump(g.mask);}
  dump(t.metric);dump(t.shape);dump(t.lookup);return !std::cout;
}catch(const std::exception &e){std::cerr<<e.what()<<"\n";return 1;}}
