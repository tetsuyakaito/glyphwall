#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import argparse,hashlib,json,os,random,subprocess,tempfile
from pathlib import Path
p=argparse.ArgumentParser()
p.add_argument('reference',type=Path)
p.add_argument('json_include',type=Path)
p.add_argument('--target-dir',type=Path)
a=p.parse_args()
pin='0f116dcf5f874911bbeea8f7b94891472deda453'
assert subprocess.check_output(['git','-C',a.reference,'rev-parse','HEAD'],text=True).strip()==pin
source=subprocess.check_output(['git','-C',a.reference,'show',pin+':platform/power.cpp'],text=True)
proc=source[source.index('    static LRESULT CALLBACK dispatch'):source.index('    static void CALLBACK changed')]
loop=source[source.index('    Decision evaluate(bool manualPause)'):source.index('\n};\nPowerMonitor::PowerMonitor')]
oracle=r'''
#include <glyphfall/policy.hpp>
#include <iostream>
#include <chrono>
#include <cstdint>
using namespace gf;
using namespace std::chrono_literals;
struct Clock{
    using time_point=std::chrono::time_point<std::chrono::steady_clock,std::chrono::nanoseconds>;
    static inline time_point value{};
    static time_point now(){return value;}
};
using HWND=int;using WPARAM=unsigned;using LPARAM=intptr_t;using UINT=unsigned;using LRESULT=long;
using DWORD=uint32_t;
#define CALLBACK
constexpr bool TRUE=true;
constexpr UINT WM_WTSSESSION_CHANGE=689,WM_POWERBROADCAST=536;
constexpr unsigned WTS_SESSION_LOCK=7,WTS_SESSION_UNLOCK=8,PBT_APMSUSPEND=4,PBT_APMRESUMEAUTOMATIC=18,
 PBT_APMRESUMESUSPEND=7,PBT_POWERSETTINGCHANGE=32787;
constexpr unsigned GUID_SESSION_DISPLAY_STATUS=77;
struct POWERBROADCAST_SETTING{unsigned PowerSetting,DataLength;unsigned char Data[4];};
struct SYSTEM_POWER_STATUS{int ACLineStatus,SystemStatusFlag;};
static int samples=0,updates=0,mode,ac,saver,profile,battery_action,saver_action,cap;
bool GetSystemPowerStatus(SYSTEM_POWER_STATUS* out){++samples;out->ACLineStatus=ac;out->SystemStatusFlag=saver;return mode!=0;}
LRESULT DefWindowProcW(HWND,UINT,WPARAM,LPARAM){return 0;}
struct Survey {Survey(Conditions&,const Policy&){}void sample(){}};
struct Monitor{
    Policy policy;Conditions state;Decision result;bool manual=false,urgent=true;
    Clock::time_point next{},checkConfig{};
    static inline Monitor* monitor=nullptr;
    void reload(){
        ++updates;
        if(profile==1)policy={};
        if(profile==2)policy=parsePolicy(Json{{"battery",battery_action},{"saver",saver_action},{"batteryFps",cap}});
    }
'''+proc+loop+r'''
};
int main(){
 Monitor m;Monitor::monitor=&m;
 int64_t t;int manual,event,what,datum;uint32_t screen;
 while(std::cin>>t>>manual>>event>>what>>datum>>screen>>mode>>ac>>saver>>profile>>battery_action>>saver_action>>cap){
  Clock::value=Clock::time_point(std::chrono::nanoseconds(t));
  if(event==1)m.dispatch(0,WM_WTSSESSION_CHANGE,what,0);
  if(event==2){
      POWERBROADCAST_SETTING v={datum==2?13u:GUID_SESSION_DISPLAY_STATUS,
          datum==3?3u:4u,{static_cast<unsigned char>(screen),static_cast<unsigned char>(screen>>8),0,0}};
      m.dispatch(0,WM_POWERBROADCAST,what,datum==0?0:reinterpret_cast<LPARAM>(&v));
  }
  auto d=m.evaluate(manual);
  std::cout<<Json({{"paused",d.paused},{"unload",d.unload},{"cap",d.fpsCap},{"reason",d.reason},
     {"locked",m.state.locked},{"display",m.state.displayOff},{"suspended",m.state.suspended},{"polls",samples},{"loads",updates}}).dump()<<'\n';
 }
}
'''
rng=random.Random(1795)
fixtures=[]
now=0
for i in range(32000):
 now+=rng.choice([0,1,1000,16_000_000,999_999_999,1_000_000_000,2_000_000_001])
 event=rng.choice([0,0,0,1,2])
 what=rng.choice([1,7,8,9,512] if event==1 else [4,7,18,10,32787,32787])
 fixtures.append((now,rng.randrange(2),event,what,rng.randrange(4),rng.choice([0,1,2,256]),
  rng.choice([0,1,1,1]),rng.choice([0,1,255]),rng.choice([0,1,255]),rng.randrange(3),
  rng.randrange(3),rng.randrange(3),rng.randrange(241)))
payload=''.join(' '.join(map(str,fixture))+'\n' for fixture in fixtures).encode()
root=Path(__file__).resolve().parents[1]
target=a.target_dir.resolve() if a.target_dir else root/'target'
with tempfile.TemporaryDirectory() as t:
 t=Path(t)
 (t/'x.cpp').write_text(oracle)
 (t/'policy.cpp').write_bytes(subprocess.check_output(['git','-C',a.reference,'show',pin+':control/policy.cpp']))
 subprocess.run([os.environ.get('CXX','c++'),'-O2','-std=c++20',t/'x.cpp',t/'policy.cpp','-I',a.reference/'include','-I',a.json_include,'-o',t/'oracle'],check=True)
 subprocess.run(['cargo','build','--offline','--locked','--release','--manifest-path',root/'Cargo.toml',
  '--example','power','--target-dir',target],check=True)
 cpp_out=subprocess.check_output([t/'oracle'],input=payload)
 rust_out=subprocess.check_output([target/'release/examples/power'],input=payload)
 if cpp_out!=rust_out:
  for fixture,x,y in zip(fixtures,cpp_out.splitlines(),rust_out.splitlines()):
   if x!=y:raise ValueError((fixture,x,y))
  raise ValueError("output length")
 assert len(cpp_out.splitlines())==len(fixtures)
 print(json.dumps(dict(pinned=pin,cases=len(fixtures),fields_per_case=9,
   policy_fixture='original event/refresh functions and original decide(), no application enumeration',
   fingerprint=hashlib.sha256(cpp_out).hexdigest()),indent=2))
