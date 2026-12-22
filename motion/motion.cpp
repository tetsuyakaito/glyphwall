#include <glyphfall/core.hpp>
#include "columns.hpp"
#include <epoxy/gl.h>
#include <cstdlib>
#include <fstream>
#include <numeric>
#include <stdexcept>
#include <string_view>

namespace gf {
namespace {
std::string read(const Path& path) {
    std::ifstream f(path);
    if (!f)
        throw std::runtime_error("Cannot read motion shader " + utf8(path));
    return {std::istreambuf_iterator<char>(f), {}};
}
GLuint compile(GLenum type, const std::string& text, const Path& path) {
    GLuint shader = glCreateShader(type);
    const char* source = text.c_str();
    glShaderSource(shader, 1, &source, nullptr);
    glCompileShader(shader);
    GLint ok = 0;
    glGetShaderiv(shader, GL_COMPILE_STATUS, &ok);
    if (!ok) {
        char log[4096]{};
        glGetShaderInfoLog(shader, sizeof(log), nullptr, log);
        glDeleteShader(shader);
        throw std::runtime_error(utf8(path) + ": " + log);
    }
    return shader;
}
struct Program {
    GLuint id{};
    Program(const Path& folder, const char* name) {
        auto vertex = read(folder / "screen.vert");
        auto fragment = read(folder / "raster.glsl") + "\n" + read(folder / name);
        auto fs = compile(GL_FRAGMENT_SHADER, fragment, folder / name);
        GLuint vs;
        try {
            vs = compile(GL_VERTEX_SHADER, vertex, folder / "screen.vert");
        } catch (...) {
            glDeleteShader(fs);
            throw;
        }
        id = glCreateProgram();
        glAttachShader(id, vs);
        glAttachShader(id, fs);
        glLinkProgram(id);
        glDeleteShader(vs);
        glDeleteShader(fs);
        GLint ok = 0;
        glGetProgramiv(id, GL_LINK_STATUS, &ok);
        if (!ok) {
            char log[4096]{};
            glGetProgramInfoLog(id, sizeof(log), nullptr, log);
            glDeleteProgram(id);
            throw std::runtime_error(std::string(name) + ": " + log);
        }
    }
    ~Program() { glDeleteProgram(id); }
};

void bindGrid(int index, Grid g) {
    if (!g.cells)
        g.cols = 0;
    glActiveTexture(GL_TEXTURE0 + 2 * index);
    glBindTexture(GL_TEXTURE_2D, g.snapshot ? g.snapshot : g.cells);
    glActiveTexture(GL_TEXTURE1 + 2 * index);
    glBindTexture(GL_TEXTURE_2D, g.snapshot ? 0 : g.atlas);
    glUniform4f(1 + index, g.cols, g.cw, g.pad, g.snapshot != 0);
}
} // namespace

struct Motion::Impl {
    Program still, fall, wipe, refine;
    GLuint vao{}, field{};
    std::vector<motion::Column> strands;
    int allocated = 0;
    bool compare = false;
    explicit Impl(const Path& dir)
        : still(dir, "still.frag"), fall(dir, "fall.frag"), wipe(dir, "wipe.frag"),
          refine(dir, "refine.frag") {
        if (auto v = std::getenv("GLYPHFALL_REFINE_BLEND"))
            compare = std::string_view(v) == "1";
        glGenVertexArrays(1, &vao);
        glGenTextures(1, &field);
    }
    ~Impl() {
        glDeleteVertexArrays(1, &vao);
        glDeleteTextures(1, &field);
    }
    void partition(int count, uint32_t seed, double t) {
        motion::columns(strands, count, seed, t);
        glActiveTexture(GL_TEXTURE4);
        glBindTexture(GL_TEXTURE_1D, field);
        if (allocated != count) {
            glTexParameteri(GL_TEXTURE_1D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
            glTexParameteri(GL_TEXTURE_1D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
            glTexImage1D(GL_TEXTURE_1D, 0, GL_RGBA32F, count, 0, GL_RGBA, GL_FLOAT, nullptr);
            allocated = count;
        }
        glTexSubImage1D(GL_TEXTURE_1D, 0, 0, count, GL_RGBA, GL_FLOAT, strands.data());
    }

    void draw(Grid old, Grid a, Grid b, const Stage& st, const Settings& s, RippleFrame ripple) {
        const Size size = a.size;
        const bool changing = s.durationMs > 0 && s.effect != Effect::None;
        const bool reveal = changing && st.t > 0 && st.t < 1.25;
        const bool detail =
            changing && st.t > 1.55 && st.t < 2.70 && a.cols != b.cols && b.cells && st.mix > 0;
        glViewport(0, 0, size.w, size.h);
        glDisable(GL_BLEND);
        glDisable(GL_DEPTH_TEST);
        glDisable(GL_SCISSOR_TEST);
        glDisable(GL_DITHER);
        glDisable(GL_FRAMEBUFFER_SRGB);
        glBindVertexArray(vao);
        if (reveal) {
            const bool lateral = s.effect == Effect::Wipe;
            glUseProgram(lateral ? wipe.id : fall.id);
            bindGrid(0, old);
            bindGrid(1, a);
            glUniform1ui(3, s.seed);
            glUniform1f(4, float(st.t));
            if (lateral)
                glUniform1i(5, s.rtl);
            else
                partition(old.cols > 0 ? old.cols : automaticColumns(size, s), s.seed, st.t);
        } else if (detail) {
            glUseProgram(refine.id);
            bindGrid(0, a);
            bindGrid(1, b);
            glUniform1ui(3, s.seed);
            glUniform1i(5, s.rtl);
            glUniform1f(6, st.mix);
            int common = std::gcd(a.cols, b.cols);
            float tiles = common * 4 >= a.cols ? float(common) : b.cols / 4.f;
            glUniform1f(7, compare ? 0.f : tiles);
            glUniform1i(8, s.effect == Effect::Wipe);
        } else {
            glUseProgram(still.id);
            bindGrid(0, changing && st.t <= 0 ? old : a);
        }
        glUniform2f(0, size.w, size.h);
        glUniform1i(9, s.mouseRipple);
        glUniform2f(10, ripple.cursor[0], ripple.cursor[1]);
        glUniform1f(11, ripple.energy);
        glUniform1f(12, float(s.rippleRadius));
        glUniform1f(13, float(s.rippleStrength));
        glUniform1f(14, float(size.w) / size.h);
        glDrawArrays(GL_TRIANGLES, 0, 3);
        glBindVertexArray(0);
        glUseProgram(0);
        glActiveTexture(GL_TEXTURE0);
    }
};

Motion::Motion(const Path& root) : p(std::make_unique<Impl>(root / "shaders" / "motion")) {
}
Motion::~Motion() = default;
void Motion::draw(Grid old, Grid a, Grid b, Stage st, const Settings& s, RippleFrame ripple) {
    p->draw(old, a, b, st, s, ripple);
}
} // namespace gf
