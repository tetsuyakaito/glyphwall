#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import itertools, json, random, subprocess, sys

rng = random.Random(20261223)
req = [{"defaults": True}]
keys = ("locked", "displayOff", "suspended", "battery", "saver", "covered", "manual")
def case(policy, state=None, manual=False):
    req.append(dict(policy=policy, state=state or {}, manual=manual))

for bits in itertools.product((False, True), repeat=len(keys)):
    state = dict(zip(keys[:-1], bits[:-1]))
    for actions in ({}, {"saver": 0, "battery": 2, "batteryFps": 240}, {"covered": 2, "batteryFps": 1}):
        case(actions, state, bits[-1])

paths = ["CRUNCH.EXE", "C:/games/CRUNCH.EXE", "D:\\一\\EDITOR.EXE", "C:/x/"]
def rule(path):
    return dict(path=path, filenameOnly=bool(rng.randrange(2)), enabled=bool(rng.randrange(2)),
                when=rng.randrange(4), action=rng.randrange(3))

for _ in range(3200):
    state = {k: bool(rng.randrange(2)) for k in keys[:-1]}
    state["apps"] = [dict(path=p, filename=p.replace("\\", "/").split("/")[-1],
                          focused=bool(rng.randrange(2)), maximized=bool(rng.randrange(2)),
                          fullscreen=bool(rng.randrange(2))) for p in rng.sample(paths, rng.randrange(5))]
    policy = {k: rng.randrange(3) for k in ("focused", "maximized", "fullscreen", "covered", "battery", "saver")}
    policy.update(batteryFps=rng.randrange(241), rules=[rule(rng.choice(paths + ["EDITOR.EXE"])) for _ in range(rng.randrange(7))])
    case(policy, state, bool(rng.randrange(2)))

for value in (None, True, 1, "bad", [], [1]):
    case(value)
for k in ("focused", "maximized", "fullscreen", "covered", "battery", "saver", "batteryFps"):
    for v in (None, True, -1, 241, 1.0, "1", [], {}):
        case({k: v})
r = dict(path="editor", filenameOnly=True, enabled=True, when=3, action=2)
for key in r:
    case({"rules": [{k: v for k, v in r.items() if k != key}]})
for v in (None, True, -1, 1, {}, "broken", [None], [0], [r]*128, [r]*129):
    case({"rules": v})
for v in (None, 1, True, "", "x\0y", "x"*32769, "é"*16384, "é"*16385):
    case({"rules": [dict(r, path=v)]})
for v in (None, 1, "yes", {}, []):
    case({"rules": [dict(r, enabled=v)]})
    case({"rules": [dict(r, filenameOnly=v)]})
for v in (None, 4, True, 2.0, -1, "0"):
    case({"rules": [dict(r, when=v)]})
    case({"rules": [dict(r, action=v)]})

data = "".join(json.dumps(x, ensure_ascii=False, separators=(",", ":"))+"\n" for x in req)
raw = [
    '{"policy":{"batteryFps":-0},"state":{"battery":true},"manual":false}',
    '{"policy":{"batteryFps":-0.0},"state":{},"manual":false}',
    '{"policy":{"batteryFps":-0e0},"state":{},"manual":false}',
    '{"policy":{"focused":-0,"dummy":"-0"},"state":{},"manual":false}',
    '{"policy":{"rules":[{"path":"-0","filenameOnly":true,"enabled":true,"when":-0,"action":2}]},"state":{"apps":[{"filename":"-0"}]},"manual":false}',
]
req.extend(map(json.loads, raw))
data += "\n".join(raw) + "\n"

def run(binary):
    p = subprocess.run([binary], input=data, encoding="utf-8", capture_output=True, check=True)
    return [json.loads(line) for line in p.stdout.splitlines()]
a, b = map(run, sys.argv[1:3])
assert len(a) == len(b) == len(req), (len(a), len(b), len(req))
mismatches = [(i, req[i], x, y) for i,(x,y) in enumerate(zip(a,b)) if x != y]
for i, q, x, y in mismatches[:10]:
    print(f"{i}: {str(q)[:180]}: C++ {x!r} != Rust {y!r}", file=sys.stderr)
if mismatches:
    sys.exit(f"{len(mismatches)} of {len(req)} cases differ")
print(f"Exact match across {len(req)} cases ({sum('error' in x for x in a)} rejection/error cases)")
