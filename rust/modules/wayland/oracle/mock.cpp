// Wayland and EGL ABI interposition. No display connections or real poll are made.
#include "mock.hpp"
#include <wayland-util.h>
#include <iostream>
#include <cstring>
#include <map>
#include <cstdarg>
#include <cerrno>
#include <poll.h>
#include <cctype>
#include <cstdlib>
#include <cstdint>
struct wl_proxy {
    int id;const wl_interface* iface;uint32_t version;void (**listener)(void)=nullptr;void* data=nullptr;
    int output=0;bool dead=false;wl_proxy* surface=nullptr;
};
struct wl_display { wl_proxy proxy; }; 
struct wl_egl_window{int output,w,h,id;};
static int seq=1,scenario=0,phase=0,roundtrip=0;
static wl_proxy *reg=nullptr;
static std::vector<wl_proxy*> proxies;
static std::map<int,wl_proxy*> outputs,layers,frames;
static EGLSurface bound=nullptr;
static EGLContext active=nullptr;
template<class... A> void line(const char* s,A... a){std::cout<<s;((std::cout<<" "<<a),...);std::cout<<"\n";}
static wl_proxy* proxy(const wl_interface* i,uint32_t v){
    auto* q=new wl_proxy{seq++,i,v};proxies.push_back(q);return q;
}
static void dead(wl_proxy* p){if(!p||p->dead)std::abort();p->dead=true;}
template<class... A> static void fire(wl_proxy* p,int n,A... a){
    if(!p||p->dead||!p->listener)std::abort();
    using C=void(*)(void*,wl_proxy*,A...);
    reinterpret_cast<C>(p->listener[n])(p->data,p,a...);
}
static void output_info(int id,int w,int h,int tr,int scale,const char* name){
    auto* o=outputs.at(id);
    fire(o,0,0,0,300,200,0,"mock","model",tr);
    fire(o,1,1u,w,h,60000);
    if(o->version>=2){fire(o,3,scale);fire(o,2);}
    if(o->version>=4)fire(o,4,name);
}
static void configured(int id,uint32_t s,uint32_t w,uint32_t h){fire(layers.at(id),0,s,w,h);}
extern "C" {
void mock_fixture(int n){std::cout.setf(std::ios::unitbuf);scenario=n;phase=0;roundtrip=0;line("fixture",n);}
void mock_phase(int n){phase=n;line("phase",n);}
wl_display* wl_display_connect(const char* n){
    line("connect",n?1:0);if(scenario==5)return nullptr;
    return new wl_display{{seq++,&wl_display_interface,1}};
}
void wl_display_disconnect(wl_display* d){line("disconnect",d->proxy.id);delete d;}
uint32_t wl_proxy_get_version(wl_proxy* p){return p->version;}
int wl_proxy_add_listener(wl_proxy* p,void (**l)(void),void* data){
    line("listen",p->iface->name,p->id);p->listener=l;p->data=data;return 0;
}
void wl_proxy_destroy(wl_proxy* p){
    line("discard",p->iface->name,p->id);
    if(p->iface==&wl_callback_interface&&frames[p->output]==p)frames.erase(p->output);
    dead(p);
}
wl_proxy* wl_proxy_marshal_array_flags(wl_proxy* p,uint32_t op,const wl_interface* i,uint32_t v,uint32_t flags,union wl_argument* ar){
    if(p->dead||op>=uint32_t(p->iface->method_count))std::abort();
    auto* q=i?proxy(i,v):nullptr;
    const auto&m=p->iface->methods[op];
    std::cout<<"request "<<p->iface->name<<" "<<p->id<<" "<<m.name<<" "<<v<<" "<<flags<<" "<<(q?q->iface->name:"-")<<" "<<(q?q->id:0);
    size_t n=0;
    for(const char* s=m.signature;*s;++s){
        char t=*s;
        if(t=='?'||std::isdigit((unsigned char)t))continue;
        auto a=ar[n++];std::cout<<" ";
        switch(t){
            case 'u':std::cout<<a.u;break;
            case 'i': case 'f': case 'h':std::cout<<a.i;break;
            case 'n':std::cout<<a.n;break;
            case 'o':std::cout<<(a.o?reinterpret_cast<wl_proxy*>(a.o)->id:0);break;
            case 's':std::cout<<(a.s?a.s:"null");break;
            default:std::cout<<"array";break;
        }
    }
    std::cout<<"\n";
    if(q&&i==&wl_registry_interface)reg=q;
    if(q&&i==&wl_output_interface&&p->iface==&wl_registry_interface){q->output=ar[0].u;outputs[q->output]=q;}
    if(q&&std::strcmp(i->name,"zwlr_layer_surface_v1")==0){
        auto* o=reinterpret_cast<wl_proxy*>(ar[2].o);q->output=o->output;
        auto* s=reinterpret_cast<wl_proxy*>(ar[1].o);s->output=o->output;layers[o->output]=q;q->surface=s;
    }
    if(q&&i==&wl_callback_interface){q->output=p->output;frames[q->output]=q;}
    if(flags&WL_MARSHAL_FLAG_DESTROY)dead(p);
    return q;
}
wl_proxy* wl_proxy_marshal_flags(wl_proxy* p,uint32_t op,const wl_interface* i,uint32_t v,uint32_t flags,...){
    union wl_argument ar[24]{};size_t n=0;va_list ap;va_start(ap,flags);
    auto* s=p->iface->methods[op].signature;
    while(*s){
        char t=*s++;if(t=='?'||std::isdigit((unsigned char)t))continue;
        switch(t){
            case 'u':ar[n].u=va_arg(ap,uint32_t);break;
            case 'i': case 'h': case 'f':ar[n].i=va_arg(ap,int32_t);break;
            case 'n': ar[n].n=va_arg(ap,void*)?1:0;break;
            case 'o':ar[n].o=va_arg(ap,wl_object*);break;
            case 's':ar[n].s=va_arg(ap,const char*);break;
            case 'a':ar[n].a=va_arg(ap,wl_array*);break;
            default:std::abort();
        }
        ++n;
    }
    va_end(ap);return wl_proxy_marshal_array_flags(p,op,i,v,flags,ar);
}
int wl_display_roundtrip(wl_display*){
    line("roundtrip",++roundtrip);
    if(roundtrip==1){
        fire(reg,0,1u,"wl_compositor",scenario==2?2u:5u);
        if(scenario!=4)fire(reg,0,2u,"zwlr_layer_shell_v1",scenario==2?2u:4u);
        if(scenario==0)fire(reg,0,3u,"wp_viewporter",2u);
        fire(reg,0,10u,"wl_output",4u);fire(reg,0,9u,"wl_output",2u);
    }else{
        output_info(10,2560,1600,0,2,"eDP-1");
        output_info(9,1920,1080,1,1,"portrait");
        configured(10,77,1706,1066);configured(9,78,0,0);
    }
    return 0;
}
int wl_display_prepare_read(wl_display*){line("prepare",phase);return phase==2?-1:0;}
int wl_display_flush(wl_display*){line("flush",phase);if(phase==1){errno=EAGAIN;return -1;}return 0;}
int wl_display_get_fd(wl_display*){return 201;}
int wl_display_read_events(wl_display*){line("read",phase);return 0;}
void wl_display_cancel_read(wl_display*){line("cancel",phase);}
int wl_display_dispatch_pending(wl_display*){
    line("pending",phase);
    switch(phase){
        case 1:if(frames.contains(10))fire(frames.at(10),0,112u);configured(10,81,1431,900);break;
        case 2:output_info(9,2160,1440,7,1,"portrait");break;
        case 4:fire(reg,1,10u);break;
        case 5:fire(layers.at(9),1);break;
        default:break;
    }
    return 0;
}
wl_egl_window* wl_egl_window_create(wl_surface* s,int w,int h){
    auto *p=reinterpret_cast<wl_proxy*>(s);
    auto *x=new wl_egl_window{p->output,w,h,seq++};line("window",p->id,x->id,w,h);return x;
}
void wl_egl_window_resize(wl_egl_window* w,int x,int y,int dx,int dy){line("resize",w->id,x,y,dx,dy);w->w=x;w->h=y;}
void wl_egl_window_destroy(wl_egl_window*w){line("destroy_window",w->id);delete w;}
int poll(pollfd* f,nfds_t n,int ms){
    if(n!=2||f[0].fd!=201)return 0;
    line("poll",f[0].events,f[1].fd,f[1].events,ms);
    f[0].revents=phase==3?0:POLLIN;f[1].revents=phase==3?POLLIN:0;
    return 1;
}
EGLDisplay eglGetPlatformDisplayEXT(EGLenum p,void* native,const EGLint* attr){
    line("platform",p,native!=nullptr,attr!=nullptr);return reinterpret_cast<EGLDisplay>(800);
}
__eglMustCastToProperFunctionPointerType eglGetProcAddress(const char*n){
    if(std::strcmp(n,"eglGetPlatformDisplayEXT")==0)return reinterpret_cast<__eglMustCastToProperFunctionPointerType>(eglGetPlatformDisplayEXT);
    return nullptr;
}
EGLBoolean eglInitialize(EGLDisplay d,EGLint*,EGLint*){line("egl_initialize",(uintptr_t)d);return EGL_TRUE;}
EGLBoolean eglBindAPI(EGLenum n){line("egl_api",n);return EGL_TRUE;}
EGLBoolean eglChooseConfig(EGLDisplay,const EGLint*a,EGLConfig*c,EGLint n,EGLint*out){
    line("egl_config",n,a[0],a[1],a[2],a[3],a[4],a[5],a[6],a[7],a[8],a[9],a[10]);*out=1;*c=reinterpret_cast<EGLConfig>(900);return EGL_TRUE;
}
EGLContext eglCreateContext(EGLDisplay,EGLConfig c,EGLContext share,const EGLint*a){
    line("egl_context",(uintptr_t)c,(uintptr_t)share,a[0],a[1],a[2],a[3],a[4],a[5],a[6]);return reinterpret_cast<EGLContext>(901);
}
EGLBoolean eglMakeCurrent(EGLDisplay,EGLSurface d,EGLSurface r,EGLContext c){
    line("egl_current",(uintptr_t)d,(uintptr_t)r,(uintptr_t)c);bound=d;active=c;return EGL_TRUE;
}
EGLint eglGetError(){return EGL_BAD_ALLOC;}
EGLSurface eglCreateWindowSurface(EGLDisplay,EGLConfig c,EGLNativeWindowType w,const EGLint*a){
    auto *p=reinterpret_cast<wl_egl_window*>(w);line("egl_surface",(uintptr_t)c,p->id,a!=nullptr);
    return scenario==6?nullptr:reinterpret_cast<EGLSurface>(1000+p->id);
}
EGLSurface eglGetCurrentSurface(EGLint q){line("egl_get_current",q);return bound;}
EGLBoolean eglSwapInterval(EGLDisplay,EGLint i){line("egl_interval",i);return EGL_TRUE;}
EGLBoolean eglDestroySurface(EGLDisplay,EGLSurface s){line("egl_destroy_surface",(uintptr_t)s);return EGL_TRUE;}
EGLBoolean eglSwapBuffers(EGLDisplay,EGLSurface s){line("egl_swap",(uintptr_t)s);return phase==7?EGL_FALSE:EGL_TRUE;}
EGLBoolean eglDestroyContext(EGLDisplay,EGLContext c){line("egl_destroy_context",(uintptr_t)c);return EGL_TRUE;}
EGLBoolean eglTerminate(EGLDisplay d){line("egl_terminate",(uintptr_t)d);return EGL_TRUE;}
void glBindFramebuffer(GLenum t,GLuint f){line("gl_fb",t,f);}
void glDrawBuffer(GLenum d){line("gl_draw_buffer",d);}
void glReadBuffer(GLenum r){line("gl_read_buffer",r);}
}
