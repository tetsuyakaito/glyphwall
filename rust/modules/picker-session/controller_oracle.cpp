// SPDX-License-Identifier: GPL-3.0-or-later
// Pinned Controller, FolderState, Library & production signal connections. Deterministic transport/preview only.
#include "Controller.hpp"
#include "Library.hpp"
#include "FolderState.hpp"
#include "Bridge.hpp"
#include "Preview.hpp"
#include <QGuiApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QPointer>
#include <QThread>
#include <deque>
#include <iostream>
#include <random>
using gf::Json;using gf::Args;
static std::deque<std::function<void()>> queue;
static Json calls=Json::array(),states=Json::array(),events=Json::array(),report;
static QString active,root;
static int cmdMode=0,statusMode=0,interval=2,count=3;
static bool supports=true,listed=true;
static QString at(const char* n){return QDir(root).filePath(n);}
static Json status(){Json o={{"outputs",Json::array({Json{{"output","Desk"},{"size",{1280,800}},{"source",active.toStdString()}},Json{{"output","Other"},{"size",{640,480}},{"source",at("c.png").toStdString()}}})},{"live_settings",true},{"explicit_overrides",true},{"playlist_count",count},{"playlist_active",listed},{"playlist",root.toStdString()},{"playlist_output","Desk"}};if(supports)o["interval_minutes"]=interval;if(statusMode==2)o["playlist_count"]="malformed";return o;}
void Bridge::send(Args a,std::function<void(Reply)> cb){
 calls.push_back(a);queue.push_back([self=QPointer<Bridge>(this),a=std::move(a),cb=std::move(cb)]() mutable{
 if(!self)return; Reply r;
 if(a[0]=="status"){if(statusMode==1){r.error="offline";r.absent=true;}else r.data=status();}
 else if(cmdMode==1){r.error="denied";}else if(cmdMode==2){r.data={{"ok",false}};}else if(cmdMode==3){r.timeout=true;r.error="timeout";}
 else {r.data={{"ok",true}};if(a[0]=="rotation")interval=std::stoi(a.at(2));if(a[0]=="set")active=QString::fromStdString(a.at(1));}
 cb(r);if(self)self->deleteLater();
 });}
