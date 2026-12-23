// SPDX-License-Identifier: GPL-3.0-or-later
#include <glyphfall/policy.hpp>
#include <iostream>
int main() {
    using gf::Json;
    std::string line;
    while (std::getline(std::cin, line)) {
        const auto q = Json::parse(line);
        try {
            if (q.contains("defaults")) {
                std::cout << gf::policyDefaults().dump() << '\n';
                continue;
            }
            auto p = gf::parsePolicy(q.at("policy"));
            const auto s = q.at("state");
            gf::Conditions c;
            c.locked = s.value("locked", false);
            c.displayOff = s.value("displayOff", false);
            c.suspended = s.value("suspended", false);
            c.battery = s.value("battery", false);
            c.saver = s.value("saver", false);
            c.covered = s.value("covered", false);
            for (const auto& a : s.value("apps", Json::array()))
                c.apps.push_back({a.value("path", ""), a.value("filename", ""),
                    a.value("focused", false), a.value("maximized", false),
                    a.value("fullscreen", false)});
            auto d = gf::decide(p, c, q.at("manual").get<bool>());
            std::cout << Json({{"paused", d.paused}, {"unload", d.unload},
                {"fpsCap", d.fpsCap}, {"reason", d.reason}}).dump() << '\n';
        } catch (const std::exception& e) {
            std::cout << Json({{"error", e.what()}}).dump() << '\n';
        }
    }
}
