#include "mock.hpp"
#include "wayland.cpp"
#include <iostream>
#include <memory>
std::vector<std::string> log_ops;
template<class... Ts> void record(const char* op,Ts... values){
    std::ostringstream text;text<<op;((text<<" "<<values),...);log_ops.push_back(text.str());
}
using gf::native::Wayland;
Wayland* current=nullptr;uint32_t queue_id=0;
void queued(){if(queue_id){
    auto&m=current->monitors.at(queue_id);
    m.events.configure(&m,m.layer,99,449,297);
    queue_id=0;
}}
int main(){
    std::unique_ptr<Wayland> host;
    std::string op;
    while(std::cin>>op){
        log_ops.clear();std::string error;fail_window=false;fail_egl_surface=false;fail_swap=false;
        try{
            if(op=="RESET"){
                host=std::make_unique<Wayland>();current=host.get();
                host->display=fake<wl_display>();host->registry=fake<wl_registry>();
                pending_callback=queued;
                log_ops.clear();
            }else if(op=="GLOBAL"){
                uint32_t id,version;std::string name;std::cin>>name>>id>>version;
                host->globals.global(host.get(),host->registry,id,name.c_str(),version);
            }else if(op=="UPDATE"){host->update();}
            else if(op=="DRAIN"){for(auto&[id,m]:host->monitors)m.destroy(*host);host->monitors.clear();}
            else if(op=="DISPATCH"){
                int fd,ms;std::cin>>poll_input.prepare>>poll_input.flush>>poll_input.wait>>poll_input.read>>poll_input.pending>>fd>>ms>>queue_id;
                host->dispatch(fd,ms);
            }else if(op=="BEGIN"||op=="PRESENT"||op=="WINDOW_ERROR"||op=="EGL_ERROR"||op=="SWAP_ERROR"){
                std::string name;std::cin>>name;
                fail_window=op=="WINDOW_ERROR";fail_egl_surface=op=="EGL_ERROR";fail_swap=op=="SWAP_ERROR";
                if(op=="PRESENT"||fail_swap)host->present(name);else host->begin(name);
            }else{
                uint32_t id;std::cin>>id;auto&m=host->monitors.at(id);
                if(op=="GEOM"){int t;std::cin>>t;m.info.geometry(&m,m.output,0,0,0,0,0,"","",t);}
                else if(op=="MODE"){uint32_t current;int w,h;std::cin>>current>>w>>h;m.info.mode(&m,m.output,current,w,h,60);}
                else if(op=="DONE"){m.info.done(&m,m.output);}
                else if(op=="SCALE"){int s;std::cin>>s;m.info.scale(&m,m.output,s);}
                else if(op=="NAME"){std::string n;std::cin>>n;m.info.name(&m,m.output,n.c_str());}
                else if(op=="CONFIG"){uint32_t serial,w,h;std::cin>>serial>>w>>h;m.events.configure(&m,m.layer,serial,w,h);}
                else if(op=="CLOSE"){m.events.closed(&m,m.layer);}
                else if(op=="REMOVE"){host->globals.remove(host.get(),host->registry,id);}
                else if(op=="FRAME"){if(m.frame)m.done.done(&m,m.frame,0);}
                else throw std::runtime_error("unrecognized operation");
            }
        }catch(const std::runtime_error& e){error=e.what();}
        for(auto&line:log_ops)std::cout<<line<<"|";
        if(!error.empty())std::cout<<"ERR "<<error<<"|";
        for(auto&o:host->outputs())std::cout<<"OUT "<<o.name<<" "<<o.size.w<<" "<<o.size.h<<" "<<int(o.ready)<<"|";
        std::cout<<"\n";
    }
    host.reset();
}
