// SPDX-License-Identifier: GPL-3.0-or-later
#include "Controller.hpp"
#include "Library.hpp"
#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QThread>
#include <cstdio>

static bool waitUntil(auto predicate, int ms=12000) {
    QElapsedTimer clock;
    clock.start();
    do {
        QCoreApplication::processEvents(QEventLoop::AllEvents, 40);
        if (predicate()) return true;
        QThread::msleep(15);
    } while (clock.elapsed() < ms);
    return false;
}
static QString clean(const QString& s) { return QDir::cleanPath(QDir::fromNativeSeparators(s)); }

int main(int argc, char** argv) {
    if (!QDir::isAbsolutePath(qEnvironmentVariable("GF_TEST_HOME"))) return 9;
    QGuiApplication app(argc, argv);
    QQuickStyle::setStyle("Basic");
    if (app.arguments().size() != 2) return 10;
    Controller picker;
    Library library;
    QQmlApplicationEngine engine;
    picker.install(&engine);
    library.install(&engine);
    QObject::connect(&library,&Library::selected,&picker,&Controller::choose);
    engine.rootContext()->setContextProperty("library",&library);
    engine.rootContext()->setContextProperty("picker",&picker);
    engine.load(QUrl("qrc:/Main.qml"));
    if (engine.rootObjects().isEmpty()) return 11;
    auto fail=[&](int n) { fprintf(stderr,"GUI smoke stage %d: %s\n",n,qPrintable(picker.property("message").toString())); return n; };
    auto root=engine.rootObjects().first();
    auto preview=root->findChild<QObject*>("preview");
    auto apply=root->findChild<QObject*>("apply");
    if (!preview || !apply) return fail(12);
    picker.refresh();
    if (!waitUntil([&]{return picker.property("online").toBool();})) return fail(13);
    const auto path=app.arguments().at(1);
    picker.choose(path);
    picker.edit("transition","none");
    picker.edit("fps",30);
    if (!waitUntil([&]{return preview->property("enabled").toBool();})) return fail(14);
    if (!QMetaObject::invokeMethod(preview,"clicked",Qt::DirectConnection)) return fail(15);
    if (!waitUntil([&]{return !picker.property("rendering").toBool() && !picker.property("frameUrl").toString().isEmpty();})) return fail(16);
    puts("PASS: original QML Preview handler produced a native frame");
    if (!waitUntil([&]{return apply->property("enabled").toBool();})) return fail(17);
    if (!QMetaObject::invokeMethod(apply,"clicked",Qt::DirectConnection)) return fail(18);
    if (!waitUntil([&]{return clean(picker.property("activePath").toString()).compare(clean(path),Qt::CaseInsensitive)==0;})) return fail(19);
    puts("PASS: original QML Apply handler selected the fixture on the running Rust daemon");
}
