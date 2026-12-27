// SPDX-License-Identifier: GPL-3.0-or-later
#include "Bridge.hpp"

#include <QCoreApplication>
#include <QEventLoop>
#include <QThread>
#include <QThreadPool>
#include <QTimer>

#include <optional>

int unrelated_original_source();

static void need(bool condition, const char* text) {
    if (!condition) qFatal("%s", text);
}

static Reply invoke(gf::Args args) {
    QEventLoop loop;
    std::optional<Reply> reply;
    QTimer::singleShot(2000, &loop, &QEventLoop::quit);
    auto* bridge = new Bridge(&loop);
    bridge->send(std::move(args), [&](Reply r) {
        need(QThread::currentThread() == QCoreApplication::instance()->thread(),
             "worker callback must return to Qt owner thread");
        reply = std::move(r);
        loop.quit();
    });
    if (!reply) loop.exec();
    need(reply.has_value(), "missing Qt worker callback");
    return std::move(*reply);
}

int main(int argc, char** argv) {
    QCoreApplication app(argc, argv);
    need(unrelated_original_source() == 42, "unrelated original source lost");
    const auto status = invoke({"status", "--json"});
    need(status.absent && !status.timeout && !status.error.isEmpty(), "absent classification");
    const auto set = invoke({"set", "C:/壁紙/雪 🚀.png"});
    need(!set.absent && !set.timeout && set.error.isEmpty() && set.data["ok"] == true,
         "Unicode and exact timeout round trip");
    const auto denied = invoke({"pause"});
    need(!denied.absent && !denied.timeout && !denied.error.isEmpty(),
         "access-denied must not trigger startup");
    const auto next = invoke({"next"});
    need(!next.absent && next.timeout && !next.error.isEmpty(), "timeout classification");
    const auto empty = invoke({});
    need(!empty.absent && !empty.timeout && empty.error == "Missing command", "empty request");
    bool called = false;
    auto* parent = new QObject;
    auto* pending = new Bridge(parent);
    pending->send({"prev"}, [&](Reply) { called = true; });
    delete parent;
    need(QThreadPool::globalInstance()->waitForDone(2000), "fixture transaction never returned");
    QCoreApplication::sendPostedEvents();
    need(!called, "callback after parent destruction");
    qInfo("PASS: source substitution, shared mock ABI, six Qt worker paths.");
}
