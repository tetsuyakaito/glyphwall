#include <glyphfall/scene.hpp>
#include <glyphfall/offscreen.hpp>
#include <bit>
#include <fstream>
#include <iostream>
#include <map>
#include <stdexcept>
void write(const gf::Path& path,const char* p,size_t n){std::ofstream out(path,std::ios::binary);out.exceptions(std::ios::failbit|std::ios::badbit);out.write(p,n);}
int main(int argc,char** argv) {try{
    gf::Path root=argv[1],dir=argv[2];
    gf::Offscreen ctx;
    std::cout<<(const char*)glGetString(GL_VERSION)<<"\n"<<(const char*)glGetString(GL_RENDERER)<<"\n";
    gf::Motion motion(root);std::map<int,std::unique_ptr<gf::Scene>> scenes; gf::Scene* scene=nullptr;
    std::map<int,gf::Picture> pics;int i=0;std::string op;
    while(std::cin>>op){
        if(op=="P"){
            int id,w,h,num,den,seed,pattern;std::cin>>id>>w>>h>>num>>den>>seed>>pattern;
            auto f=std::make_shared<gf::Frame>();f->w=w;f->h=h;f->sar=double(num)/den;f->rgba.reserve(4*w*h);
            uint32_t rng=seed;
            for(int y=0;y<h;y++)for(int x=0;x<w;x++){
                rng=rng*1664525+1013904223;int shift=rng>>27;int r,g,b,a;
                if(pattern==0){r=x*7+y*2;g=y*9+x*3;b=(x^y)*4;a=255;}
                else if(pattern==1){r=255-((x*3+y*4)&255);g=x*9+shift;b=(y*11)^shift;a=(x*7+y*5)&255;}
                else if(pattern==2){r=(x*7+y*2)+3;g=(y*9+x*3)+1;b=((x^y)*4)+2;a=255;}
                else if(pattern==3){r=x*5;g=y*8;b=(x+y)*9;a=(x+y)%3==0?0:128;}
                else{r=x*3+y*7;g=y*3+x*9;b=int(rng);a=shift*8;}
                for(int v:{r,g,b,a})f->rgba.push_back(uint8_t(v));
            }
            pics[id]=std::move(f);
        }else if(op=="S"){
            int id;gf::Size s;std::cin>>id>>s.w>>s.h;scenes[id]=std::make_unique<gf::Scene>(root,motion,s);scene=scenes.at(id).get();
        }else if(op=="O"){
            int id;std::cin>>id;scene=scenes.at(id).get();
        }else if(op=="X"){
            int id;std::cin>>id;if(scene==scenes.at(id).get())scene=nullptr;scenes.erase(id);
        }else if(op=="H"){
            gf::Settings s;int id,e,seed,flags;std::cin>>id>>e>>s.durationMs>>s.startCols>>s.cols>>s.maxCols>>seed>>flags;
            s.effect=static_cast<gf::Effect>(e);s.seed=seed;s.rtl=flags&1;s.mono=flags&2;s.contain=flags&4;s.spaces=flags&8;
            scene->handoff(scene->prepare(pics.at(id),s),s);
        }else if(op=="D"){
            int id,t;std::cin>>id>>t;scene->draw(pics.at(id),double(t)/1000000.);
            glFinish();scene->front->bind();auto [w,h]=scene->size;std::vector<char> pix(size_t(w)*h*4);
            glPixelStorei(GL_PACK_ALIGNMENT,1);glReadPixels(0,0,w,h,GL_RGBA,GL_UNSIGNED_BYTE,pix.data());gf::checkGL("read pixels");
            write(dir/(std::to_string(i)+".rgba"),pix.data(),pix.size());
            std::ofstream grid(dir/(std::to_string(i)+".grid"),std::ios::binary);grid.exceptions(std::ios::failbit|std::ios::badbit);
            glMemoryBarrier(GL_TEXTURE_UPDATE_BARRIER_BIT);
            for(auto g:{scene->old,scene->first,scene->last}){
                int32_t dims[]={g.cols,g.rows};grid.write(reinterpret_cast<const char*>(dims),sizeof dims);
                if(!g.cells)continue;
                std::vector<float> values(size_t(g.cols)*g.rows*4);glBindTexture(GL_TEXTURE_2D,g.cells);
                glGetTexImage(GL_TEXTURE_2D,0,GL_RGBA,GL_FLOAT,values.data());gf::checkGL("grid readback");
                grid.write(reinterpret_cast<const char*>(values.data()),values.size()*sizeof(float));
            }
            const auto& s=scene->state;std::cout<<s.phase<<" "<<s.a<<" "<<s.b<<" "<<std::bit_cast<uint32_t>(s.mix)<<" "<<std::bit_cast<uint64_t>(s.t)<<"\n";
            ++i;
        }else throw std::runtime_error("unknown op");
    }
    return !std::cin.eof();
}catch(const std::exception &e){std::cerr<<e.what()<<"\n";return 1;}}
