#include "internal.hpp"
#include <glyphfall/ripple.hpp>
#include <X11/Xatom.h>
#include <X11/Xutil.h>
#include <X11/extensions/Xrandr.h>
#include <X11/extensions/shape.h>
#include <map>
#include <poll.h>

namespace gf::native {
namespace {
struct Area {
    int x, y;
    Size size;
    bool operator==(const Area&) const = default;
};
struct ScreenWindow {
    Area area{};
    Window window = 0;
    Colormap colormap = 0;
    EGLSurface surface = EGL_NO_SURFACE;
};

struct X11 final : Backend {
    std::unique_ptr<Display, decltype(&XCloseDisplay)> displayHandle{nullptr, XCloseDisplay};
    Display* display = nullptr;
    Window root = 0;
    int randr = 0;
    bool useRandr = false;
    std::map<std::string, ScreenWindow> screens;

    void connect() {
        display = XOpenDisplay(nullptr);
        if (!display)
            throw std::runtime_error("Cannot open X11 display. Check DISPLAY and XAUTHORITY");
        displayHandle.reset(display);
        root = DefaultRootWindow(display);
        int event, error, major, minor;
        if (!XShapeQueryExtension(display, &event, &error) ||
            !XShapeQueryVersion(display, &major, &minor) || major < 1 || (major == 1 && minor < 1))
            throw std::runtime_error("X11 SHAPE 1.1 required for click-through backgrounds");
        useRandr = XRRQueryExtension(display, &randr, &error) &&
                   XRRQueryVersion(display, &major, &minor) && (major > 1 || (major == 1 && minor >= 3));
        if (useRandr)
            XRRSelectInput(display, root,
                           RRScreenChangeNotifyMask | RRCrtcChangeNotifyMask | RROutputChangeNotifyMask);
        XSelectInput(display, root, StructureNotifyMask);
        initialize(EGL_PLATFORM_X11_EXT, display);
        rescan();
    }

    void remove(ScreenWindow& s) {
        release(s.surface);
        if (s.window)
            XDestroyWindow(display, s.window);
        if (s.colormap)
            XFreeColormap(display, s.colormap);
    }
    ~X11() override {
        for (auto& [_, s] : screens)
            remove(s);
        terminate();
    }

    void rescan() {
        std::map<std::string, Area> active;
        if (useRandr) {
            XRRScreenResources* r = XRRGetScreenResourcesCurrent(display, root);
            if (!r)
                return;
            for (int i = 0; i < r->noutput; ++i) {
                auto out = XRRGetOutputInfo(display, r, r->outputs[i]);
                if (!out)
                    continue;
                if (out->crtc) {
                    if (auto c = XRRGetCrtcInfo(display, r, out->crtc)) {
                        if (c->width && c->height)
                            active[std::string(out->name, out->nameLen)] = {
                                c->x, c->y, {int(c->width), int(c->height)}};
                        XRRFreeCrtcInfo(c);
                    }
                }
                XRRFreeOutputInfo(out);
            }
            XRRFreeScreenResources(r);
        } else {
            XWindowAttributes a{};
            XGetWindowAttributes(display, root, &a);
            active["X11"] = {0, 0, {a.width, a.height}};
        }
        std::erase_if(screens, [&](auto& item) {
            if (active.contains(item.first))
                return false;
            remove(item.second);
            return true;
        });
        for (auto& [name, area] : active) {
            auto& s = screens[name];
            if (s.window && area != s.area)
                XMoveResizeWindow(display, s.window, area.x, area.y, area.size.w, area.size.h);
            s.area = area;
        }
    }
    std::vector<Output> outputs() const override {
        std::vector<Output> result;
        for (auto& [name, s] : screens)
            result.push_back({name, s.area.size, true});
        return result;
    }
    std::optional<std::array<float, 2>> cursor(const std::string& name) const override {
        auto it = screens.find(name);
        if (it == screens.end())
            return {};
        int rootX = 0, rootY = 0, windowX = 0, windowY = 0;
        Window rootReturn = 0, child = 0;
        unsigned int mask = 0;
        if (!XQueryPointer(display, root, &rootReturn, &child, &rootX, &rootY, &windowX, &windowY,
                           &mask))
            return {};
        const auto& area = it->second.area;
        if (rootX < area.x || rootY < area.y || rootX >= area.x + area.size.w ||
            rootY >= area.y + area.size.h)
            return {};
        return normalizeCursor(rootX, rootY, area.x, area.y, area.size);
    }

