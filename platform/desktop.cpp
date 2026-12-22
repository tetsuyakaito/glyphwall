#include "internal.hpp"
#include <cerrno>
#include <cstdlib>
#include <poll.h>
#include <system_error>

namespace gf::native {
namespace {
void check(bool ok, const char* operation) {
    if (!ok)
        throw std::runtime_error(std::string(operation) + " (EGL error " +
                                 std::to_string(eglGetError()) + ")");
}
} // namespace

void Backend::initialize(EGLenum platform, void* native) {
    egl = eglGetPlatformDisplayEXT(platform, native, nullptr);
    check(egl != EGL_NO_DISPLAY && eglInitialize(egl, nullptr, nullptr),
          "Cannot initialize EGL display");
    check(eglBindAPI(EGL_OPENGL_API), "Desktop OpenGL unavailable");
    const EGLint attrs[] = {EGL_SURFACE_TYPE,
                            EGL_WINDOW_BIT,
                            EGL_RENDERABLE_TYPE,
                            EGL_OPENGL_BIT,
                            EGL_RED_SIZE,
                            8,
                            EGL_GREEN_SIZE,
                            8,
                            EGL_BLUE_SIZE,
                            8,
                            EGL_NONE};
    EGLint count = 0;
    check(eglChooseConfig(egl, attrs, &config, 1, &count) && count, "Missing EGL window config");
    const EGLint ctx[] = {EGL_CONTEXT_MAJOR_VERSION,
                          4,
                          EGL_CONTEXT_MINOR_VERSION,
                          3,
                          EGL_CONTEXT_OPENGL_PROFILE_MASK,
                          EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT,
                          EGL_NONE};
    context = eglCreateContext(egl, config, EGL_NO_CONTEXT, ctx);
    check(context != EGL_NO_CONTEXT, "OpenGL 4.3 core context required");
    bind(EGL_NO_SURFACE);
}

void Backend::bind(EGLSurface window) {
    check(eglMakeCurrent(egl, window, window, context), "Cannot bind desktop EGL surface");
    if (window) {
        // The event loop supplies the cadence. A hidden output must not block another one.
        eglSwapInterval(egl, 0);
        glBindFramebuffer(GL_FRAMEBUFFER, 0);
        // Surfaceless contexts can initially have GL_NONE for both buffers.
        glDrawBuffer(GL_BACK);
        glReadBuffer(GL_BACK);
    }
}

void Backend::release(EGLSurface window) {
    if (!window)
        return;
    if (eglGetCurrentSurface(EGL_DRAW) == window)
        eglMakeCurrent(egl, EGL_NO_SURFACE, EGL_NO_SURFACE, context);
    eglDestroySurface(egl, window);
}

void Backend::swap(EGLSurface window) {
    check(eglSwapBuffers(egl, window), "Desktop presentation failed");
}

void Backend::terminate() {
    if (!egl)
        return;
    eglMakeCurrent(egl, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
    if (context)
        eglDestroyContext(egl, context);
    eglTerminate(egl);
}

int waitFor(int nativeFd, int controlFd, int timeoutMs, bool writable) {
    pollfd fds[] = {{nativeFd, short(POLLIN | (writable ? POLLOUT : 0)), 0}, {controlFd, POLLIN, 0}};
    int rc = poll(fds, 2, timeoutMs);
    if (rc < 0 && errno != EINTR)
        throw std::system_error(errno, std::generic_category(), "poll desktop");
    return fds[0].revents;
}
} // namespace gf::native

namespace gf {
struct Desktop::Impl {
    std::string name;
    std::unique_ptr<native::Backend> backend;
};
Desktop::Desktop(std::string name) : p(std::make_unique<Impl>()) {
    if (name == "auto")
        name = (std::getenv("WAYLAND_DISPLAY") || std::getenv("WAYLAND_SOCKET")) ? "wayland" : "x11";
    if (name == "wayland")
        p->backend = native::wayland();
    else if (name == "x11")
        p->backend = native::x11();
    else
        throw std::invalid_argument("Expected backend auto, wayland or x11");
    p->name = std::move(name);
}
Desktop::~Desktop() = default;
std::string Desktop::backend() const {
    return p->name;
}
std::vector<Output> Desktop::outputs() const {
    return p->backend->outputs();
}
std::optional<std::array<float, 2>> Desktop::cursor(const std::string& name) const {
    return p->backend->cursor(name);
}
void Desktop::begin(const std::string& name) {
    p->backend->begin(name);
}
void Desktop::present(const std::string& name) {
    p->backend->present(name);
}
void Desktop::dispatch(int fd, int ms) {
    p->backend->dispatch(fd, ms);
}
} // namespace gf
