#pragma once
#include <array>
#include <cstdint>
#include <filesystem>
#include <memory>
#include <string>
#include <string_view>
#include <vector>
namespace gf {
using Path = std::filesystem::path;
inline Path pathFromUtf8(std::string_view text) {
    return Path(std::u8string(text.begin(), text.end()));
}
inline std::string utf8(const Path& path) {
    auto value = path.generic_u8string();
    return {reinterpret_cast<const char*>(value.data()), value.size()};
}
Path resourceRoot();
struct Frame {
    int w = 0, h = 0;
    double pts = 0, duration = 0, sar = 1; // seconds, oriented image, display aspect w*sar/h
    std::vector<uint8_t> rgba;             // top row first, straight RGBA8
};
using Picture = std::shared_ptr<const Frame>;
struct Size {
    int w = 1920, h = 1080;
    bool operator==(const Size&) const = default;
};
enum class Effect { Fall, Wipe, None };
struct Settings {
    Effect effect = Effect::Fall;
    int durationMs = 5000, startCols = 80, cols = 0, fps = 60;
    bool rtl = false, mono = false, contain = false, spaces = false;
    uint32_t seed = 42;
    int maxCols = 200; // ceiling for automatic detail only
    bool mouseRipple = false;
    double rippleRadius = 0.14, rippleStrength = 0.035;
    bool operator==(const Settings&) const = default;
};
struct RippleFrame {
    std::array<float, 2> cursor{0.5f, 0.5f};
    float energy = 0;
};
struct Glyph {
    float ink = 0, cx = 0, cy = 0;
    std::array<float, 16> mask{}; // 4x4 row major, normalized cell-region mean coverage
};
struct Atlas {
    int cw = 0, ch = 0, pad = 0;
    std::vector<uint8_t> pixels;    // R8 top-down, 16x6 slots of (cw+2pad)x(ch+2pad)
    std::array<Glyph, 95> glyphs{}; // index 0 = space
};
Atlas makeAtlas(const Path& font, int cellWidth); // ch=2*cw
struct Grid {
    unsigned cells = 0, atlas = 0; // GL_TEXTURE_2D RGBA32F (ink RGB, ASCII code float), R8
    int cols = 0, rows = 0, cw = 0, ch = 0, pad = 0;
    Size size{};
    unsigned snapshot = 0; // optional full-screen GL texture (bottom-up) instead of cells
};
class Renderer {
    struct Impl;
    std::unique_ptr<Impl> p;

  public:
    Renderer(const Path& root);
    ~Renderer();
    void upload(Picture frame);
    Grid analyze(Size, int cols, const Settings&); // cached for same upload/settings
    void reset();                                  // release grids and history, retain atlas
    void retain(int a, int b);                     // release other grids
};
struct Stage {
    int a = 0, b = 0;
    float mix = 0; // adjacent levels
    double t = 0;  // normalized storyboard seconds 0..2.8
    std::string phase;
};
int automaticColumns(Size, const Settings&);
Stage stage(double elapsed, const Settings&, Size);
class Motion {
    struct Impl;
    std::unique_ptr<Impl> p;

  public:
    Motion(const Path& root);
    ~Motion();
    void draw(Grid old, Grid a, Grid b, Stage,
              const Settings&, RippleFrame = {}); // bound framebuffer, viewport from a.size
};
} // namespace gf
