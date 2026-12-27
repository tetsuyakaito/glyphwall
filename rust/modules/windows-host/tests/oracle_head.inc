// SPDX-License-Identifier: GPL-3.0-or-later
#include <iostream>
#include <vector>
#include <cwchar>
#include <cstdint>
#include <array>
using HWND=void*; using DWORD=unsigned; using UINT=unsigned; using LPARAM=long;
using DWORD_PTR=std::uintptr_t; struct RECT{int left=0,top=0,right=0,bottom=0;}; struct Size{int w,h;};
struct MONITORINFO{unsigned cbSize,dwFlags; RECT rcMonitor;}; struct POINT{int x,y;};
constexpr int GW_HWNDNEXT=2,MONITOR_DEFAULTTOPRIMARY=1,MONITORINFOF_PRIMARY=1,GWL_EXSTYLE=-20,WS_EX_LAYERED=0x80000,SMTO_ABORTIFHUNG=2,SMTO_ERRORONEXIT=32;
constexpr UINT shellRequest=0x052c;
struct N {unsigned pid=0;int parent=0,next=0,cls=0,layer=0,vis=0,known=0,late=0;RECT r{};};
struct G{std::vector<N> n;unsigned pid;int shell,p,top,phase[2],flip,calls;} g;
int id(HWND h){return int(reinterpret_cast<std::uintptr_t>(h));}
HWND h(int n){return reinterpret_cast<HWND>(std::uintptr_t(n));}
const N& node(int n){return n>=0 && n<int(g.n.size()) && (!g.n[n].late||g.calls==2)?g.n[n]:g.n[0];}
DWORD GetWindowThreadProcessId(HWND w,DWORD* out){*out=node(id(w)).pid;if(g.calls==2 && ((g.flip==1 && id(w)==g.p)||(g.flip==2 && id(w)==g.shell))) *out+=100;return 0;}
HWND GetWindow(HWND w,int){return h(node(id(w)).next);}
HWND MonitorFromPoint(POINT,int){return nullptr;} bool GetMonitorInfoW(HWND,MONITORINFO*){return false;}
int IsWindowVisible(HWND w){return node(id(w)).vis;}
int GetWindowRect(HWND w,RECT* r){const auto& n=node(id(w));if(!n.known)return 0;*r=n.r;return 1;}
HWND GetShellWindow(){return h(g.shell);} DWORD GetCurrentProcessId(){return g.pid;}
HWND GetParent(HWND w){return h(node(id(w)).parent);}
bool EqualRect(const RECT* a,const RECT* b){return a->left==b->left&&a->top==b->top&&a->right==b->right&&a->bottom==b->bottom;}
HWND FindWindowExW(HWND w,HWND,const wchar_t* cls,const wchar_t*){int c=wcscmp(cls,L"WorkerW")==0?2:1;for(int i=1;i<int(g.n.size());++i){auto& n=node(i);if(n.parent==id(w)&&n.cls==c)return h(i);}return nullptr;}
int GetWindowLongPtrW(HWND w,int){return node(id(w)).layer?WS_EX_LAYERED:0;}
HWND GetTopWindow(HWND){return h(g.top);}
int GetClassNameW(HWND w,wchar_t*buf,int){const wchar_t* c=node(id(w)).cls==2?L"WorkerW":L"other";wcscpy(buf,c);return int(wcslen(c));}
HWND FindWindowW(const wchar_t*,const wchar_t*){return h(g.p);}
int SendMessageTimeoutW(HWND w,UINT msg,int wp,LPARAM phase,int flags,int ms,DWORD_PTR*) {
 if(w!=h(g.p)||msg!=0x052c||wp!=13||phase!=g.calls||flags!=(2|32)||ms!=300)std::abort();
 return g.phase[g.calls++];
}
