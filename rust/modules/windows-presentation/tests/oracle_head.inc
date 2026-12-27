// SPDX-License-Identifier: GPL-3.0-or-later
#include <iostream>
#include <algorithm>
#include <chrono>
#include <string>
#include <vector>
#include <memory>
#include <stdexcept>
#include <csignal>
#include <cstdint>
#include <sstream>
struct Size{int w=0,h=0;bool operator==(const Size&)const=default;};
struct RECT{int left=0,top=0,right=0,bottom=0;};
struct Output{std::string name;Size size;bool ready;};
using HWND=uintptr_t;using WPARAM=uintptr_t;using LPARAM=intptr_t;using LRESULT=intptr_t;using UINT=unsigned;struct CREATESTRUCTW{void* lpCreateParams;};
using LONG_PTR=intptr_t;
constexpr int WM_DISPLAYCHANGE=0x7e,WM_DPICHANGED=0x2e0,WM_POWERBROADCAST=0x218,WM_SETTINGCHANGE=0x1a,
 WM_PAINT=0xf,WM_SIZE=5,WM_DESTROY=2,WM_NCCREATE=0x81,WM_NCHITTEST=0x84,WM_MOUSEACTIVATE=0x21,
 WM_ERASEBKGND=0x14,WM_CLOSE=0x10,SW_HIDE=0,SW_SHOWNOACTIVATE=4,GWLP_USERDATA=-21,HTTRANSPARENT=-1,
 MA_NOACTIVATE=3,SIZE_MINIMIZED=1,HWND_BOTTOM=1,SWP_SHOWWINDOW=0x40,SWP_NOMOVE=2,SWP_NOSIZE=1,
 positionFlags=0x210;
#define CALLBACK
constexpr auto primary="Primary display";
using namespace std::chrono_literals;
struct Clock{using time_point=std::chrono::time_point<std::chrono::steady_clock,std::chrono::nanoseconds>;
static time_point now();};
struct Stub{Clock::time_point t;RECT bounds={0,0,1920,1080};unsigned flags=63;bool vis=false,after=false;std::string log;void* state=nullptr;} stub;
bool flag(unsigned b){return stub.flags&(1u<<b);}
Clock::time_point Clock::now(){return stub.t;}
int IsWindowVisible(HWND){stub.log+='V';return stub.vis;}
int IsIconic(HWND){stub.log+='I';return flag(7);}
void ShowWindow(HWND,int mode){stub.log+=mode==SW_HIDE?'h':'S';stub.vis=mode!=SW_HIDE;if(mode!=SW_HIDE)stub.after=true;}
bool SetWindowPos(HWND,HWND,int,int,int,int,unsigned){stub.log+='z';stub.after=true;stub.vis=flag(3);return stub.vis;}
bool SwapBuffers(void*){stub.log+='s';return flag(2);}
RECT primaryBounds(){stub.log+='b';return stub.bounds;}
Size dimensions(RECT r){return {r.right-r.left,r.bottom-r.top};}
bool IsRectEmpty(RECT* r){return r->right<=r->left || r->bottom<=r->top;}
LRESULT DefWindowProcW(HWND,UINT,WPARAM,LPARAM){return 0;}
void SetWindowLongPtrW(HWND,int,intptr_t val){stub.state=reinterpret_cast<void*>(val);}
intptr_t GetWindowLongPtrW(HWND,int){return reinterpret_cast<intptr_t>(stub.state);}
int ValidateRect(HWND,void*){return 1;}
int LOWORD(LPARAM l){return l&65535;} int HIWORD(LPARAM l){return (l>>16)&65535;}
struct Target {Size size; void present()const{stub.log+='w';}};
struct Frame{void copy(const Target&){stub.log+='r';}
bool publish(HWND,Size){stub.log+='p';return flag(2);}};
struct Shell{
  HWND icons=3;
  bool raised()const{return true;}
  bool valid(HWND,const RECT&)const{stub.log+='v';return flag(stub.after?4:1);}
};
struct Desktop {
 struct Impl{
   HWND window=0; void* dc=nullptr; Frame frame; Shell shell; RECT bounds{};Size size{};
   bool diagnostic=false,requested=false,shown=false;
   std::string error;
   uint64_t generation=0;
   UINT taskbarCreated=0x8001;
   Clock::time_point checkAt{};
   std::chrono::milliseconds backoff=250ms;
   explicit Impl(bool diag=false):diagnostic(diag){if(diag)size={960,600};}
   void releaseSurface(){stub.log+='x';window=0;shown=false;stub.vis=false;}
   void detach(){stub.log+='d';if(window){if(flag(6))procedure(window,WM_DESTROY,0,0);else releaseSurface();}}
   bool create(){stub.log+='c';window=flag(0)||flag(8);stub.vis=false;return flag(0);}