    void create(ScreenWindow& s) {
        EGLint id;
        if (!eglGetConfigAttrib(egl, config, EGL_NATIVE_VISUAL_ID, &id))
            throw std::runtime_error("Missing EGL visual ID");
        XVisualInfo key{};
        key.visualid = id;
        key.screen = DefaultScreen(display);
        int count;
        auto v = XGetVisualInfo(display, VisualIDMask | VisualScreenMask, &key, &count);
        if (!v)
            throw std::runtime_error("No matching X11 visual");
        auto& a = s.area;
        XSetWindowAttributes attrs{};
        attrs.override_redirect = True; // never ask the window manager to activate us
        attrs.colormap = s.colormap = XCreateColormap(display, root, v->visual, AllocNone);
        attrs.backing_store = Always;
        s.window = XCreateWindow(
            display, root, a.x, a.y, a.size.w, a.size.h, 0, v->depth, InputOutput, v->visual,
            CWOverrideRedirect | CWColormap | CWBorderPixel | CWBackPixel | CWBackingStore, &attrs);
        XFree(v);
        XShapeCombineRectangles(display, s.window, ShapeInput, 0, 0, nullptr, 0, ShapeSet, Unsorted);
        XStoreName(display, s.window, "glyphfall");
        XWMHints hints{};
        hints.flags = InputHint;
        hints.input = False;
        XSetWMHints(display, s.window, &hints);
        auto atom = [&](const char* name) { return XInternAtom(display, name, False); };
        Atom type = atom("_NET_WM_WINDOW_TYPE_DESKTOP");
        Atom state[] = {atom("_NET_WM_STATE_BELOW"), atom("_NET_WM_STATE_STICKY"),
                        atom("_NET_WM_STATE_SKIP_TASKBAR"), atom("_NET_WM_STATE_SKIP_PAGER")};
        XChangeProperty(display, s.window, atom("_NET_WM_WINDOW_TYPE"), XA_ATOM, 32, PropModeReplace,
                        reinterpret_cast<unsigned char*>(&type), 1);
        XChangeProperty(display, s.window, atom("_NET_WM_STATE"), XA_ATOM, 32, PropModeReplace,
                        reinterpret_cast<unsigned char*>(state), 4);
        s.surface = eglCreateWindowSurface(egl, config, s.window, nullptr);
        if (!s.surface)
            throw std::runtime_error("Cannot create X11 EGL surface");
        XLowerWindow(display, s.window);
        XMapWindow(display, s.window);
        XFlush(display);
    }
    void begin(const std::string& name) override {
        auto& s = screens.at(name);
        if (!s.window)
            create(s);
        bind(s.surface);
    }
    void present(const std::string& name) override {
        swap(screens.at(name).surface);
        XFlush(display);
    }
    void dispatch(int fd, int ms) override {
        if (!XPending(display)) {
            int events = waitFor(ConnectionNumber(display), fd, ms);
            if (events & (POLLHUP | POLLERR))
                throw std::runtime_error("X11 server disconnected");
            if (!(events & POLLIN))
                return;
        }
        bool changed = false;
        while (XPending(display)) {
            XEvent e;
            XNextEvent(display, &e);
            if (useRandr && e.type == randr + RRScreenChangeNotify)
                XRRUpdateConfiguration(&e);
            changed |=
                e.type == ConfigureNotify ||
                (useRandr && (e.type == randr + RRScreenChangeNotify || e.type == randr + RRNotify));
        }
        if (changed)
            rescan();
    }
};
} // namespace
std::unique_ptr<Backend> x11() {
    auto x = std::make_unique<X11>();
    x->connect();
    return x;
}
} // namespace gf::native
