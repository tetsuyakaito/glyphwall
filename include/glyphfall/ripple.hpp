#pragma once
#include <glyphfall/core.hpp>
#include <array>
#include <optional>

namespace gf {
std::array<float, 2> normalizeCursor(double x, double y, int left, int top, Size size);

class RippleTracker {
    std::array<float, 2> cursor{0.5f, 0.5f};
    std::array<double, 2> velocity{};
    double energy = 0;
    double previousTime = 0;
    bool hasTime = false;
    bool hasCursor = false;

  public:
    RippleFrame update(std::optional<std::array<float, 2>> position, double time,
                       double aspectRatio);
    void reset();
};
} // namespace gf
