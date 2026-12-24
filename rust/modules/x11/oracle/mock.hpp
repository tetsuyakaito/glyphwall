#pragma once
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/Xatom.h>
#include <X11/extensions/Xrandr.h>
#include <X11/extensions/shape.h>
#include <cstdint>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>
#include <poll.h>
#include <system_error>
#include <cerrno>
extern "C"{
    void mm_clear(); void mm_reset(); const char* mm_log();
    void mm_boot(int,int,int,int,int,int,int,int,int,int);
    void mm_setroot(int,int); void mm_scan(int);
    void mm_monitor(const char*,int,int,int,int,int,int);
    void mm_pending(int,int,int);void mm_event(int);
    void mm_fails(int,int,int);
    int mm_egl_init(); int mm_visual(int*); uintptr_t mm_create(unsigned long);
    int mm_bind(uintptr_t); int mm_swap(uintptr_t);
    void mm_release(uintptr_t); void mm_terminate();
}
namespace gf{
struct Size{int w=1920,h=1080;bool operator==(const Size&)const=default;};
struct Output{std::string name;Size size;bool ready;};
}
using EGLint=int;using EGLSurface=uintptr_t;constexpr EGLSurface EGL_NO_SURFACE=0;
constexpr int EGL_PLATFORM_X11_EXT=0x31d5,EGL_NATIVE_VISUAL_ID=0x302e;
inline int eglGetConfigAttrib(void*,void*,int,EGLint* id){return mm_visual(id);}
inline EGLSurface eglCreateWindowSurface(void*,void*,Window w,const void*){return mm_create(w);}
namespace gf::native{
struct Backend{
    void* egl=nullptr;void* config=nullptr;
    void initialize(int,void*){if(!mm_egl_init())throw std::runtime_error("Cannot initialize EGL display");egl=this;}
    void terminate(){if(egl)mm_terminate();}
    void release(EGLSurface s){if(s)mm_release(s);}
    void bind(EGLSurface s){if(!mm_bind(s))throw std::runtime_error("Cannot bind desktop EGL surface");}
    void swap(EGLSurface s){if(!mm_swap(s))throw std::runtime_error("Desktop presentation failed");}
    virtual ~Backend()=default;
    virtual std::vector<Output> outputs()const=0;
    virtual void begin(const std::string&)=0;
    virtual void present(const std::string&)=0;
    virtual void dispatch(int,int)=0;
};
inline int waitFor(int native,int control,int ms,bool writable=false){
    pollfd fds[]={{native,short(POLLIN|(writable?POLLOUT:0)),0},{control,POLLIN,0}};
    if(poll(fds,2,ms)<0&&errno!=EINTR)throw std::system_error(errno,std::generic_category(),"poll desktop");
    return fds[0].revents;
}
}
