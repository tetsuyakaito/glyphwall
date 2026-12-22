#include "internal.hpp"
#include <glyphfall/ripple.hpp>
#include <wayland-client.h>
#include <wayland-egl.h>
#include "viewporter-client-protocol.h"
// The generated C header uses the C++ keyword as a parameter name.
#define namespace namespace_
#include "wlr-layer-shell-unstable-v1-client-protocol.h"
#undef namespace

#include <algorithm>
#include <cerrno>
#include <array>
#include <map>
#include <optional>
#include <poll.h>
#include <string_view>

namespace gf::native {
namespace {
struct Monitor {
    wl_output* output = nullptr;
    wl_surface* surface = nullptr;
    zwlr_layer_surface_v1* layer = nullptr;
    wp_viewport* viewport = nullptr;
    wl_callback* frame = nullptr;
    wl_egl_window* window = nullptr;
    EGLSurface target = EGL_NO_SURFACE;
    std::string name;
    Size mode{0, 0}, logical{0, 0}, size{0, 0};
    std::optional<std::array<float, 2>> cursor;
    int scale = 1, transform = 0;
    bool dirty = true, configured = false, closed = false, announced = false;

    static constexpr wl_output_listener info{
        [](void* data, wl_output*, int, int, int, int, int, const char*, const char*, int transform) {
            auto& m = *static_cast<Monitor*>(data);
            m.transform = transform;
            m.dirty = true;
        },
        [](void* data, wl_output*, uint32_t flags, int w, int h, int) {
            if (flags & WL_OUTPUT_MODE_CURRENT) {
                auto& m = *static_cast<Monitor*>(data);
                m.mode = {w, h};
                m.dirty = true;
            }
        },
        [](void* data, wl_output*) { static_cast<Monitor*>(data)->announced = true; },
        [](void* data, wl_output*, int scale) {
            auto& m = *static_cast<Monitor*>(data);
            m.scale = std::max(1, scale);
            m.dirty = true;
        },
        [](void* data, wl_output*, const char* name) { static_cast<Monitor*>(data)->name = name; },
        [](void*, wl_output*, const char*) {}};
    static constexpr zwlr_layer_surface_v1_listener events{
        [](void* data, zwlr_layer_surface_v1* layer, uint32_t serial, uint32_t w, uint32_t h) {
            auto& m = *static_cast<Monitor*>(data);
            zwlr_layer_surface_v1_ack_configure(layer, serial);
            m.logical = {int(w), int(h)};
            m.configured = true;
            m.dirty = true;
        },
        [](void* data, zwlr_layer_surface_v1*) { static_cast<Monitor*>(data)->closed = true; }};
    static constexpr wl_callback_listener done{[](void* data, wl_callback* cb, uint32_t) {
        wl_callback_destroy(cb);
        static_cast<Monitor*>(data)->frame = nullptr;
    }};

    void configure(wl_compositor* compositor, zwlr_layer_shell_v1* shell, wp_viewporter* views) {
        surface = wl_compositor_create_surface(compositor);
        layer = zwlr_layer_shell_v1_get_layer_surface(shell, surface, output,
                                                      ZWLR_LAYER_SHELL_V1_LAYER_BACKGROUND, "glyphfall");
        zwlr_layer_surface_v1_add_listener(layer, &events, this);
        zwlr_layer_surface_v1_set_size(layer, 0, 0);
        zwlr_layer_surface_v1_set_anchor(
            layer, ZWLR_LAYER_SURFACE_V1_ANCHOR_TOP | ZWLR_LAYER_SURFACE_V1_ANCHOR_BOTTOM |
                       ZWLR_LAYER_SURFACE_V1_ANCHOR_LEFT | ZWLR_LAYER_SURFACE_V1_ANCHOR_RIGHT);
        zwlr_layer_surface_v1_set_exclusive_zone(layer, -1);
        zwlr_layer_surface_v1_set_keyboard_interactivity(
            layer, ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_NONE);
        wl_region* empty = wl_compositor_create_region(compositor);
        wl_surface_set_input_region(surface, empty);
        wl_region_destroy(empty);
        if (views)
            viewport = wp_viewporter_get_viewport(views, surface);
        // Ask for geometry only. The first attached buffer maps the selected output.
        wl_surface_commit(surface);
    }

    void resize() {
        // Draw upright. The compositor applies rotation/reflection to our buffer.
        Size pixels = mode;
        if (transform & 1)
            std::swap(pixels.w, pixels.h);
        Size dest{logical.w ? logical.w : std::max(1, pixels.w / scale),
                  logical.h ? logical.h : std::max(1, pixels.h / scale)};
        if (viewport && pixels.w > 0 && pixels.h > 0) {
            wp_viewport_set_destination(viewport, dest.w, dest.h);
        } else {
            int s = wl_surface_get_version(surface) >= 3 ? scale : 1;
            if (wl_surface_get_version(surface) >= 3)
                wl_surface_set_buffer_scale(surface, s);
            pixels = {dest.w * s, dest.h * s};
        }
        if (window && size != pixels) {
            wl_egl_window_resize(window, pixels.w, pixels.h, 0, 0);
            if (frame)
                wl_callback_destroy(frame);
            frame = nullptr;
        } else if (window) {
            // A fractional scale change may alter only the logical destination.
            wl_surface_commit(surface);
        }
        size = pixels;
        dirty = false;
    }

