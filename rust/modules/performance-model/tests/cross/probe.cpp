// SPDX-License-Identifier: GPL-3.0-or-later
// Link fixture only, never executed. Does not open an external endpoint.
#include "PerformanceModel.hpp"
#include <glyphfall/control.hpp>
namespace gf {
Path xdgPath(bool) {
    return Path("unused-fixture") / "config.json";
}
} // namespace gf
int main() {
    PerformanceModel model;
    return model.values().isEmpty() ? 1 : 0;
}
