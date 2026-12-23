// SPDX-License-Identifier: GPL-3.0-or-later
// Only for this no-daemon test/demo build: never opens a socket or starts a process.
#include "Bridge.hpp"
#include <QTimer>
#include <cstdlib>
void Bridge::send(gf::Args, std::function<void(Reply)> then) {
    QTimer::singleShot(0, this, [this, then = std::move(then)] () mutable {
        // Do not mark this as 'absent'; Controller would then try auto-start.
        then(Reply{{}, "Offline preview build: daemon commands are disabled.", false, false});
        deleteLater();
    });
}
gf::Path gf::xdgPath(bool state) {
    auto env = [](const char* name) { const char* v = std::getenv(name); return gf::Path(v ? v : ""); };
    auto base = env(state ? "XDG_STATE_HOME" : "XDG_CONFIG_HOME");
    if (!base.is_absolute()) {
        base = env("HOME");
        if (!base.is_absolute())
            throw std::runtime_error("Set HOME or XDG config and state directories");
        base /= state ? ".local/state" : ".config";
    }
    return base / "glyphfall" / (state ? "playlist.json" : "config.json");
}