    void destroy(Backend& host) {
        host.release(target);
        if (window)
            wl_egl_window_destroy(window);
        if (frame)
            wl_callback_destroy(frame);
        if (viewport)
            wp_viewport_destroy(viewport);
        if (layer)
            zwlr_layer_surface_v1_destroy(layer);
        if (surface)
            wl_surface_destroy(surface);
        if (wl_output_get_version(output) >= 3)
            wl_output_release(output);
        else
            wl_output_destroy(output);
    }
};

struct Wayland final : Backend {
    wl_display* display = nullptr;
    wl_registry* registry = nullptr;
    wl_compositor* compositor = nullptr;
    wl_seat* seat = nullptr;
    wl_pointer* pointer = nullptr;
    wl_surface* pointerSurface = nullptr;
    uint32_t seatName = 0;
    zwlr_layer_shell_v1* shell = nullptr;
    wp_viewporter* views = nullptr;
    std::map<uint32_t, Monitor> monitors;
    static void setPointer(Wayland& self, wl_surface* surface, double x, double y) {
        for (auto& [_, monitor] : self.monitors) {
            if (monitor.surface == surface && monitor.logical.w > 0 && monitor.logical.h > 0) {
                monitor.cursor =
                    normalizeCursor(x, y, 0, 0, {monitor.logical.w, monitor.logical.h});
                return;
            }
        }
    }
    static constexpr wl_pointer_listener pointerEvents{
        [](void* data, wl_pointer*, uint32_t, wl_surface* surface, wl_fixed_t x, wl_fixed_t y) {
            auto& self = *static_cast<Wayland*>(data);
            self.pointerSurface = surface;
            setPointer(self, surface, wl_fixed_to_double(x), wl_fixed_to_double(y));
        },
        [](void* data, wl_pointer*, uint32_t, wl_surface* surface) {
            auto& self = *static_cast<Wayland*>(data);
            if (self.pointerSurface == surface)
                self.pointerSurface = nullptr;
            for (auto& [_, monitor] : self.monitors)
                if (monitor.surface == surface)
                    monitor.cursor.reset();
        },
        [](void* data, wl_pointer*, wl_fixed_t x, wl_fixed_t y) {
            auto& self = *static_cast<Wayland*>(data);
            if (self.pointerSurface)
                setPointer(self, self.pointerSurface, wl_fixed_to_double(x), wl_fixed_to_double(y));
        }};
    static constexpr wl_seat_listener seatEvents{
        [](void* data, wl_seat* seat, uint32_t capabilities) {
            auto& self = *static_cast<Wayland*>(data);
            if ((capabilities & WL_SEAT_CAPABILITY_POINTER) && !self.pointer) {
                self.pointer = wl_seat_get_pointer(seat);
                wl_pointer_add_listener(self.pointer, &pointerEvents, &self);
            } else if (!(capabilities & WL_SEAT_CAPABILITY_POINTER) && self.pointer) {
                wl_pointer_destroy(self.pointer);
                self.pointer = nullptr;
                self.pointerSurface = nullptr;
                for (auto& [_, monitor] : self.monitors)
                    monitor.cursor.reset();
            }
        },
        [](void*, wl_seat*, const char*) {}};
    static constexpr wl_registry_listener globals{
        [](void* data, wl_registry* r, uint32_t id, const char* type, uint32_t version) {
            auto& self = *static_cast<Wayland*>(data);
            std::string_view t(type);
            if (t == "wl_compositor")
                self.compositor = static_cast<wl_compositor*>(
                    wl_registry_bind(r, id, &wl_compositor_interface, std::min(version, 4u)));
            else if (t == "zwlr_layer_shell_v1")
                self.shell = static_cast<zwlr_layer_shell_v1*>(
                    wl_registry_bind(r, id, &zwlr_layer_shell_v1_interface, std::min(version, 4u)));
            else if (t == "wp_viewporter")
                self.views =
                    static_cast<wp_viewporter*>(wl_registry_bind(r, id, &wp_viewporter_interface, 1));
            else if (t == "wl_seat") {
                self.seatName = id;
                self.seat = static_cast<wl_seat*>(
                    wl_registry_bind(r, id, &wl_seat_interface, std::min(version, 7u)));
                wl_seat_add_listener(self.seat, &seatEvents, &self);
            } else if (t == "wl_output") {
                auto& m = self.monitors[id];
                m.output = static_cast<wl_output*>(
                    wl_registry_bind(r, id, &wl_output_interface, std::min(version, 4u)));
                m.name = "WL-" + std::to_string(id);
                m.announced = version < 2;
                wl_output_add_listener(m.output, &Monitor::info, &m);
            }
        },
        [](void* data, wl_registry*, uint32_t id) {
            auto& self = *static_cast<Wayland*>(data);
            if (id == self.seatName) {
                if (self.pointer)
                    wl_pointer_destroy(self.pointer);
                if (self.seat)
                    wl_seat_destroy(self.seat);
                self.pointer = nullptr;
                self.seat = nullptr;
                self.pointerSurface = nullptr;
                self.seatName = 0;
            }
            auto& list = self.monitors;
            auto it = list.find(id);
            if (it != list.end())
                it->second.closed = true;
        }};

