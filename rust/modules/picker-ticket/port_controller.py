#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Hash-guarded, build-directory-only extraction. Original source or exact prior settings copy."""
import hashlib,sys
from pathlib import Path
ALLOWED={'5aadc4c5b8b5594099937351c49abfab7d58dd3359db1e116d23efa155e128d0','af29dd169fa98338a835d3364983feafc747536ec6a913e08773235a41dfb666'}
def render(raw):
    if hashlib.sha256(raw).hexdigest() not in ALLOWED:raise ValueError('unexpected Controller.cpp baseline')
    s=raw.decode()
    def replace(what,new,count=1):
        nonlocal s
        if s.count(what)!=count:raise ValueError('expected unique pinned Controller boundary: '+what)
        s=s.replace(what,new)
    replace('struct Controller::Impl {','#include "TicketState.hpp"\n\nstruct Controller::Impl {\n    gf_ticket::State previewState;')
    replace('false, rendering = false, ready = false,','false,')
    replace('quint64 serial = 0, frameNumber = 0;','quint64 frameNumber = 0;')
    replace('if (id != serial || !rendering)\n                                 return;','if (!previewState.acceptsFrame(id))\n                                 return;')
    replace('if (id != serial || !rendering)\n                return;\n            rendering = false;','if (!previewState.finish(id))\n                return;')
    replace('            ready = true;','            previewState.markReady();')
    replace('        ++serial;\n        if (rendering)','        previewState.advance();\n        if (previewState.rendering())')
    replace('        rendering = ready = false;','        previewState.clear();')
    replace('if (!rendering && (followNext','if (!previewState.rendering() && (followNext')
    replace('return d->rendering;','return d->previewState.rendering();')
    replace('!d->busy && !d->rendering &&','!d->busy && !d->previewState.rendering() &&')
    replace('return d->ready && canApply();','return d->previewState.ready() && canApply();')
    replace('    d->ready = false;\n    d->rendering = true;','    d->previewState.begin();')
    replace('    r.id = ++d->serial;','    r.id = d->previewState.advance();')
    return s.encode()
if __name__=='__main__':
    src,dst=map(Path,sys.argv[1:])
    if src.resolve()==dst.resolve():raise ValueError('refusing in-place Controller edit')
    proposed=render(src.read_bytes())
    if not dst.is_file() or dst.read_bytes()!=proposed:dst.write_bytes(proposed)
