#include <glyphfall/ripple.hpp>
#include <cassert>
#include <cmath>

int main() {
    auto normalized = gf::normalizeCursor(-1440, 740, -1920, 200, {1920, 1080});
    assert(std::abs(normalized[0] - 0.25f) < 0.0001f);
    assert(std::abs(normalized[1] - 0.5f) < 0.0001f);
    auto clamped = gf::normalizeCursor(-3000, 5000, -1920, 200, {1920, 1080});
    assert(clamped[0] == 0.f && clamped[1] == 1.f);

    gf::RippleTracker tracker;
    auto first = tracker.update(std::array<float, 2>{0.2f, 0.3f}, 0, 16. / 9.);
    assert(first.energy == 0);
    auto moved = tracker.update(std::array<float, 2>{0.4f, 0.3f}, 0.02, 16. / 9.);
    assert(moved.energy > 0.5f);
    auto decaying = tracker.update(std::array<float, 2>{0.4f, 0.3f}, 0.4, 16. / 9.);
    assert(decaying.energy > 0 && decaying.energy < moved.energy);
    auto settled = tracker.update(std::nullopt, 1.6, 16. / 9.);
    assert(settled.energy == 0);
}
