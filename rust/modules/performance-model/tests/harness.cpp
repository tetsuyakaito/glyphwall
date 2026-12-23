// SPDX-License-Identifier: GPL-3.0-or-later
#include "PerformanceModel.hpp"
#include <glyphfall/control.hpp>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <iostream>
#include <memory>
#include <stdexcept>
// Deliberately never link a socket/daemon. On both sides only the path provider
// is changed; PerformanceModel itself owns real QFile/QSaveFile transactions.
static QString fixture;
namespace gf {
Path xdgPath(bool) {
    return Path(fixture.toStdString()) / "config.json";
}
} // namespace gf
static QString prefs() {
    return fixture + "/performance.json";
}
static void put(QString path, const QByteArray& bytes) {
    QFile f(path);
    if (!f.open(QIODevice::WriteOnly) || f.write(bytes) != bytes.size())
        throw std::runtime_error("fixture write");
}
static QByteArray read() {
    QFile f(prefs());
    if (!f.open(QIODevice::ReadOnly))
        return {};
    return f.readAll();
}
static QString digest(const QByteArray& b) {
    return QCryptographicHash::hash(b, QCryptographicHash::Sha256).toHex();
}
static QQuickItem* item(QQuickItem* p, const QString& s) {
    if (p->objectName() == s)
        return p;
    for (auto c : p->childItems())
        if (auto found = item(c, s))
            return found;
    return nullptr;
}
static void need(bool v, const char* what) {
    if (!v)
        throw std::runtime_error(what);
}
static void panel(PerformanceModel& model, const QString& qml) {
    QQmlEngine engine;
    engine.rootContext()->setContextProperty("performanceModel", &model);
    engine.rootContext()->setContextProperty("picker", QVariantMap{{"performanceReason", ""}});
    QQmlComponent c(&engine, QUrl::fromLocalFile(qml));
    if (c.isError())
        throw std::runtime_error(c.errorString().toStdString());
    std::unique_ptr<QObject> root(c.create());
    auto* section = qobject_cast<QQuickItem*>(root.get());
    need(section, "Could not load original Performance.qml");
    QQuickWindow window;
    section->setParentItem(window.contentItem());
    section->setWidth(280);
    window.resize(280, 800);
    window.show();
    QCoreApplication::processEvents();
    auto toggle = item(section, "performance");
    need(toggle, "Missing performance toggle");
    toggle->setProperty("checked", true);
    auto selector = item(section, "playback-fullscreen");
    need(selector, "No fullscreen selector");
    need(selector->property("currentIndex").toInt() == 1, "Wrong initial fullscreen selection");
    selector->setProperty("currentIndex", 2);
    need(QMetaObject::invokeMethod(selector, "activated", Q_ARG(int, 2)),
         "Fullscreen activated handler");
    need(model.values().value("fullscreen").toInt() == 2 && model.error().isEmpty(),
         "Fullscreen handler did not save");
    model.choose(QUrl::fromLocalFile(fixture + "/日本.EXE"), -1);
    QCoreApplication::processEvents();
    auto match = item(section, "match-0");
    need(match, "Missing per-app match selector");
    match->setProperty("currentIndex", 1);
    need(QMetaObject::invokeMethod(match, "activated", Q_ARG(int, 1)), "Match activated handler");
    need(model.values().value("rules").toList().at(0).toMap().value("filenameOnly").toBool(),
         "Match handler did not edit");
    PerformanceModel reopened;
    need(reopened.values() == model.values(), "Saved state lost on reopen");
    std::cout
        << "PASS actual Performance.qml fullscreen and per-app match handlers; persisted and reopened; Qt " << qVersion()
        << std::endl;
    section->setParentItem(nullptr);
}
int main(int argc, char** argv) {
    try {
        QGuiApplication app(argc, argv);
        if (argc < 2)
            return 2;
        fixture = QString::fromLocal8Bit(argv[1]);
        need(QDir(fixture).exists() && QFileInfo(fixture).isAbsolute(), "fixture must exist");
        QFile::remove(prefs());
        put(fixture + "/日本.EXE", "local inert fixture");
        put(fixture + "/Other.exe", "local inert fixture");
        std::unique_ptr<PerformanceModel> models[2];
        int signalsSeen[2] = {0, 0};
        auto init = [&](int i) {
            models[i] = std::make_unique<PerformanceModel>();
            signalsSeen[i] = 0;
            QObject::connect(models[i].get(), &PerformanceModel::changed, [&, i] { ++signalsSeen[i]; });
        };
        init(0);
        init(1);
        if (argc == 3) {
            panel(*models[0], QString::fromLocal8Bit(argv[2]));
            return 0;
        }
        std::string line;
        while (std::getline(std::cin, line)) {
            const auto q = QJsonDocument::fromJson(QByteArray::fromStdString(line)).object();
            const auto op = q["op"].toString(), key = q["k"].toString();
            int ix = q["i"].toInt(), side = q["side"].toInt();
            need(side == 0 || side == 1, "side");
            auto& m = *models[side];
            bool invoked = true;
            if (op == "raw")
                put(prefs(), QByteArray::fromBase64(q["b"].toString().toLatin1()));
            else if (op == "unlink")
                QFile::remove(prefs());
            else if (op == "reopen")
                init(side);
            else if (op == "reload")
                invoked = QMetaObject::invokeMethod(&m, "reload");
            else if (op == "set")
                invoked = QMetaObject::invokeMethod(&m, "setValue", Q_ARG(QString, key),
                                                    Q_ARG(int, q["v"].toInt()));
            else if (op == "edit")
                invoked = QMetaObject::invokeMethod(&m, "edit", Q_ARG(int, ix), Q_ARG(QString, key),
                                                    Q_ARG(QVariant, q["v"].toVariant()));
            else if (op == "up" || op == "remove")
                invoked =
                    QMetaObject::invokeMethod(&m, op == "up" ? "moveUp" : "remove", Q_ARG(int, ix));
            else if (op == "choose") {
                auto path = q["p"].toString();
                QUrl url =
                    path.startsWith("https:") ? QUrl(path) : QUrl::fromLocalFile(fixture + "/" + path);
                invoked = QMetaObject::invokeMethod(&m, "choose", Q_ARG(QUrl, url), Q_ARG(int, ix));
            } else
                throw std::runtime_error("unknown command");
            need(invoked, "unavailable QML method");
            auto disk = read();
            QJsonObject o{
                {"file", digest(disk)}, {"exists", QFileInfo::exists(prefs())}, {"n", disk.size()}};
            for (int i = 0; i < 2; i++) {
                const auto config =
                    QJsonDocument::fromVariant(models[i]->values()).toJson(QJsonDocument::Compact);
                o[QString("m%1").arg(i)] = digest(config);
                o[QString("e%1").arg(i)] = models[i]->error();
                o[QString("s%1").arg(i)] = signalsSeen[i];
            }
            std::cout << QJsonDocument(o).toJson(QJsonDocument::Compact).toStdString() << '\n';
        }
        return 0;
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