struct Preview::Impl{}; Preview::Preview(QObject*q):QObject(q),p(std::make_unique<Impl>()){} Preview::~Preview()=default;
void Preview::start(PreviewRequest){} void Preview::cancel(){}
static void next(){if(queue.empty())return;auto f=std::move(queue.front());queue.pop_front();f();}
static void drain(){for(int i=0;!queue.empty();++i){if(i>40)std::abort();next();}}
static std::string val(QString x){return x.toStdString();}
static std::string file(QString p){QFile f(p);if(!f.open(QIODevice::ReadOnly))return "";return f.readAll().toStdString();}
int main(int argc,char**argv){
 QGuiApplication app(argc,argv);if(argc!=2)return 2;root=QString::fromUtf8(argv[1]);auto state=QString::fromStdString(gf::utf8(gf::xdgPath(true)));auto hist=QFileInfo(state).dir().filePath("picker.json");
 auto config=QString::fromStdString(gf::utf8(gf::xdgPath(false))); active=at("a.png");
 Controller c;Library library;FolderState::attach(library,c,false);
 QObject::connect(&c,&Controller::followPlayback,&library,&Library::follow);
 QObject::connect(&library,&Library::cleared,&c,[&](){c.choose({});});
 QObject::connect(&library,&Library::selected,&c,&Controller::choose);
 bool nested=false;
 QObject::connect(&c,&Controller::changed,[&](){events.push_back({"changed",val(c.source()),val(c.message()),c.intervalMinutes(),c.playlistCount(),c.busy()});});
 QObject::connect(&c,&Controller::followPlayback,[&](QString path){events.push_back({"follow",val(path)});if(nested){nested=false;c.playback("next");drain();}});
 QObject::connect(&c,&Controller::statusReceived,[&](QString dir,QString src){events.push_back({"status",val(dir),val(src)});});
 QObject::connect(&library,&Library::folderSelection,[&](QString dir,QString src){events.push_back({"history",val(dir),val(src)});});
 auto rec=[&](std::string k){states.push_back({{"step",k},{"minutes",c.intervalMinutes()},{"count",c.playlistCount()},{"selected",val(c.source())},{"active",val(c.activePath())},{"row",library.current()},{"busy",c.busy()},{"online",c.online()},{"error",c.error()},{"rendering",c.rendering()},{"message",val(c.message())},{"events",events.size()},{"commands",calls.size()},{"history_bytes",file(hist)},{"playlist_bytes",file(state)},{"config_bytes",file(config)}});};
 auto poll=[&](){c.refresh();drain();};
 // Open the real library once and wait only for its private folder scan.
 library.openFolder(QUrl::fromLocalFile(root),at("a.png"));QElapsedTimer t;t.start();while(library.scanning()&&t.elapsed()<4000){QCoreApplication::processEvents();QThread::msleep(2);}if(library.count()!=3)return 3;drain();rec("initial");
 c.setIntervalMinutes(-1);c.setIntervalMinutes(525601);c.setIntervalMinutes(2);rec("invalid-same-ignored");
 c.setIntervalMinutes(525600);rec("max-pending");c.setIntervalMinutes(44);rec("busy-ignored");drain();rec("max-ack");
 c.setIntervalMinutes(0);drain();rec("zero-ack");
 supports=false;count=1;poll();c.setIntervalMinutes(3);rec("legacy-interval"); c.playlist(root);drain();rec("legacy-playlist");
 statusMode=1;poll();c.setIntervalMinutes(4);rec("offline-start");c.setIntervalMinutes(0);rec("offline-off");
 supports=true;count=3;interval=7;statusMode=0;poll();rec("online-interval");
 c.apply(false);next();rec("file-apply-dispatched");drain();
 c.apply(true);next();rec("folder-apply-dispatched");drain();
 c.playlist(root);rec("modern-playlist-pending");drain();rec("modern-playlist");
 active=at("b.png");poll();rec("natural-follow-b");
 library.select(2);active=at("a.png");poll();rec("browse-elsewhere-no-follow");
 c.playback("next");active=at("b.png");next();rec("nav-before-status");drain();rec("nav-explicit-follow");
 c.playback("prev");library.select(2);active=at("a.png");drain();rec("nav-selection-won");
 c.playback("next");active=QString{};drain();rec("empty-defers-follow");active=at("a.png");poll();rec("pending-follows-live");
 c.playback("next");active=QString{};drain();c.playback("pause");active=at("b.png");drain();rec("nonnav-clears-follow");
 library.select(1);c.preview();active=at("a.png");poll();rec("rendering-suppresses-follow");c.cancel();
 c.playback("next");nested=true;drain();rec("reentrant-follow");
 cmdMode=1;c.setIntervalMinutes(13);drain();rec("rejected-rotation");cmdMode=2;c.playback("prev");drain();rec("missing-ack");cmdMode=3;c.playback("resume");drain();rec("timeout");cmdMode=0;
 statusMode=2;poll();rec("malformed-status");statusMode=0;listed=false;poll();rec("inactive-playlist");listed=true;
 std::mt19937 rng(471123);
 for(int i=0;i<420;i++){switch(rng()%18){
 case 0:c.setIntervalMinutes(int(rng()%13));break;case 1:c.playback("next");break;case 2:c.playback("prev");break;case 3:c.playback("resume");break;
 case 4:library.select(rng()%3);break;case 5:active=at((rng()&1)?"a.png":"b.png");break;
 case 6:listed=!listed;break;case 7:supports=!supports;break;case 8:c.refresh();break;case 9:next();break;
 case 10:drain();break;case 11:count=int(rng()%5);interval=int(rng()%15);break;
 case 12:c.setTarget((rng()&1)?"Desk":"Other");break;case 13:c.preview();break;case 14:c.cancel();break;
 case 15:cmdMode=rng()%4;break;case 16:c.playlist(root);break;case 17:statusMode=rng()%3;break;
 }rec("random-"+std::to_string(i));}drain();rec("final");
 std::cout<<Json{{"states",states},{"events",events},{"commands",calls}}.dump()<<std::endl;
}
