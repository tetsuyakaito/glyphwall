#include <glyphfall/scene.hpp>
#include <png.h>
#include <fstream>
#include <stdexcept>
namespace gf {
void checkGL(const char* op) {
    auto e = glGetError();
    if (e != GL_NO_ERROR)
        throw std::runtime_error(std::string(op) + " GL error " + std::to_string(e));
}
Target::Target(Size s) : size(s) {
    glGenTextures(1, &tex);
    glBindTexture(GL_TEXTURE_2D, tex);
    glTexStorage2D(GL_TEXTURE_2D, 1, GL_RGBA8, s.w, s.h);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glGenFramebuffers(1, &fbo);
    bind();
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex, 0);
    if (glCheckFramebufferStatus(GL_FRAMEBUFFER) != GL_FRAMEBUFFER_COMPLETE)
        throw std::runtime_error("Cannot allocate presentation framebuffer");
}
Target::~Target() {
    glDeleteFramebuffers(1, &fbo);
    glDeleteTextures(1, &tex);
}
void Target::bind() const {
    glBindFramebuffer(GL_FRAMEBUFFER, fbo);
    glViewport(0, 0, size.w, size.h);
}
void Target::present() const {
    glBindFramebuffer(GL_READ_FRAMEBUFFER, fbo);
    glBindFramebuffer(GL_DRAW_FRAMEBUFFER, 0);
    glDrawBuffer(GL_BACK);
    glReadBuffer(GL_COLOR_ATTACHMENT0);
    glBlitFramebuffer(0, 0, size.w, size.h, 0, 0, size.w, size.h, GL_COLOR_BUFFER_BIT, GL_NEAREST);
    checkGL("present");
    glBindFramebuffer(GL_FRAMEBUFFER, 0);
}
void Target::save(const Path& file) const {
    bind();
    std::vector<unsigned char> data(size.w * size.h * 4);
    glPixelStorei(GL_PACK_ALIGNMENT, 1);
    glReadPixels(0, 0, size.w, size.h, GL_RGBA, GL_UNSIGNED_BYTE, data.data());
    checkGL("read pixels");
    png_image im{};
    im.version = PNG_IMAGE_VERSION;
    im.width = size.w;
    im.height = size.h;
    im.format = PNG_FORMAT_RGBA;
    im.flags = PNG_IMAGE_FLAG_FAST;
    png_alloc_size_t length = PNG_IMAGE_PNG_SIZE_MAX(im);
    std::vector<unsigned char> encoded(length);
    if (!png_image_write_to_memory(&im, encoded.data(), &length, 0, data.data(), -size.w * 4, nullptr))
        throw std::runtime_error(utf8(file) + ": " + im.message);
    std::ofstream out(file, std::ios::binary);
    out.exceptions(std::ios::badbit | std::ios::failbit);
    out.write(reinterpret_cast<const char*>(encoded.data()), length);
    out.close();
}
Scene::Scene(Path r, Motion& m, Size s)
    : root(std::move(r)), motion(m), size(s), front(std::make_unique<Target>(s)) {
}
std::unique_ptr<Renderer> Scene::prepare(Picture pic, Settings s) {
    auto next = std::make_unique<Renderer>(root);
    next->upload(pic);
    next->analyze(size, stage(0, s, size).a, s);
    checkGL("prepare");
    return next;
}
void Scene::handoff(std::unique_ptr<Renderer> next, Settings s) {
    // Several selections can finish between compositor callbacks. Only
    // replace the frozen layer if this output actually drew the last one.
    if (active && last.cells) {
        retiring.reset();
        frozen.reset();
        old = {};
        if (state.t >= 2.7) {
            old = last;
            retiring = std::move(active);
        } else {
            frozen = std::move(front);
            old.snapshot = frozen->tex;
            old.size = size;
            front = std::make_unique<Target>(size);
        }
    }
    settings = s;
    active = std::move(next);
    last = {};
}
void Scene::draw(Picture pic, double time, RippleFrame ripple) {
    state = stage(time, settings, size);
    if (state.t >= 1.25) {
        old = {};
        retiring.reset();
        frozen.reset();
    }
    active->upload(pic);
    active->retain(state.a, state.b);
    auto a = active->analyze(size, state.a, settings);
    auto b = state.b == state.a ? a : active->analyze(size, state.b, settings);
    front->bind();
    motion.draw(old, a, b, state, settings, ripple);
    first = a;
    last = b;
    checkGL("draw");
}
} // namespace gf
