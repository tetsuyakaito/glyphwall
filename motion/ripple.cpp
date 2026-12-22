#include <glyphfall/ripple.hpp>
#include <algorithm>
#include <cmath>
#include <stdexcept>

namespace gf {
std::array<float, 2> normalizeCursor(double x, double y, int left, int top, Size size) {
    if (size.w <= 0 || size.h <= 0)
        throw std::invalid_argument("Cursor output size must be positive");
    return {float(std::clamp((x - left) / size.w, 0.0, 1.0)),
            float(std::clamp((y - top) / size.h, 0.0, 1.0))};
}

RippleFrame RippleTracker::update(std::optional<std::array<float, 2>> position, double time,
                                  double aspectRatio) {
    if (!std::isfinite(time) || !std::isfinite(aspectRatio) || aspectRatio <= 0)
        throw std::invalid_argument("Invalid cursor sample time or aspect ratio");
    if (hasTime && time < previousTime)
        time = previousTime;
    double dt = hasTime ? time - previousTime : 0;
    previousTime = time;
    hasTime = true;

    energy *= std::exp(-dt / 0.22);
    double velocityDecay = std::exp(-dt / 0.045);
    velocity[0] *= velocityDecay;
    velocity[1] *= velocityDecay;

    if (position) {
        const auto next = *position;
        if (hasCursor && dt > 0) {
            double dx = (double(next[0]) - cursor[0]) * aspectRatio / dt;
            double dy = (double(next[1]) - cursor[1]) / dt;
            double smoothing = 1 - std::exp(-dt / 0.045);
            velocity[0] += (dx - velocity[0]) * smoothing;
            velocity[1] += (dy - velocity[1]) * smoothing;
            energy = std::max(energy, std::clamp(std::hypot(velocity[0], velocity[1]) * 0.16,
                                                  0.0, 1.0));
        }
        cursor = next;
        hasCursor = true;
    } else {
        hasCursor = false;
    }

    return {cursor, energy > 0.001 ? float(energy) : 0.f};
}

void RippleTracker::reset() {
    cursor = {0.5f, 0.5f};
    velocity = {};
    energy = 0;
    previousTime = 0;
    hasTime = false;
    hasCursor = false;
}
} // namespace gf
