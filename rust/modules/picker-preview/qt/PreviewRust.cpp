// SPDX-License-Identifier: GPL-3.0-or-later
// Transitional Qt adapter: the thread/queued QObject signal ownership mirrors
// original gui/Preview.cpp. FFmpeg, graphics, timing decisions and RGBA come from Rust.
#include "Preview.hpp"
#include <glyphfall/app.hpp>
#include <atomic>
#include <chrono>
#include <cmath>
#include <condition_variable>
#include <cstdint>
#include <memory>
#include <mutex>
#include <optional>
#include <thread>
using FrameCall = int (*)(void*, const std::uint8_t*, std::size_t, int, int, double,
                          const std::uint8_t*, std::size_t, double, int);
extern "C" std::uint8_t* gf_preview_run(const std::uint8_t*, std::size_t, void*,
                                        int (*)(void*), FrameCall, std::size_t*);
extern "C" void gf_preview_free(std::uint8_t*, std::size_t);

struct Preview::Impl {
    Preview* owner;
    std::mutex mutex;
    std::condition_variable wake;
    std::optional<PreviewRequest> pending;
    std::atomic<quint64> generation = 0;
    bool closing = false, queued = false;
    std::thread worker;

    explicit Impl(Preview* owner) : owner(owner), worker([this] { run(); }) {}
    ~Impl() { replace({}, true); worker.join(); }

    void replace(std::optional<PreviewRequest> request, bool close = false) {
        std::lock_guard lock(mutex);
        ++generation;
        pending = std::move(request);
        closing = close;
        wake.notify_one();
    }
    void run() {
        for (;;) {
            std::unique_lock lock(mutex);
            wake.wait(lock, [&] { return closing || (pending && !queued); });
            if (closing) return;
            const auto job = generation.load();
            auto request = std::move(*pending);
            pending.reset();
            lock.unlock();
            QString error;
            try { render(request, job); }
            catch (const std::exception& e) { error = QString::fromUtf8(e.what()); }
            if (job == generation)
                QMetaObject::invokeMethod(owner, [this, job, id=request.id, error] {
                    if (job == generation) emit owner->finished(id, error);
                }, Qt::QueuedConnection);
        }
    }
    struct Context {
        Impl* self;
        quint64 job, id;
    };
    static int current(void* p) noexcept {
        auto& c = *static_cast<Context*>(p);
        return c.job == c.self->generation;
    }
    static int post(void* p, const std::uint8_t* frame, std::size_t len, int w, int h,
                    double progress, const std::uint8_t* note, std::size_t note_len,
                    double delay, int done) noexcept {
        try {
            using Clock = std::chrono::steady_clock;
            const auto deadline = Clock::now() + std::chrono::duration<double>(delay);
            const auto context = *static_cast<Context*>(p);
            auto self = context.self;
            if (w < 1 || h < 1 || w > 8192 || h > 8192 ||
                len != static_cast<std::size_t>(w) * h * 4 || note_len > 128)
                return -1;
            if (context.job != self->generation) return 0;
            // The Rust buffer is alive only during this callback.
            const auto image = QImage(frame, w, h, w * 4, QImage::Format_RGBA8888).copy();
            if (image.isNull()) return -1;
            const auto label = QString::fromUtf8(reinterpret_cast<const char*>(note), note_len);
            std::unique_lock lock(self->mutex);
            if (context.job != self->generation) return 0;
            self->queued = true;
            if (!QMetaObject::invokeMethod(self->owner, [context, image, progress, label] {
                {
                    std::lock_guard guard(context.self->mutex);
                    context.self->queued = false;
                    context.self->wake.notify_one();
                }
                if (context.job == context.self->generation)
                    emit context.self->owner->frame(context.id, image, progress, label);
            }, Qt::QueuedConnection)) {
                self->queued = false;
                return -1;
            }
            if (done) return 1;
            self->wake.wait_until(lock, deadline, [&] { return context.job != self->generation; });
            self->wake.wait(lock, [&] { return !self->queued || context.job != self->generation; });
            return context.job == self->generation;
        } catch (...) { return -1; }
    }
    void render(const PreviewRequest& r, quint64 job) {
        Context context{this, job, r.id};
        const auto args = gf::Json{
            {"width", r.size.w}, {"height", r.size.h}, {"root", gf::utf8(r.root)},
            {"source", gf::utf8(r.source)}, {"outgoing", gf::utf8(r.outgoing)},
            {"old_time", std::isfinite(r.oldTime) ? gf::Json(r.oldTime) : gf::Json(nullptr)},
            {"settings", gf::serializeSettings(r.settings)}, {"old_settings", gf::serializeSettings(r.oldSettings)},
        }.dump();
        std::size_t error_len = 0;
        auto ptr = gf_preview_run(reinterpret_cast<const std::uint8_t*>(args.data()), args.size(),
                                  &context, &current, &post, &error_len);
        auto cleanup = [error_len](std::uint8_t* p) { gf_preview_free(p, error_len); };
        const std::unique_ptr<std::uint8_t, decltype(cleanup)> error(ptr, cleanup);
        if (error) throw std::runtime_error(std::string(reinterpret_cast<const char*>(ptr), error_len));
    }
};

Preview::Preview(QObject* parent) : QObject(parent), p(std::make_unique<Impl>(this)) {}
Preview::~Preview() = default;
void Preview::start(PreviewRequest request) { p->replace(std::move(request)); }
void Preview::cancel() { p->replace({}); }
