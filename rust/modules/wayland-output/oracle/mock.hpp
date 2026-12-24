#pragma once
#include <cstdint>
#include <memory>
#include <cerrno>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>
#include <poll.h>
namespace gf {
struct Size{int w=1920,h=1080;bool operator==(const Size&)const=default;};
struct Output{std::string name;Size size;bool ready;};
}
template<class... Ts> void record(const char* op, Ts... v);
struct Handle{uint32_t id=0,version=0;};
#define PROXY(x) struct x:Handle{}
PROXY(wl_output); PROXY(wl_surface); PROXY(zwlr_layer_surface_v1); PROXY(wp_viewport);
PROXY(wl_callback); PROXY(wl_egl_window); PROXY(wl_registry); PROXY(wl_compositor);
PROXY(zwlr_layer_shell_v1); PROXY(wp_viewporter); PROXY(wl_region); PROXY(wl_display);
PROXY(EglSurface); using EGLSurface=EglSurface*; using EGLNativeWindowType=wl_egl_window*;
inline constexpr EGLSurface EGL_NO_SURFACE=nullptr;
inline constexpr uint32_t EGL_PLATFORM_WAYLAND_EXT=0x31d8;
#undef PROXY
template<class T> T* fake(uint32_t id=0,uint32_t version=1){auto* p=new T{};p->id=id;p->version=version;return p;}
struct wl_interface{const char* name;};
inline constexpr wl_interface wl_compositor_interface{"wl_compositor"},zwlr_layer_shell_v1_interface{"zwlr_layer_shell_v1"},wp_viewporter_interface{"wp_viewporter"},wl_output_interface{"wl_output"};
struct wl_output_listener{
    void(*geometry)(void*,wl_output*,int,int,int,int,int,const char*,const char*,int);
    void(*mode)(void*,wl_output*,uint32_t,int,int,int);
    void(*done)(void*,wl_output*);
    void(*scale)(void*,wl_output*,int);
    void(*name)(void*,wl_output*,const char*);
    void(*description)(void*,wl_output*,const char*);
};
struct zwlr_layer_surface_v1_listener{
    void(*configure)(void*,zwlr_layer_surface_v1*,uint32_t,uint32_t,uint32_t);
    void(*closed)(void*,zwlr_layer_surface_v1*);
};
struct wl_registry_listener{
    void(*global)(void*,wl_registry*,uint32_t,const char*,uint32_t);
    void(*remove)(void*,wl_registry*,uint32_t);
};
struct wl_callback_listener{void(*done)(void*,wl_callback*,uint32_t);};
inline constexpr uint32_t WL_OUTPUT_MODE_CURRENT=1,ZWLR_LAYER_SHELL_V1_LAYER_BACKGROUND=0,
 ZWLR_LAYER_SURFACE_V1_ANCHOR_TOP=1,ZWLR_LAYER_SURFACE_V1_ANCHOR_BOTTOM=2,
 ZWLR_LAYER_SURFACE_V1_ANCHOR_LEFT=4,ZWLR_LAYER_SURFACE_V1_ANCHOR_RIGHT=8,
 ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_NONE=0;

