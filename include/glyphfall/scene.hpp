#pragma once
#include <glyphfall/core.hpp>
#include <epoxy/gl.h>
namespace gf {
// Last complete frame stays on the GPU. If interrupted it can become the
// frozen outgoing layer without taking a trip through system memory.
struct Target {
    Size size;
    GLuint fbo = 0, tex = 0;
    explicit Target(Size);
    ~Target();
    Target(const Target&) = delete;
    void bind() const;
    void present() const;
    void save(const Path&) const;
};
struct Scene {
    Path root;
    Motion& motion;
    Size size;
    Settings settings{};
    std::unique_ptr<Renderer> active, retiring;
    std::unique_ptr<Target> front, frozen;
    Grid last{}, old{}, first{};
    Stage state{};
    Scene(Path root, Motion& motion, Size size);
    std::unique_ptr<Renderer> prepare(Picture, Settings);
    void handoff(std::unique_ptr<Renderer>, Settings);
    void draw(Picture, double, RippleFrame = {});
};
void checkGL(const char*);
} // namespace gf
