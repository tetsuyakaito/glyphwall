// SPDX-License-Identifier: GPL-3.0-or-later
// Exercise actual pinned Qt Controller signals, getters and entry points; only
// the asynchronous transport/preview are bounded deterministic test doubles.
#include "Controller.hpp"
#include "Bridge.hpp"
#include "Preview.hpp"
#include <QGuiApplication>
#include <QEvent>
#include <QFile>
#include <QPointer>
#include <deque>
#include <iostream>
#include <random>
using gf::Json; using gf::Args;
static Preview* previewer;
static quint64 activeId=0;
static bool onCancel=false;
static int width=1280, cancels=0;
static QString activePath;
static Json calls=Json::array(), states=Json::array(), ids=Json::array();
static std::deque<std::function<void()>> transport;
void Bridge::send(Args args,std::function<void(Reply)> done) {
 calls.push_back(args);
 transport.push_back([self=QPointer<Bridge>(this),a=std::move(args),cb=std::move(done)]() mutable {
   if(!self)return;Reply r;
   if(a.at(0)=="status")
     r.data={{"outputs",Json::array({Json{{"output","Test"},{"size",{width,800}},{"source",activePath.toStdString()},{"pts",0}}})},
             {"explicit_overrides",true},{"live_settings",true},{"interval_minutes",0},{"playlist_count",0}};
   else{r.data={{"ok",true}};if(a.at(0)=="set")activePath=QString::fromStdString(a.at(1));}
   cb(r);if(self)self->deleteLater();
 });
}
struct Preview::Impl {};
Preview::Preview(QObject* owner):QObject(owner),p(std::make_unique<Impl>()){previewer=this;}
Preview::~Preview()=default;
void Preview::start(PreviewRequest r){activeId=r.id;ids.push_back(r.id);}
void Preview::cancel(){++cancels;if(onCancel && activeId)emit frame(activeId,QImage(1,1,QImage::Format_ARGB32),0.75,"sync cancel callback");}
static void drain(){for(int i=0;!transport.empty();++i){if(i>50)std::abort();auto f=std::move(transport.front());transport.pop_front();f();}}
static void frame(quint64 id,double f,QString note){QMetaObject::invokeMethod(previewer,[=](){emit previewer->frame(id,QImage(2,2,QImage::Format_ARGB32),f,note);},Qt::QueuedConnection);}
static void finish(quint64 id,QString e={}){QMetaObject::invokeMethod(previewer,[=](){emit previewer->finished(id,e);},Qt::QueuedConnection);}
static void deliveries(){QCoreApplication::sendPostedEvents(previewer,QEvent::MetaCall);}
int main(int argc,char**argv){
 QGuiApplication app(argc,argv);if(argc!=3)return 1;const QString src=QString::fromUtf8(argv[1]),alt=QString::fromUtf8(argv[2]);
 Controller c;int signalsSeen=0;QObject::connect(&c,&Controller::changed,[&]{++signalsSeen;});
 auto rec=[&](std::string k){states.push_back({{"step",k},{"signals",signalsSeen},{"generations",ids.size()},{"cancelCalls",cancels},{"outgoing",calls.size()},{"source",c.source().toStdString()},{"rendering",c.rendering()},{"ready",c.canReplay()},{"canApply",c.canApply()},{"busy",c.busy()},{"stale",c.stale()},{"error",c.error()},{"progress",c.progress()},{"url",c.frameUrl().toStdString()},{"note",c.note().toStdString()},{"message",c.message().toStdString()}});};
 c.refresh();drain();c.choose(src);c.setTarget("Test");rec("initial-no-preview");c.apply(false);rec("no-preview-apply-pending");drain();rec("no-preview-apply-ack");
 c.preview();auto one=activeId;rec("start");frame(one+1,.3,"future");finish(one+1,"late error");deliveries();rec("wrong-generation-ignored");
 frame(one,.2,"A");deliveries();rec("first-frame");finish(one);deliveries();rec("finished-ready");finish(one,"duplicate");frame(one,.5,"duplicate");deliveries();rec("duplicates-ignored");
 c.replay();auto two=activeId;rec("replay");frame(one,.8,"late");finish(one);deliveries();rec("replay-stale-ignored");
 frame(two,.4,"current");deliveries();rec("replay-current");onCancel=true;c.cancel();rec("cancel-with-sync-frame");onCancel=false;finish(two);deliveries();rec("finish-after-cancel");
 c.preview();auto three=activeId;frame(three,.7,"before-error");finish(three,"decoder error");deliveries();rec("finish-error");
 c.preview();auto four=activeId;{QFile f(src);if(!f.open(QIODevice::Append))return 4;f.write("changed",7);}finish(four);deliveries();rec("file-change-invalidates");c.apply(false);drain();rec("file-new-apply");
 c.preview();auto five=activeId;width=1270;c.refresh();drain();rec("geometry-invalidates");frame(five,1,"late geometry");finish(five);deliveries();rec("old-geometry-ignored");
 c.preview();auto six=activeId;frame(six,.5,"go");deliveries();onCancel=true;c.preview();auto seven=activeId;rec("replace-reentrant-frame-before-new-start");onCancel=false;finish(six);deliveries();rec("replacement-old-finish");finish(seven);deliveries();rec("replacement-finished");
 c.apply(false);frame(seven,.5,"busy-old");deliveries();rec("ready-apply-pending");drain();rec("ready-apply-ack");
 c.preview();auto eight=activeId;c.choose(alt);frame(eight,.4,"late");finish(eight);deliveries();rec("choose-invalidates");
 std::mt19937 rng(4941);
 for(int i=0;i<420;i++){auto id=activeId;switch(rng()%17){
 case 0:c.preview();break;case 1:c.replay();break;case 2:c.cancel();break;
 case 3:frame(id,.25,"live");break;case 4:frame(id?id-1:7,.67,"old");break;
 case 5:finish(id);break;case 6:finish(id,"bad");break;case 7:finish(id+1);break;
 case 8:c.choose((rng()&1)?src:alt);break;case 9:c.edit("fps",int(15+rng()%45));break;
 case 10:c.apply(false);break;case 11:c.setTarget((rng()&1)?"Test":"Missing");break;
 case 12:c.refresh();break;case 13:width=1260+(rng()%5);c.refresh();break;
 case 14:drain();break;case 15:deliveries();break;case 16:c.choose({});break;}
 rec("rand-"+std::to_string(i));}
 deliveries();drain();rec("drained");
 std::cout<<Json{{"states",states},{"commands",calls},{"starts",ids}}.dump()<<std::endl;
}
