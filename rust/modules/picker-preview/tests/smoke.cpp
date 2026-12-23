// SPDX-License-Identifier: GPL-3.0-or-later
#include "Controller.hpp"
#include "Library.hpp"
#include <QElapsedTimer>
#include <QGuiApplication>
#include <QMouseEvent>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickImageProvider>
#include <QQuickItem>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QResource>
#include <QThread>
#include <functional>
#include <iostream>
static void wait(std::function<bool()> predicate, const char* detail, int ms = 8000) {
    QElapsedTimer start;
    start.start();
    do {
        QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
        if (predicate()) return;
        QThread::msleep(3);
    } while (start.elapsed() < ms);
    throw std::runtime_error(detail);
}
static void click(QQuickWindow* w, QQuickItem* item) {
    if (!item || !item->isVisible() || !item->isEnabled())
        throw std::runtime_error("QML Preview button is unavailable.");
    const auto scene = item->mapToScene(item->boundingRect().center());
    if (!QRectF(QPointF(), QSizeF(w->size())).contains(scene))
        throw std::runtime_error("QML Preview button is outside the window.");
    // Trigger the original QML clicked handler without an OS pointer device.
    if (!QMetaObject::invokeMethod(item, "clicked", Qt::DirectConnection))
        throw std::runtime_error("Cannot activate the original QML Preview action.");
}
int main(int argc, char** argv) {
    try {
        QGuiApplication app(argc, argv);
        if (argc != 5 || !QResource::registerResource(QString::fromUtf8(argv[1])))
            throw std::runtime_error("Usage: smoke original-ui.rcc still.png motion.mp4 result.png");
        QQuickStyle::setStyle("Basic");
        Controller picker;
        Library library;
        QQmlApplicationEngine engine;
        picker.install(&engine);
        library.install(&engine);
        QObject::connect(&library, &Library::selected, &picker, &Controller::choose);
        engine.rootContext()->setContextProperty("library", &library);
        engine.rootContext()->setContextProperty("picker", &picker);
        engine.load(QUrl("qrc:/Main.qml"));
        auto w = engine.rootObjects().isEmpty() ? nullptr : qobject_cast<QQuickWindow*>(engine.rootObjects().front());
        if (!w) throw std::runtime_error("Pinned Main.qml failed to load.");
        wait([&] { return w->isExposed(); }, "Qt window not exposed.");
        auto button = w->findChild<QQuickItem*>("preview");
        library.openFile(QUrl::fromLocalFile(QString::fromUtf8(argv[2])));
        wait([&] { return !picker.source().isEmpty(); }, "Fixture was not selected.");
        picker.edit("transition", "none");
        picker.edit("cols", 128);
        picker.edit("fit", "contain");
        const auto before = picker.settings();
        picker.edit("fps", 30);
        auto wanted = before;
        wanted["fps"] = 30;
        if (picker.settings() != wanted) throw std::runtime_error("FPS changed unrelated settings.");
        click(w, button);
        if (!picker.rendering()) throw std::runtime_error("Preview button did not start real rendering.");
        wait([&] { return !picker.rendering(); }, "Still preview did not complete.");
        if (picker.error() || picker.progress() != 1. || picker.frameUrl().isEmpty())
            throw std::runtime_error("Still preview failed: " + picker.message().toStdString());
        auto provider = dynamic_cast<QQuickImageProvider*>(engine.imageProvider("preview"));
        if (!provider) throw std::runtime_error("Missing actual painter image provider.");
        QSize size;
        const auto output = provider->requestImage({}, &size, {});
        if (output.isNull() || !output.save(QString::fromUtf8(argv[4])))
            throw std::runtime_error("Cannot save the actual QML preview frame.");
        auto first = picker.frameUrl();
        library.openFile(QUrl::fromLocalFile(QString::fromUtf8(argv[3])));
        wait([&] { return picker.source().endsWith(".mp4"); }, "Video fixture was not selected.");
        click(w, button);
        wait([&] { return picker.frameUrl() != first; }, "Video preview had no real rendered frame.");
        wait([&] { return !picker.rendering(); }, "Video preview did not finish.");
        if (picker.error() || picker.progress() != 1.)
            throw std::runtime_error("Video did not reach its final sample: "+picker.message().toStdString());
        click(w, button);
        if (!picker.rendering()) throw std::runtime_error("Video restart did not begin.");
        click(w, button);
        if (picker.rendering() || picker.message() != "Preview cancelled.")
            throw std::runtime_error("Video preview wasn't cancelled by the original QML button.");
        std::cout << "PASS: original Main.qml Preview button; " << size.width() << "x" << size.height()
                  << " real still; video completed and cancelled; FPS retained unrelated settings.\n";
        return 0;
    } catch (const std::exception& e) { std::cerr << e.what() << '\n'; return 1; }
}
