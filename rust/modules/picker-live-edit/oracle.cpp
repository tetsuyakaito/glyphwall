// SPDX-License-Identifier: GPL-3.0-or-later
#include "Bridge.hpp"
#include "Controller.hpp"
#include "Preview.hpp"
#include <QGuiApplication>
#include <QPointer>
#include <QTimer>
#include <QEventLoop>
#include <QVariantMap>
#include <QJsonDocument>
#include <deque>
#include <iostream>
using gf::Json;using gf::Args;
struct Call{QPointer<Bridge> who;Args args;std::function<void(Reply)> cb;};
static std::deque<Call> pending;static Json all=Json::array(),cmd,sig;
static bool active=true,supported=true,online=true;
void Bridge::send(Args args,std::function<void(Reply)> cb){cmd.push_back(args);pending.push_back({this,std::move(args),std::move(cb)});}
struct Preview::Impl{};Preview::Preview(QObject*q):QObject(q),p(std::make_unique<Impl>()){} Preview::~Preview()=default;
void Preview::start(PreviewRequest){} void Preview::cancel(){}
static void deliver(int mode=0){
 while(!pending.empty()&&!pending.front().who)pending.pop_front();
 if(pending.empty())return;
 auto call=std::move(pending.front());pending.pop_front();Reply r;
 if(call.args[0]=="status"){
   r.data={{"live_settings",supported},{"explicit_overrides",true},{"outputs",Json::array({Json{{"output","one"},{"size",{1200,800}},{"source",active?"file.png":""}},Json{{"output","two"},{"size",{640,480}},{"source",""}}})}};
   if(!online){r.error="offline";r.absent=true;}
 }else if(mode==1){r.error="write failed";}else if(mode==2){r.data={{"ok",false}};}else{r.data={{"ok",true}};}
 call.cb(std::move(r));if(call.who)call.who->deleteLater();
}
static void drain(){for(int i=0;!pending.empty();i++){if(i>30)std::abort();deliver();}}
static void timer(){QEventLoop e;QTimer::singleShot(278,&e,&QEventLoop::quit);e.exec();}
int main(int argc,char**argv){QGuiApplication app(argc,argv);
 for(int i=0;i<14;i++){
 pending.clear();cmd=Json::array();sig=Json::array();Json states=Json::array();active=supported=online=true;
 Controller c;QObject::connect(&c,&Controller::changed,[&]{sig.push_back({c.message().toStdString(),c.liveStatus().toStdString(),c.busy(),c.error(),c.target().toStdString()});});
 auto rec=[&](const char*n){
 Json settings=Json::parse(QJsonDocument::fromVariant(c.settings()).toJson(QJsonDocument::Compact).toStdString());
 states.push_back({{"step",n},{"status",c.liveStatus().toStdString()},{"msg",c.message().toStdString()},{"error",c.error()},{"busy",c.busy()},{"online",c.online()},{"cmds",cmd.size()},{"signals",sig.size()},{"settings",settings}});};
 drain();rec("initial");
 if(i>=8 && i<=10){if(i==8)active=false;if(i==9)supported=false;if(i==10)online=false;c.refresh();drain();}
 if(i==11)c.setTarget("two");
 c.edit("fps",24);rec("queued");c.edit("fps",17);c.edit("cols",250);rec("union");
 if(i==4)c.setTarget("two");
 if(i==5){active=false;c.refresh();drain();}
 if(i==6){c.playback("pause");}
 if(i==7){c.playback("next");}
 timer();rec("first-expiry");
 if(i==0||i==1||i==2){c.refresh();rec("poll-gate");deliver(i);rec("ack");drain();}
 if(i==3){c.edit("fps",19);rec("newer");timer();rec("retry-while-inflight");deliver(1);rec("old-failure");drain();timer();rec("second-dispatch");deliver();drain();}
 if(i==6){deliver();drain();timer();rec("busy-retry");deliver();drain();}
 if(i==12){c.setTarget("two");deliver(1);rec("cancelled-ack");drain();}
 if(i==13){c.choose("unrelated.png");c.edit("fps",32);deliver(2);rec("stale-malformed-ack");drain();timer();rec("new-edit-dispatch");drain();}
 drain();rec("end");all.push_back({{"case",i},{"states",states},{"commands",cmd},{"signals",sig}});
 }
 std::cout<<all.dump()<<std::endl;return 0;
}
