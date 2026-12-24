#include "mock.hpp"
#include "x11.cpp"
#include <iostream>
#include <cstddef>
using gf::native::X11;
void abi(){
 for(auto n:{sizeof(XRRScreenResources),offsetof(XRRScreenResources,noutput),offsetof(XRRScreenResources,outputs),
  sizeof(XRROutputInfo),offsetof(XRROutputInfo,crtc),offsetof(XRROutputInfo,name),offsetof(XRROutputInfo,nameLen),
  sizeof(XRRCrtcInfo),offsetof(XRRCrtcInfo,x),offsetof(XRRCrtcInfo,width),offsetof(XRRCrtcInfo,height),
  sizeof(XWindowAttributes),offsetof(XWindowAttributes,width),offsetof(XWindowAttributes,height),
  sizeof(XSetWindowAttributes),offsetof(XSetWindowAttributes,backing_store),offsetof(XSetWindowAttributes,override_redirect),offsetof(XSetWindowAttributes,colormap),
  sizeof(XVisualInfo),offsetof(XVisualInfo,depth),offsetof(XVisualInfo,visualid),offsetof(XVisualInfo,screen),
  sizeof(XWMHints),offsetof(XWMHints,input),sizeof(XEvent),alignof(XEvent),sizeof(struct pollfd),offsetof(struct pollfd,revents)})std::cout<<n<<" ";
 std::cout<<"\n";
}
int main(){
 std::unique_ptr<X11>host;std::string op;
 while(std::cin>>op){
    if(op=="ABI"){abi();continue;}
    mm_clear();std::string error;
    try{
        if(op=="RESET"){host.reset();mm_reset();}
        else if(op=="BOOT"){int a,b,c,d,e,f,g,h,i,j;std::cin>>a>>b>>c>>d>>e>>f>>g>>h>>i>>j;mm_boot(a,b,c,d,e,f,g,h,i,j);}
        else if(op=="ROOT"){int w,h;std::cin>>w>>h;mm_setroot(w,h);}
        else if(op=="SCAN"){int s;std::cin>>s;mm_scan(s);}
        else if(op=="MON"){std::string n;int state,x,y,w,h,o;std::cin>>n>>state>>x>>y>>w>>h>>o;mm_monitor(n.c_str(),state,x,y,w,h,o);}
        else if(op=="OPEN"){auto x=std::make_unique<X11>();x->connect();host=std::move(x);}
        else if(op=="DROP"){host.reset();}
        else if(op=="BEGIN"||op=="PRESENT"){std::string n;std::cin>>n;if(op=="BEGIN")host->begin(n);else host->present(n);}
        else if(op=="RESCAN"){host->rescan();}
        else if(op=="POLL"){int a,b,c;std::cin>>a>>b>>c;mm_pending(a,b,c);}
        else if(op=="QUEUE"){int e;std::cin>>e;mm_event(e);}
        else if(op=="DISPATCH"){int fd,ms;std::cin>>fd>>ms;host->dispatch(fd,ms);}
        else if(op=="FAILS"){int a,b,c;std::cin>>a>>b>>c;mm_fails(a,b,c);}
    }catch(const std::exception& e){error=e.what();}
    std::cout<<mm_log();if(!error.empty())std::cout<<"ERR "<<error<<"|";
    if(host)for(auto&o:host->outputs())std::cout<<"OUT "<<o.name<<" "<<o.size.w<<" "<<o.size.h<<" "<<int(o.ready)<<"|";
    std::cout<<"\n";
 }
}
