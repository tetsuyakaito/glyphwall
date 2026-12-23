// SPDX-License-Identifier: GPL-3.0-or-later
#include "Bridge.hpp"
#include <QSocketNotifier>
#include <QTimer>
#include <cstdint>
#include <memory>
#include <utility>

extern "C" void* gf_picker_wire_start(const std::uint8_t*, std::size_t);
extern "C" int gf_picker_wire_plan(void*, int*, int*);
extern "C" std::uint8_t* gf_picker_wire_event(void*, int, std::size_t*);
extern "C" void gf_picker_wire_drop(void*);
extern "C" void gf_picker_wire_free(std::uint8_t*, std::size_t);
extern "C" std::uint8_t* gf_picker_wire_xdg_path(int, std::size_t*, int*);
#ifdef GF_PICKER_TEST_MOCK
extern "C" void* gf_picker_wire_start_mock(const std::uint8_t*, std::size_t);
#endif

Bridge::~Bridge() { gf_picker_wire_drop(session); }
void Bridge::finish(Reply reply) {
    if (!callback) return;
    auto done = std::move(callback);
    callback = nullptr;
    gf_picker_wire_drop(std::exchange(session, nullptr));
    deleteLater();
    done(std::move(reply));
}
void Bridge::deliver(int event) {
    if (!session || !callback) return;
    std::size_t len = 0;
    auto raw = gf_picker_wire_event(session, event, &len);
    if (!raw) {
        if (event != 0) finish({{}, "Rust picker control exchange did not complete."});
        return;
    }
    auto cleanup = [len](auto ptr) { gf_picker_wire_free(ptr, len); };
    const std::unique_ptr<std::uint8_t, decltype(cleanup)> reply(raw, cleanup);
    try {
        const auto json = gf::Json::parse(raw, raw + len);
        finish({json.at("data"), QString::fromStdString(json.at("error").get<std::string>()),
                json.at("absent").get<bool>(), json.at("timeout").get<bool>()});
    } catch (const std::exception& e) {
        finish({{}, QString::fromUtf8(e.what())});
    }
}
void Bridge::send(gf::Args args, std::function<void(Reply)> then) {
    callback = std::move(then);
    QTimer::singleShot(0, this, [this, args=std::move(args)]{
        try {
            const bool useMock =
#ifdef GF_PICKER_TEST_MOCK
                mock.is_object();
#else
                false;
#endif
            // Qt-originated arguments are valid UTF-8 from QString. Rust owns the v1 wire encoding.
            auto body = gf::Json(args).dump();
#ifdef GF_PICKER_TEST_MOCK
            if (useMock) {
                mock["args"] = args;
                body = mock.dump();
                session = gf_picker_wire_start_mock(reinterpret_cast<const std::uint8_t*>(body.data()), body.size());
            } else
#endif
                session = gf_picker_wire_start(reinterpret_cast<const std::uint8_t*>(body.data()), body.size());
            int fd = -1, timeout = 0;
            const auto plan = gf_picker_wire_plan(session, &fd, &timeout);
            if (plan < 0) return finish({{}, "Cannot start Rust picker control exchange."});
            if (plan == 0) return deliver(0);
#ifdef GF_PICKER_TEST_MOCK
            if (useMock) {
                if (mockDelay >= 0) QTimer::singleShot(mockDelay, this, [this]{deliver(1);});
                QTimer::singleShot(timeout, this, [this]{deliver(2);});
                return;
            }
#endif
            (void)useMock;
            auto notifier = new QSocketNotifier(fd, QSocketNotifier::Read, this);
            connect(notifier, &QSocketNotifier::activated, this, [this, notifier]{
                notifier->setEnabled(false);
                deliver(1);
            });
            QTimer::singleShot(timeout, this, [this, notifier]{
                notifier->setEnabled(false);
                deliver(2);
            });
        } catch (const std::exception& e) {
            finish({{}, QString::fromUtf8(e.what())});
        }
    });
}

gf::Path gf::xdgPath(bool state) {
    std::size_t len = 0;
    int isError = 0;
    auto p = gf_picker_wire_xdg_path(int(state), &len, &isError);
    auto cleanup = [len](auto ptr){ gf_picker_wire_free(ptr, len); };
    const std::unique_ptr<std::uint8_t, decltype(cleanup)> path(p, cleanup);
    if (!p) throw std::runtime_error("Cannot resolve Rust picker path.");
    std::string bytes(reinterpret_cast<const char*>(p), len);
    if (isError) throw std::runtime_error(bytes);
    return gf::Path(std::move(bytes));
}
