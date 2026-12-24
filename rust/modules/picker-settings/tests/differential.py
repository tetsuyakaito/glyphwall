#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import itertools
import json
import random
import subprocess
import sys

rng = random.Random(919293)
cases = []
default = {}
nondefault = {"transition":"wipe","direction":"right-to-left","fit":"contain","mono":True,"spaces":True,
              "duration-ms":1200,"start-cols":60,"max-cols":256,"cols":129,"fps":32,"seed":137}
keys = tuple(nondefault)
def case(config, key, value, only=None, target="", supports=True, args=("adjust",)):
    cases.append(dict(config=config,key=key,value=value,only=only,output=target,supportsMax=supports,args=args))

values = (None, True, False, 0, 1, -1, 7, 8, 60, 128, 240, 1024, 1025, 60000,
          2147483647,2147483648, 1.5, 1.0, "", "false", "true", "1", "0", " 0", "+1",
          "auto", "cover", "contain", "left-to-right", "right-to-left", "fall", "wipe", "none",
          "夜", "a\x00b", {}, [32])
for cfg,key,val in itertools.product((default, nondefault), (*keys,"WIDTH","", "color","調整"),values):
    case(cfg,key,val,"edits",rng.choice(("","eDP-1","出力 横 □")),bool(rng.randrange(2)))

for _ in range(1600):
    cfg = {k: v for k,v in nondefault.items() if rng.randrange(2)}
    k = rng.choice(keys)
    case(cfg,k,rng.choice(values),rng.choice((None, "edits", rng.sample(keys,rng.randrange(len(keys)+1)))),
         rng.choice(("","eDP-1","出力 横 □")),bool(rng.randrange(2)),
         rng.choice((("adjust",),("set", "/tmp/picker test – 夜.png"),("playlist", "/tmp/quotes’"))))
for target,supports,cols,mono,spaces in itertools.product(("", "出力"),(False,True),(None,8,128),(False,True),(False,True)):
    config = dict(nondefault,mono=mono,spaces=spaces)
    config.pop("cols") if cols is None else config.update(cols=cols)
    for only in (None,[],["cols"],["mono"],["max-cols","spaces"],["fit","fps"],list(keys)):
        case(config,"fps",60,only,target,supports)
case(nondefault,"fps",30,"edits","eDP-1",True)

lines = "".join(json.dumps(c,ensure_ascii=False)+"\n" for c in cases)
out = subprocess.run([sys.argv[1]],input=lines,text=True,capture_output=True,check=True)
results = out.stdout.splitlines()
assert len(results) == len(cases)
for i,line in enumerate(results):
    a,b = json.loads(line)
    if a != b:
        raise AssertionError((i,cases[i],a,b))
assert a["args"] == ["adjust","--output","eDP-1","--fps","30"]
assert a["fields"] == dict(nondefault,fps=30)
print(f"PASS: {len(cases)} settings edits matched original Qt/C++ fields, outcome, errors and ordered/filtered command arguments.")
