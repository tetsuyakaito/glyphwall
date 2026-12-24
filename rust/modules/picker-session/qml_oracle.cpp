// SPDX-License-Identifier: GPL-3.0-or-later
// Reuse the identical deterministic seam, not a reimplementation of the controls.
#define main gf_session_unused_driver
#include "controller_oracle.cpp"
#undef main
#include <QQmlApplicationEngine>
#include <QQmlContext>
int main(int argc,char**argv){
 QGuiApplication app(argc,argv);if(argc!=2)return 2;root=QString::fromUtf8(argv[1]);active=at("a.png");
 Controller c;Library library;FolderState::attach(library,c,false);QQmlApplicationEngine engine;
 c.install(&engine);QObject::connect(&c,&Controller::followPlayback,&library,&Library::follow);
 library.install(&engine);QObject::connect(&library,&Library::selected,&c,&Controller::choose);
 QObject::connect(&library,&Library::cleared,&c,[&]{c.choose({});});
 engine.rootContext()->setContextProperty("picker",&c);engine.rootContext()->setContextProperty("library",&library);
 engine.load(QUrl("qrc:/Main.qml"));if(engine.rootObjects().isEmpty())return 3;
 auto page=engine.rootObjects().first();auto spin=page->findChild<QObject*>("interval");auto n=page->findChild<QObject*>("next");auto p=page->findChild<QObject*>("previous");if(!spin||!n||!p)return 4;
 library.openFolder(QUrl::fromLocalFile(root),active);QElapsedTimer t;t.start();while(library.scanning()&&t.elapsed()<4000){QCoreApplication::processEvents();QThread::msleep(2);}if(library.count()!=3)return 5;drain();
 auto capture=[&](const char*label){auto state=QString::fromStdString(gf::utf8(gf::xdgPath(true)));states.push_back({{"step",label},{"interval",c.intervalMinutes()},{"count",c.playlistCount()},{"row",library.current()},{"selected",val(c.source())},{"busy",c.busy()},{"commands",calls},{"history_bytes",file(QFileInfo(state).dir().filePath("picker.json"))}});};
 capture("initial-controls");
 if(!spin->property("enabled").toBool() || !spin->setProperty("value",17) || !QMetaObject::invokeMethod(spin,"valueModified"))return 6;
 capture("qml-spin-dispatched");drain();capture("qml-spin-ack");
 active=at("b.png");if(!n->property("enabled").toBool()||!QMetaObject::invokeMethod(n,"clicked"))return 7;drain();capture("qml-next-active");
 listed=false;c.refresh();drain();if(!p->property("enabled").toBool()||!QMetaObject::invokeMethod(p,"clicked"))return 8;capture("qml-prev-local");
 std::cout<<states.dump()<<std::endl;return 0;
}
