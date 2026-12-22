#include <glyphfall/control.hpp>
#include <cassert>
#include <stdexcept>
int main() {
    assert(gf::Options({"rotation", "--interval-minutes", "0"}).get("interval-minutes") == "0");
    assert(gf::Options({"set", "p", "--interval-minutes", "7"}).get("interval-minutes") == "7");
    gf::Settings base;
    base.spaces = true;
    base.cols = 123;
    auto parse = [&](gf::Args args) { return gf::parseSettings(gf::Options(args).values, base); };
    assert(parse({"set", "path"}) == base);
    auto s = parse({"set", "path", "--cols", "auto", "--no-spaces"});
    assert(!s.spaces && s.cols == 0);
    assert(gf::stage(5, s, {1920, 1080}).a == 200);
    assert(gf::stage(5, s, {960, 600}).a == 160);
    auto small = parse({"adjust", "--cols", "auto", "--max-cols", "50"});
    assert(gf::stage(5, small, {1920, 1080}).a == 50);
    assert(gf::parseConfig(gf::serializeSettings(small)) == small);
    s.maxCols = 640;
    assert(gf::stage(5, s, {1920, 1080}).a == 320);
    assert(gf::stage(5, s, {2560, 1600}).a == 427);
    assert(gf::parseConfig(gf::serializeSettings(base)) == base);
    assert(!gf::serializeSettings(s).contains("cols"));
    assert(!base.mouseRipple && base.rippleRadius == 0.14 && base.rippleStrength == 0.035);
    auto ripple = gf::Options({"adjust", "--mouse-ripple", "--ripple-radius", "0.01",
                               "--ripple-strength", "0.5"});
    auto rippleSettings = gf::parseSettings(ripple.values);
    assert(rippleSettings.mouseRipple && rippleSettings.rippleRadius == 0.04 &&
           rippleSettings.rippleStrength == 0.12);
    assert(gf::parseSettings(gf::Options({"adjust", "--no-mouse-ripple", "--ripple-radius", "-1"})
                                 .values)
               .rippleRadius == 0.04);
    auto roundTrip =
        gf::controlOptions(gf::Json{{"version", 1}, {"args", gf::controlArguments(ripple)}});
    assert(gf::parseSettings(roundTrip.values) == rippleSettings);
    auto off = gf::Options({"adjust", "--no-mouse-ripple"});
    auto offRoundTrip =
        gf::controlOptions(gf::Json{{"version", 1}, {"args", gf::controlArguments(off)}});
    assert(!gf::parseSettings(offRoundTrip.values).mouseRipple);
    assert(gf::parseConfig(gf::serializeSettings(rippleSettings)) == rippleSettings);
    for (gf::Args invalid : std::vector<gf::Args>{{"set", "p", "--cols", "0"},
                                                  {"adjust", "--max-cols", "7"},
                                                  {"adjust", "--max-cols", "1025"},
                                                  {"adjust", "path"},
                                                  {"adjust", "--mouse-ripple", "--no-mouse-ripple"},
                                                  {"rotation"},
                                                  {"rotation", "--interval-minutes", "-1"},
                                                  {"playlist", "p", "--interval-minutes", "1.5"},
                                                  {"set", "p", "--no-spaces", "--spaces"}}) {
        try {
            parse(invalid);
            assert(false);
        } catch (const std::invalid_argument&) {
        }
    }
}
