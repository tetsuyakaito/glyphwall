// Strict in-memory Xlib, XRandR, SHAPE and presentation mocks; no real sockets.
#include "mock.hpp"
#include <map>
#include <deque>
#include <sstream>
#include <cstdlib>
#include <cstring>
#include <vector>
template<class... Args> void rec(const char* name,Args... a);
static std::ostringstream db;
static _XPrivDisplay display;
static Screen screen;
static int open_ok,shape,shape_query,smajor,sminor,randr,randr_query,rmajor,rminor,egl_ok;
static int get_visual_ok=1,has_visual=1,create_ok=1,swap_ok=1;
static int rw,rh,scan_ok,poll_revents,poll_rc,poll_error;
static Window next_win;static Colormap next_cmap;
static std::map<std::string,Atom> atoms;
static std::deque<int> events,poll_events;
struct Mon{std::string name;int state,x,y,w,h,out;};static std::vector<Mon> monitors;
template<class... Args> void rec(const char* name,Args... a){db<<name;((db<<" "<<a),...);db<<"|";}
extern "C"{
void mm_clear(){db.str("");db.clear();}
void mm_reset(){mm_clear();open_ok=shape=shape_query=randr=randr_query=egl_ok=1;smajor=1;sminor=1;rmajor=1;rminor=6;
 get_visual_ok=has_visual=create_ok=swap_ok=1;rw=1280;rh=720;scan_ok=1;poll_revents=poll_rc=poll_error=0;
 next_win=150;next_cmap=70;atoms.clear();events.clear();poll_events.clear();monitors.clear();}
const char* mm_log(){static std::string data;data=db.str();return data.c_str();}
void mm_boot(int a,int b,int c,int d,int e,int f,int g,int h,int i,int j){
 open_ok=a;shape=b;shape_query=c;smajor=d;sminor=e;randr=f;randr_query=g;rmajor=h;rminor=i;egl_ok=j;
}
void mm_setroot(int w,int h){rw=w;rh=h;}
void mm_scan(int s){scan_ok=s;monitors.clear();}
void mm_monitor(const char* name,int state,int x,int y,int w,int h,int out){monitors.push_back({name,state,x,y,w,h,out});}
void mm_pending(int ev,int rc,int er){poll_revents=ev;poll_rc=rc;poll_error=er;events.clear();poll_events.clear();}
void mm_event(int v){if(v<0)poll_events.push_back(-v);else events.push_back(v);}
void mm_fails(int getvis,int visual,int combined){get_visual_ok=getvis;has_visual=visual;create_ok=combined&1;swap_ok=combined&2;}
int mm_egl_init(){rec("egl_init");return egl_ok;}
int mm_visual(int* id){rec("egl_visual");*id=123;return get_visual_ok;}
uintptr_t mm_create(unsigned long w){rec("egl_create",w);return create_ok?1000+w:0;}
int mm_bind(uintptr_t v){rec("egl_bind",v);return 1;}
int mm_swap(uintptr_t v){rec("egl_swap",v);return swap_ok;}
void mm_release(uintptr_t v){rec("egl_release",v);}
void mm_terminate(){rec("egl_done");}
Display* XOpenDisplay(const char* n){rec("display",n?1:0);if(!open_ok)return nullptr;display=static_cast<_XPrivDisplay>(std::calloc(1,sizeof(*display)));display->fd=100;display->screens=&screen;display->default_screen=0;screen.root=55;return reinterpret_cast<Display*>(display);}
int XCloseDisplay(Display* d){rec("close");std::free(d);return 0;}
Window XDefaultRootWindow(Display* d){return DefaultRootWindow(d);}
int XDefaultScreen(Display* d){return DefaultScreen(d);}
int XConnectionNumber(Display* d){return ConnectionNumber(d);}
Bool XShapeQueryExtension(Display*,int* e,int* er){rec("shape_ext");*e=120;*er=126;return shape;}
Status XShapeQueryVersion(Display*,int* maj,int* min){rec("shape_ver");*maj=smajor;*min=sminor;return shape_query;}
Bool XRRQueryExtension(Display*,int* ev,int* er){rec("rr_ext");*ev=90;*er=94;return randr;}
Status XRRQueryVersion(Display*,int* ma,int* mi){rec("rr_ver");*ma=rmajor;*mi=rminor;return randr_query;}
void XRRSelectInput(Display*,Window w,int mask){rec("rr_select",w,mask);}
int XSelectInput(Display*,Window w,long mask){rec("select",w,mask);return 0;}
Status XGetWindowAttributes(Display*,Window w,XWindowAttributes* a){rec("root_attrs",w);a->width=rw;a->height=rh;return 1;}
XRRScreenResources* XRRGetScreenResourcesCurrent(Display*,Window w){rec("rr_resources",w);if(!scan_ok)return nullptr;
 auto*r=new XRRScreenResources{};r->noutput=monitors.size();r->outputs=new RROutput[r->noutput];for(int i=0;i<r->noutput;++i)r->outputs[i]=300+i;return r;}
void XRRFreeScreenResources(XRRScreenResources* r){rec("free_resources");delete[] r->outputs;delete r;}
XRROutputInfo* XRRGetOutputInfo(Display*,XRRScreenResources*,RROutput id){
 rec("output_info",id);auto&m=monitors.at(id-300);if(!m.out)return nullptr;
 auto*p=new XRROutputInfo{};p->timestamp=id;p->crtc=m.state==0?0:id+150;p->name=m.name.data();p->nameLen=m.name.size();return p;}
void XRRFreeOutputInfo(XRROutputInfo* p){rec("free_output",p->timestamp);delete p;}
XRRCrtcInfo* XRRGetCrtcInfo(Display*,XRRScreenResources*,RRCrtc id){
 rec("crtc_info",id);auto&m=monitors.at(id-450);if(m.state!=1)return nullptr;
 auto*p=new XRRCrtcInfo{};p->timestamp=id;p->x=m.x;p->y=m.y;p->width=m.w;p->height=m.h;return p;}
void XRRFreeCrtcInfo(XRRCrtcInfo* p){rec("free_crtc",p->timestamp);delete p;}
XVisualInfo* XGetVisualInfo(Display*,long mask,XVisualInfo* q,int* n){rec("visual",mask,q->visualid,q->screen);if(!has_visual)return nullptr;
 *n=1;auto*v=static_cast<XVisualInfo*>(std::calloc(1,sizeof(XVisualInfo)));v->depth=24;v->visual=reinterpret_cast<Visual*>(0x77);return v;}
int XFree(void* v){rec("free_visual");std::free(v);return 0;}
Colormap XCreateColormap(Display*,Window w,Visual* v,int alloc){rec("colormap",w,(uintptr_t)v,alloc);return next_cmap++;}
int XFreeColormap(Display*,Colormap c){rec("free_colormap",c);return 0;}
Window XCreateWindow(Display*,Window parent,int x,int y,unsigned int w,unsigned int h,unsigned int border,int depth,
 unsigned int klass,Visual* v,unsigned long mask,XSetWindowAttributes* a){
 rec("window",parent,x,y,w,h,border,depth,klass,(uintptr_t)v,mask,a->override_redirect,a->colormap,a->backing_store,a->background_pixel,a->border_pixel);return next_win++;}
int XDestroyWindow(Display*,Window w){rec("destroy_window",w);return 0;}
int XMoveResizeWindow(Display*,Window w,int x,int y,unsigned int wi,unsigned int h){rec("move",w,x,y,wi,h);return 0;}
void XShapeCombineRectangles(Display*,Window w,int kind,int x,int y,XRectangle* rect,int n,int op,int order){rec("shape",w,kind,x,y,int(rect!=nullptr),n,op,order);}
int XStoreName(Display*,Window w,const char* n){rec("name",w,n);return 0;}
Status XSetWMHints(Display*,Window w,XWMHints* h){rec("hints",w,h->flags,h->input);return 1;}
Atom XInternAtom(Display*,const char* n,Bool only){rec("atom",n,only);if(!atoms.contains(n))atoms[n]=500+atoms.size();return atoms[n];}
int XChangeProperty(Display*,Window w,Atom p,Atom t,int fmt,int mode,const unsigned char* data,int count){
 std::ostringstream s;auto* v=reinterpret_cast<const Atom*>(data);for(int i=0;i<count;++i)s<<" "<<v[i];
 rec("property",w,p,t,fmt,mode,count,s.str());return 0;}
int XLowerWindow(Display*,Window w){rec("lower",w);return 0;}
int XMapWindow(Display*,Window w){rec("map",w);return 0;}
int XFlush(Display*){rec("flush");return 0;}
int XPending(Display*){rec("pending",events.size());return events.size();}
int XNextEvent(Display*,XEvent* e){e->type=events.front();events.pop_front();rec("event",e->type);return 0;}
int XRRUpdateConfiguration(XEvent* e){rec("refresh_randr",e->type);return 0;}
int poll(pollfd* f,nfds_t size,int ms){
 if(size!=2||f[0].fd!=100)return 0;
 rec("poll",size,f[0].fd,f[0].events,f[1].fd,f[1].events,ms);f[0].revents=poll_revents;f[1].revents=0;
 if(poll_rc>0&&poll_revents&POLLIN)events.swap(poll_events);errno=poll_error;return poll_rc;
}
}
