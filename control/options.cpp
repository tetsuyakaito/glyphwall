#include <glyphfall/app.hpp>
#include <charconv>
#include <cmath>
#include <algorithm>
#include <set>
#include <stdexcept>
namespace gf {
namespace {
double clampedNumber(const std::string& value, double lo, double hi) {
    double parsed{};
    auto [end, error] = std::from_chars(value.data(), value.data() + value.size(), parsed);
    if (error != std::errc{} || end != value.data() + value.size() || !std::isfinite(parsed))
        throw std::invalid_argument("Invalid number '" + value + "'");
    return std::clamp(parsed, lo, hi);
}
} // namespace
int integer(const std::string& s, int lo, int hi) {
    int v{};
    auto [p, e] = std::from_chars(s.data(), s.data() + s.size(), v);
    if (e != std::errc{} || p != s.data() + s.size() || v < lo || v > hi)
        throw std::invalid_argument("Expected integer in " + std::to_string(lo) + ".." +
                                    std::to_string(hi) + ", got '" + s + "'");
    return v;
}
double number(const std::string& s, double lo, double hi) {
    double v{};
    auto [p, e] = std::from_chars(s.data(), s.data() + s.size(), v);
    if (e != std::errc{} || p != s.data() + s.size() || !std::isfinite(v) || v < lo || v > hi)
        throw std::invalid_argument("Invalid time '" + s + "'");
    return v;
}
std::string Options::get(std::string k, std::string d) const {
    return values.value(k, d);
}
Options::Options(const Args& a) {
    if (a.empty())
        throw std::invalid_argument("Missing command");
    command = a[0];
    std::set<std::string> allowed,
        flags = {"mono", "color", "spaces", "no-spaces", "mouse-ripple", "no-mouse-ripple",
                 "replay", "json", "bench", "old-mono"};
#ifdef _WIN32
    if (command == "daemon")
        flags.insert("restore");
    if (command == "retry" && a.size() == 1)
        return;
#endif
    if (command == "capture" || command == "set" || command == "playlist" || command == "next" ||
        command == "prev" || command == "daemon" || command == "adjust")
        allowed = {"transition", "duration-ms", "start-cols", "cols",  "max-cols", "direction", "fps",
                   "seed",       "fit",         "mono",       "color", "spaces",   "no-spaces",
                   "mouse-ripple", "no-mouse-ripple", "ripple-radius", "ripple-strength"};
    if (command == "capture")
        allowed.insert({"from", "to", "dir", "size", "times", "seconds", "old-time", "old-cols",
                        "old-mono", "bench"});
    else if (command == "daemon") {
        allowed.insert("backend");
#ifdef _WIN32
        allowed.insert("restore");
#endif
    } else if (command == "adjust")
        allowed.insert("output");
    else if (command == "status")
        allowed.insert("json");
    else if (command == "set" || command == "playlist" || command == "next" || command == "prev")
        allowed.insert({"output", "replay"});
    else if (command == "rotation")
        allowed.insert("interval-minutes");
    else if (command != "pause" && command != "resume" && command != "stop" && command != "toggle")
        throw std::invalid_argument("Unknown command " + command);
    if (command == "set" || command == "playlist")
        allowed.insert("interval-minutes");
    bool positional = false;
    for (size_t i = 1; i < a.size(); ++i) {
        if (!positional && a[i] == "--") {
            positional = true;
            continue;
        }
        if (positional || !a[i].starts_with("--")) {
            paths.push_back(a[i]);
            continue;
        }
        auto opt = a[i].substr(2);
        if (!allowed.contains(opt) || has(opt))
            throw std::invalid_argument("Unknown or duplicate option --" + opt);
        if (flags.contains(opt))
            values[opt] = "true";
        else {
            if (++i == a.size() || a[i].empty() || a[i].starts_with("--"))
                throw std::invalid_argument("Missing value for --" + opt);
            values[opt] = a[i];
        }
    }
    if (command == "rotation" && !has("interval-minutes"))
        throw std::invalid_argument("Specify --interval-minutes N, or 0 to stop rotation");
    if (has("interval-minutes"))
        integer(get("interval-minutes"), 0, 525600);
    if (has("spaces") && has("no-spaces"))
        throw std::invalid_argument("Choose either --spaces or --no-spaces");
    if (has("mouse-ripple") && has("no-mouse-ripple"))
        throw std::invalid_argument("Choose either --mouse-ripple or --no-mouse-ripple");
    if (has("mono") && has("color"))
        throw std::invalid_argument("Choose either --mono or --color");
    if (paths.size() != size_t(command == "set" || command == "playlist"))
        throw std::invalid_argument("Unexpected number of paths for " + command);
    parseSettings(values);
}
Settings parseSettings(const Json& data, Settings s) {
    for (auto& [k, v] : data.items()) {
        std::string value = v.is_string() ? v.get<std::string>() : v.dump();
        auto flag = [&]() {
            if (value == "true")
                return true;
            if (value == "false")
                return false;
            throw std::invalid_argument("Expected boolean for " + k);
        };
        if (k == "transition") {
            if (value == "fall")
                s.effect = Effect::Fall;
            else if (value == "wipe")
                s.effect = Effect::Wipe;
            else if (value == "none")
                s.effect = Effect::None;
            else
                throw std::invalid_argument("Expected fall, wipe or none");
        } else if (k == "direction") {
            if (value != "left-to-right" && value != "right-to-left")
                throw std::invalid_argument("Expected left-to-right or right-to-left");
            s.rtl = value == "right-to-left";
        } else if (k == "fit") {
            if (value != "cover" && value != "contain")
                throw std::invalid_argument("Expected cover or contain");
            s.contain = value == "contain";
        } else if (k == "duration-ms")
            s.durationMs = integer(value, 0, 60000);
        else if (k == "start-cols")
            s.startCols = integer(value, 8, 1024);
        else if (k == "max-cols")
            s.maxCols = integer(value, 8, 1024);
        else if (k == "cols")
            s.cols = value == "auto" ? 0 : integer(value, 8, 1024);
        else if (k == "fps")
            s.fps = integer(value, 1, 240);
        else if (k == "seed")
            s.seed = integer(value, 0, 2147483647);
        else if (k == "mouse-ripple")
            s.mouseRipple = flag();
        else if (k == "no-mouse-ripple")
            s.mouseRipple = !flag();
        else if (k == "ripple-radius")
            s.rippleRadius = clampedNumber(value, 0.04, 0.45);
        else if (k == "ripple-strength")
            s.rippleStrength = clampedNumber(value, 0.005, 0.12);
        else if (k == "mono")
            s.mono = flag();
        else if (k == "color")
            s.mono = !flag();
        else if (k == "spaces")
            s.spaces = flag();
        else if (k == "no-spaces")
            s.spaces = !flag();
    }
    return s;
}
Settings parseConfig(const Json& config) {
    if (!config.is_object())
        throw std::invalid_argument("Expected a JSON object");
    static const std::set<std::string> keys = {"transition", "direction", "duration-ms", "start-cols",
                                               "cols",       "fps",       "seed",        "fit",
                                               "mono",       "spaces",    "max-cols", "mouse-ripple",
                                               "ripple-radius", "ripple-strength"};
    for (const auto& [k, v] : config.items()) {
        if (!keys.contains(k))
            throw std::invalid_argument("Unknown config key " + k);
        if (k == "cols" && v == "auto")
            throw std::invalid_argument("Remove cols for Auto");
    }
    return parseSettings(config);
}
Json serializeSettings(const Settings& s) {
    Json result = {{"transition", s.effect == Effect::Fall   ? "fall"
                                  : s.effect == Effect::Wipe ? "wipe"
                                                             : "none"},
                   {"direction", s.rtl ? "right-to-left" : "left-to-right"},
                   {"fit", s.contain ? "contain" : "cover"},
                   {"mono", s.mono},
                   {"spaces", s.spaces},
                   {"duration-ms", s.durationMs},
                   {"start-cols", s.startCols},
                   {"max-cols", s.maxCols},
                   {"fps", s.fps},
                   {"seed", s.seed},
                   {"mouse-ripple", s.mouseRipple},
                   {"ripple-radius", s.rippleRadius},
                   {"ripple-strength", s.rippleStrength}};
    if (s.cols)
        result["cols"] = s.cols;
    return result;
}
} // namespace gf
