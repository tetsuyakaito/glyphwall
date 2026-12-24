#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Only accept exact original, settings, tickets, or combined B45 generated Controller."""
import hashlib,sys
from pathlib import Path
ALLOW=set("""5aadc4c5b8b5594099937351c49abfab7d58dd3359db1e116d23efa155e128d0 af29dd169fa98338a835d3364983feafc747536ec6a913e08773235a41dfb666 85c9e547dea9be8516373e1107ba4b7f1ca0f6171dcfb111eaf217b861a2c579 950812d16bf4384918fa1754356cc96817f79fd47972b5ae29d7530d3e59f036""".split())
def render(raw):
    if hashlib.sha256(raw).hexdigest() not in ALLOW:raise ValueError("unrecognized pinned Controller input")
    s=raw.decode()
    def sub(old,new,n=1):
        nonlocal s
        if s.count(old)!=n:raise ValueError(f"unexpected pinned boundary {old}")
        s=s.replace(old,new)
    sub('#include "Controller.hpp"','#include "Controller.hpp"\n#include "SessionState.hpp"')
    sub('    int minutes = 2, applyMinutes = 2, count = 0;\n    bool rotationSupported = false, followNext = false;','    gf_session::State session;')
    sub('rotationSupported = r.data.contains("interval_minutes");','session.capability(r.data.contains("interval_minutes"));')
    sub('count = connected ? nextCount : 0;\n        if (count > 1 && !busy)\n            minutes = interval;','session.status(connected, busy, nextCount, interval);')
    rendering='previewState.rendering()' if 'gf_ticket::State previewState;' in s else 'rendering'
    sub('if (connected && !busy && !current.isEmpty()) {\n            if (!'+rendering+' && (followNext || (current != before && path == before && !before.isEmpty())))\n                emit q->followPlayback(current);\n            followNext = false;\n        }',
        'const auto follow = session.plan(connected, busy, !current.isEmpty(), '+rendering+',\n                                         current != before, path == before, !before.isEmpty());\n        if (follow == 2)\n            emit q->followPlayback(current);\n        if (follow != 0)\n            session.clearFollow();')
    sub('followNext = navigate && path == selected;','session.acknowledged(navigate, path == selected);')
    sub('if (rotationSupported)','if (session.rotates())')
    sub('std::to_string(applyMinutes)','std::to_string(session.applyMinutes())')
    sub('return d->minutes;','return d->session.minutes();')
    sub('return d->count;','return d->session.count();')
    sub('if (d->count > 0 &&','if (d->session.count() > 0 &&')
    sub('d->applyMinutes = fromFolder ? d->minutes : 0;','d->session.snapshot(fromFolder);')
    mark=s.index('    if (busy() || minutes < 0',s.index('void Controller::setIntervalMinutes'))
    end=s.index('\n}\nvoid Controller::playback',mark)
    s=s[:mark]+'''    const auto action = d->session.choose(minutes, online(), busy());
    if (action == gf_session::State::Ignore)
        return;
    if (action == gf_session::State::Send) {
        d->sendCommand({"rotation", "--interval-minutes", std::to_string(minutes)});
    } else {
        d->message(action == gf_session::State::Restart ? "Restart the daemon for folder rotation."
                   : action == gf_session::State::Start ? "Apply a file from a folder to start shuffling."
                                                        : "Automatic changes off.");
    }'''+s[end:]
    sub('if (d->rotationSupported)','if (d->session.rotates())')
    sub('std::to_string(d->minutes)','std::to_string(d->session.minutes())')
    return s.encode()
if __name__=='__main__':
    src,out=map(Path,sys.argv[1:])
    if src.resolve()==out.resolve():raise ValueError("refusing in-place edit")
    v=render(src.read_bytes())
    if not out.exists() or out.read_bytes()!=v:out.write_bytes(v)
