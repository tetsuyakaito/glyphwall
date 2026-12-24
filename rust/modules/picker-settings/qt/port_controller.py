#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Generate an adapted copy of pinned Controller.cpp; never edit upstream/QML."""
import hashlib
import pathlib
import sys

original, output = map(pathlib.Path, sys.argv[1:])
if original.resolve() == output.resolve():
    sys.exit("Write to a separate destination.")
data = original.read_bytes()
if hashlib.sha256(data).hexdigest() != "5aadc4c5b8b5594099937351c49abfab7d58dd3359db1e116d23efa155e128d0":
    sys.exit("Controller.cpp differs from the pinned source.")
src = data.decode()
src = src.replace('#include "Controller.hpp"', '#include "Controller.hpp"\n#include "PickerSettingsRust.hpp"', 1)
begin = src.index("    auto json = serializeSettings(settings);", src.index("QVariantMap fields"))
end = src.index("    return QJsonDocument", begin)
src = src[:begin] + '    const auto json = gf_picker_rust::fields(serializeSettings(settings));\n' + src[end:]
begin = src.index("        auto map = serializeSettings(settings);", src.index("static Args withSettings"))
end = src.index("\n    }\n};", begin)
src = src[:begin] + '''        return gf_picker_rust::argsWithSettings(std::move(a), target, serializeSettings(settings),
                                                supportsMax, only);''' + src[end:]
begin = src.index("        auto json = gf::serializeSettings(d->options);", src.index("void Controller::edit"))
end = src.index("        d->queueEdit(k);", begin)
src = src[:begin] + '''        const auto k = key.toStdString();
        const auto result = gf_picker_rust::edit(gf::serializeSettings(d->options), key, v);
        if (!result.at("changed").get<bool>())
            return;
        // Convert Rust's validated settings back into the current native Settings representation.
        d->options = gf::parseConfig(result.at("config"));
''' + src[end:]
output.write_text(src)
