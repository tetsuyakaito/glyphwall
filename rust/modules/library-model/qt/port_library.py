#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Generate an adapted copy without editing the upstream Library/QML."""
from hashlib import sha256
from pathlib import Path
import sys
original, output = map(Path, sys.argv[1:])
assert original.resolve()!=output.resolve()
data=original.read_bytes()
assert sha256(data).hexdigest()=="abeb47612bbe7eac66186e1e4939fd4dd5cfcb247f1e90a5db134ee224d861cd"
s=data.decode().replace('#include "Library.hpp"','#include "Library.hpp"\n#include "LibraryRust.hpp"',1)
a=s.index("    Scan result;",s.index("Scan scanFolder"))
b=s.index("\n}\n\nQImage makeThumbnail",a)
s=s[:a]+"    return gf_library_rust::scan<Scan>(folder, cancel, browse);"+s[b:]
a=s.index("        const double w =",s.index("QImage makeThumbnail"))
b=s.index("        QPainter painter",a)
s=s[:a]+"        const auto crop = gf_library_rust::crop(frame->w, frame->h, frame->sar);\n"+s[b:]
s=s.replace("QRectF((frame->w - w) / 2, (frame->h - h) / 2, w, h)","crop",1)
a=s.index("    p->first = std::clamp",s.index("void Library::viewport"))
b=s.index("    nextThumbnail();",a)
s=s[:a]+"""    gf_library_viewport(&first, &last, rowCount());
    p->first = first;
    p->last = last;
"""+s[b:]
a=s.index("    if (p->decoding)",s.index("void Library::nextThumbnail"))
s=s[:a]+"""    const auto row = gf_library_rust::next(p->directories, p->first, p->last, rowCount(),
                                           p->decoding, [this](int i) {
        return p->cache->object(p->key(i)) != nullptr;
    });
    if (row < 0)
        return;
    p->decoding = true;
    p->imageRow = row;
    p->imageGeneration = p->generation;
    p->image.setFuture(QtConcurrent::run(makeThumbnail, p->files.at(row)));
}
"""
output.write_text(s)