    void connect() {
        display = wl_display_connect(nullptr);
        if (!display)
            throw std::runtime_error(
                "Cannot connect to Wayland. Check WAYLAND_DISPLAY and XDG_RUNTIME_DIR");
        registry = wl_display_get_registry(display);
        wl_registry_add_listener(registry, &globals, this);
        check(wl_display_roundtrip(display));
        if (!compositor || !shell)
            throw std::runtime_error("Missing wl_compositor or zwlr_layer_shell_v1. Check wayland-info "
                                     "and use a compositor with layer-shell support");
        update();
        check(wl_display_roundtrip(display));
        update();
        initialize(EGL_PLATFORM_WAYLAND_EXT, display);
    }

    ~Wayland() override {
        for (auto& [_, m] : monitors)
            m.destroy(*this);
        terminate();
        if (pointer)
            wl_pointer_destroy(pointer);
        if (seat)
            wl_seat_destroy(seat);
        if (views)
            wp_viewporter_destroy(views);
        if (shell) {
            if (zwlr_layer_shell_v1_get_version(shell) >= 3)
                zwlr_layer_shell_v1_destroy(shell);
            else
                wl_proxy_destroy(reinterpret_cast<wl_proxy*>(shell));
        }
        if (compositor)
            wl_compositor_destroy(compositor);
        if (registry)
            wl_registry_destroy(registry);
        if (display) {
            wl_display_flush(display);
            wl_display_disconnect(display);
        }
    }

    static void check(int value) {
        if (value < 0)
            throw std::runtime_error("Wayland compositor disconnected or protocol error");
    }

    void update() {
        std::erase_if(monitors, [this](auto& pair) {
            auto& m = pair.second;
            if (m.closed)
                m.destroy(*this);
            return m.closed;
        });
        for (auto& [_, m] : monitors) {
            if (!m.surface)
                m.configure(compositor, shell, views);
            if (m.configured && m.dirty)
                m.resize();
        }
    }

    std::vector<Output> outputs() const override {
        std::vector<Output> result;
        for (auto& [_, m] : monitors)
            if (m.announced && m.configured)
                result.push_back({m.name, m.size, !m.frame});
        return result;
    }
    std::optional<std::array<float, 2>> cursor(const std::string& name) const override {
        for (const auto& [_, monitor] : monitors)
            if (monitor.name == name)
                return monitor.cursor;
        return {};
    }
    Monitor& find(const std::string& name) {
        for (auto& [_, m] : monitors)
            if (m.name == name)
                return m;
        throw std::runtime_error("Unknown Wayland output " + name);
    }
    void begin(const std::string& name) override {
        auto& m = find(name);
        if (!m.window) {
            m.window = wl_egl_window_create(m.surface, m.size.w, m.size.h);
            if (!m.window)
                throw std::runtime_error("Cannot create Wayland EGL window");
            m.target = eglCreateWindowSurface(egl, config, (EGLNativeWindowType)m.window, nullptr);
            if (!m.target)
                throw std::runtime_error("Cannot create Wayland EGL surface");
        }
        bind(m.target);
    }
    void present(const std::string& name) override {
        auto& m = find(name);
        m.frame = wl_surface_frame(m.surface);
        wl_callback_add_listener(m.frame, &Monitor::done, &m);
        swap(m.target);
    }
    void dispatch(int fd, int ms) override {
        if (wl_display_prepare_read(display) < 0) {
            check(wl_display_dispatch_pending(display));
            update();
            return;
        }
        int events;
        try {
            int sent = wl_display_flush(display);
            if (sent < 0 && errno != EAGAIN)
                check(sent);
            events = waitFor(wl_display_get_fd(display), fd, ms, sent < 0);
        } catch (...) {
            wl_display_cancel_read(display);
            throw;
        }
        if (events & (POLLIN | POLLERR | POLLHUP)) {
            check(wl_display_read_events(display));
            check(wl_display_dispatch_pending(display));
            update();
        } else
            wl_display_cancel_read(display);
    }
};
} // namespace
std::unique_ptr<Backend> wayland() {
    auto w = std::make_unique<Wayland>();
    w->connect();
    return w;
}
} // namespace gf::native
