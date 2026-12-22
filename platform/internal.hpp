#pragma once
#include <glyphfall/platform.hpp>
#include <epoxy/egl.h>
#include <epoxy/gl.h>
#include <optional>
#include <stdexcept>

namespace gf::native {
// One EGL context survives connector loss. Individual windows own only surfaces.
struct Backend {
    EGLDisplay egl = EGL_NO_DISPLAY;
    EGLConfig config = nullptr;
    EGLContext context = EGL_NO_CONTEXT;
    void initialize(EGLenum platform, void* native);
    void bind(EGLSurface window);
    void release(EGLSurface window);
    void swap(EGLSurface window);
    void terminate();
    virtual ~Backend() = default;
    virtual std::vector<Output> outputs() const = 0;
    virtual std::optional<std::array<float, 2>> cursor(const std::string&) const = 0;
    virtual void begin(const std::string&) = 0;
    virtual void present(const std::string&) = 0;
    virtual void dispatch(int fd, int ms) = 0;
};
std::unique_ptr<Backend> wayland();
std::unique_ptr<Backend> x11();
int waitFor(int nativeFd, int controlFd, int timeoutMs, bool writable = false);
} // namespace gf::native