inline void* wl_registry_bind(wl_registry*,uint32_t id,const wl_interface* i,uint32_t version){
    record("global",i->name,id,version);
    if(i==&wl_compositor_interface)return fake<wl_compositor>(id,version);
    if(i==&zwlr_layer_shell_v1_interface)return fake<zwlr_layer_shell_v1>(id,version);
    if(i==&wp_viewporter_interface)return fake<wp_viewporter>(id,version);
    return fake<wl_output>(id,version);
}
inline void wl_output_add_listener(wl_output*p,const wl_output_listener*,void*){record("output_listener",p->id);}
inline void wl_output_release(wl_output*p){record("release_output",p->id);delete p;}
inline void wl_output_destroy(wl_output*p){record("destroy_output",p->id);delete p;}
inline uint32_t wl_output_get_version(wl_output*p){return p->version;}
inline wl_surface* wl_compositor_create_surface(wl_compositor*p){record("surface");return fake<wl_surface>(0,p->version);}
inline zwlr_layer_surface_v1* zwlr_layer_shell_v1_get_layer_surface(zwlr_layer_shell_v1*,wl_surface*s,wl_output*o,uint32_t layer,const char* name){
    s->id=o->id;record("layer",o->id,layer,name);return fake<zwlr_layer_surface_v1>(o->id);
}
inline void zwlr_layer_surface_v1_add_listener(zwlr_layer_surface_v1*p,const zwlr_layer_surface_v1_listener*,void*){record("layer_listener",p->id);}
inline void zwlr_layer_surface_v1_set_size(zwlr_layer_surface_v1*p,int w,int h){record("layer_size",p->id,w,h);}
inline void zwlr_layer_surface_v1_set_anchor(zwlr_layer_surface_v1*p,uint32_t anchor){record("anchor",p->id,anchor);}
inline void zwlr_layer_surface_v1_set_exclusive_zone(zwlr_layer_surface_v1*p,int zone){record("exclusive",p->id,zone);}
inline void zwlr_layer_surface_v1_set_keyboard_interactivity(zwlr_layer_surface_v1*p,uint32_t mode){record("keyboard",p->id,mode);}
inline void zwlr_layer_surface_v1_ack_configure(zwlr_layer_surface_v1*p,uint32_t serial){record("ack",p->id,serial);}
inline void zwlr_layer_surface_v1_destroy(zwlr_layer_surface_v1*p){record("destroy_layer",p->id);delete p;}
inline void zwlr_layer_shell_v1_destroy(zwlr_layer_shell_v1*p){delete p;}
inline uint32_t zwlr_layer_shell_v1_get_version(zwlr_layer_shell_v1*p){return p->version;}
using wl_proxy=Handle;
inline void wl_proxy_destroy(wl_proxy*p){/* shell only in mock */ delete static_cast<zwlr_layer_shell_v1*>(p);}
inline wl_region* wl_compositor_create_region(wl_compositor*){return fake<wl_region>();}
inline void wl_surface_set_input_region(wl_surface*p,wl_region*){record("empty_input",p->id);}
inline void wl_region_destroy(wl_region*p){delete p;}
inline wp_viewport* wp_viewporter_get_viewport(wp_viewporter*,wl_surface*s){record("viewport",s->id);return fake<wp_viewport>(s->id);}
inline void wp_viewport_set_destination(wp_viewport*p,int w,int h){record("destination",p->id,w,h);}
inline void wp_viewport_destroy(wp_viewport*p){record("destroy_viewport",p->id);delete p;}
inline void wp_viewporter_destroy(wp_viewporter*p){delete p;}
inline void wl_surface_commit(wl_surface*p){record("commit",p->id);}
inline uint32_t wl_surface_get_version(wl_surface*p){return p->version;}
inline void wl_surface_set_buffer_scale(wl_surface*p,int s){record("scale",p->id,s);}
inline void wl_surface_destroy(wl_surface*p){record("destroy_surface",p->id);delete p;}
inline wl_callback* wl_surface_frame(wl_surface*p){record("request_frame",p->id);return fake<wl_callback>(p->id);}
inline void wl_callback_add_listener(wl_callback*p,const wl_callback_listener*,void*){record("frame_listener",p->id);}
inline void wl_callback_destroy(wl_callback*p){record("destroy_callback",p->id);delete p;}
inline bool fail_window=false,fail_egl_surface=false,fail_swap=false;
inline wl_egl_window* wl_egl_window_create(wl_surface*p,int w,int h){record("window",p->id,w,h);if(fail_window)return nullptr;return fake<wl_egl_window>(p->id);}
inline void wl_egl_window_resize(wl_egl_window*p,int w,int h,int x,int y){record("resize",p->id,w,h);}
inline void wl_egl_window_destroy(wl_egl_window*p){record("destroy_window",p->id);delete p;}
inline EGLSurface eglCreateWindowSurface(void*,void*,EGLNativeWindowType win,const int*){record("egl_surface",win->id);if(fail_egl_surface)return nullptr;return fake<EglSurface>(win->id);}
inline void wl_compositor_destroy(wl_compositor*p){delete p;}
inline wl_display* wl_display_connect(const char*){return fake<wl_display>();}
inline wl_registry* wl_display_get_registry(wl_display*){return fake<wl_registry>();}
inline int wl_registry_add_listener(wl_registry*,const wl_registry_listener*,void*){return 0;}
inline int wl_display_roundtrip(wl_display*){return 0;}
inline void wl_registry_destroy(wl_registry*p){delete p;}
inline void wl_display_disconnect(wl_display*p){delete p;}
inline int wl_display_get_fd(wl_display*){return 100;}
struct PollInput{int prepare=0,flush=0,wait=0,read=0,pending=0;};
inline PollInput poll_input;
inline void(*pending_callback)()=nullptr;
inline int wl_display_prepare_read(wl_display*){record("prepare_read");return poll_input.prepare;}
inline int wl_display_flush(wl_display*){record("flush");if(poll_input.flush==-1)errno=EAGAIN;else if(poll_input.flush==-2)errno=EIO;return poll_input.flush;}
inline void wl_display_cancel_read(wl_display*){record("cancel_read");}
inline int wl_display_read_events(wl_display*){record("read_events");return poll_input.read;}
inline int wl_display_dispatch_pending(wl_display*){record("pending");if(poll_input.pending>=0&&pending_callback)pending_callback();return poll_input.pending;}
namespace gf::native{
struct Backend{
    void* egl=nullptr;void* config=nullptr;
    void initialize(uint32_t,void*){}
    void terminate(){}
    void release(EGLSurface p){if(p){record("release_egl",p->id);delete p;}}
    void bind(EGLSurface p){record("bind_egl",p?p->id:0);}
    void swap(EGLSurface p){record("swap",p?p->id:0);if(fail_swap)throw std::runtime_error("Desktop presentation failed");}
    virtual ~Backend()=default;
    virtual std::vector<Output> outputs()const=0;
    virtual void begin(const std::string&)=0;
    virtual void present(const std::string&)=0;
    virtual void dispatch(int,int)=0;
};
inline int waitFor(int,int control,int ms,bool writable){record("wait",control,ms,int(writable));if(poll_input.wait<0)throw std::runtime_error("poll desktop");return poll_input.wait;}
}
