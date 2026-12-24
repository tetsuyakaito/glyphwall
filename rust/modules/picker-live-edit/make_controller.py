#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Transform only exact original or B47 full session Controller, never in-place."""
import hashlib,sys
from pathlib import Path
ALLOWED={'5aadc4c5b8b5594099937351c49abfab7d58dd3359db1e116d23efa155e128d0','2280e865cf4a402e938e76d18776483b92bc0b9dd3b914073eb6b3b4f2746bf8'}
def adapt(raw):
 if hashlib.sha256(raw).hexdigest() not in ALLOWED:raise ValueError("unrecognized pinned picker Controller")
 s=raw.decode()
 def sub(a,b):
  nonlocal s
  if s.count(a)!=1:raise ValueError("non-unique Controller boundary: "+a)
  s=s.replace(a,b)
 sub('#include "Controller.hpp"','#include "Controller.hpp"\n#include "LiveEdit.hpp"')
 sub('bool liveSupported = false, updating = false;\n    quint64 editId = 0;','bool liveSupported = false;\n    gf_live_edit::State editState;')
 sub('++editId;\n        editTimer.stop();','editState.cancel();\n        editTimer.stop();')
 sub('if (!hasWallpaper() || !liveSupported)\n            return;\n        ++editId;','if (!editState.queue(hasWallpaper(),liveSupported))\n            return;')
 sub('if (pendingEdits.empty() || !hasWallpaper() || !liveSupported)\n            return;\n        if (updating || busy) {','const bool keys = !pendingEdits.empty();\n        const auto action = editState.expiry(keys, keys && hasWallpaper(), liveSupported, busy);\n        if (action == gf_live_edit::State::None)\n            return;\n        if (action == gf_live_edit::State::Retry) {')
 sub('updating = true;','editState.dispatched();')
 sub('id = editId](Reply reply) {\n            updating = false;\n            if (id == editId)', 'id = editState.generation()](Reply reply) {\n            if (editState.acknowledge(id))')
 sub('d->busy || d->poll || d->updating','d->busy || d->poll || d->editState.inFlight()')
 return s.encode()
if __name__=='__main__':
 src,out=map(Path,sys.argv[1:])
 if src.resolve()==out.resolve():raise ValueError("refusing in-place edit")
 result=adapt(src.read_bytes())
 if not out.is_file() or out.read_bytes()!=result:out.write_bytes(result)
