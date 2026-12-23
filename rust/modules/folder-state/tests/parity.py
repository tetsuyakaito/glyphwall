# SPDX-License-Identifier: GPL-3.0-or-later
import itertools, json, random, subprocess, sys
rows = []
def add(op, **data):
    rows.append(dict(op=op, **data))
dirs = ["", "/","//example/", "/dir/", ":","qrc:/assets",":/resource","/a//b/..","./abs","a","~/video",r"C:\foo","/日本/💜"]
values = ["", "/a.mp4", "📼", "\n\t\0", "<abc>/?", "\u2028\u2029", '"\\', "/a//b/../f"]
for directory, selected in itertools.product(dirs, values):
    state = dict(directory=directory, selected=selected)
    add("save", state=state)
    add("load", bytes=json.dumps(state, ensure_ascii=False))
for bytes_ in ('', '\ufeff{"directory":"/a"}','[{"directory":"/a"}]','true','42','null',
    '{"directory":1,"selected":"a"}','{"directory":"/a","selected":1}',
    '{"directory":"/one","directory":"/two"}','{"directory":"/a","selected":"\\ud800"}',
    '{"directory":"/a","selected":"\\udc00"}','{"directory":"/a\u0000"}',
    '{"directory":"/a"}\x00tail','{"directory":"/a"}garbage','{"directory":"/a",}',
    '{"directory":"/a"}'+' '*65536, ' '*65536+'{"directory":"/a"}',
    '{"directory":"/a","selected":"'+('📼'*16384)+'"}'):
    add("load", bytes=bytes_)
rng = random.Random(392)
for _ in range(2000):
    fields = ["/alpha","/beta","/gamma",""]
    f = lambda: dict(directory=rng.choice(fields), selected=rng.choice(values))
    add("select", restore=bool(rng.randrange(2)), current=rng.choice(["","/user"]),
        count=rng.choice([0,0,1]), playing=f(), recent=f(), saved=f(),
        available=rng.sample(fields,rng.randrange(5)))
recorded = "".join(json.dumps(x,ensure_ascii=True)+"\n" for x in rows)
def result(name):
    p = subprocess.run([name],input=recorded,capture_output=True,encoding="utf8",check=True)
    return [json.loads(line) for line in p.stdout.split("\n") if line]
a,b = map(result,sys.argv[1:3])
assert len(a) == len(b) == len(rows)
d = [(i, rows[i], x, y) for i, (x,y) in enumerate(zip(a,b)) if x!=y]

known_qt_string_quirks = {
    '{"directory":"/a","selected":"\\ud800"}',
    '{"directory":"/a","selected":"\\udc00"}',
    '{"directory":"/a\x00"}',
}
assert {q["bytes"] for _,q,_,_ in d if q["op"]=="load"} == known_qt_string_quirks, d
assert len(d) == len(known_qt_string_quirks), d
for i,q,x,y in d:
    print(f"Known Qt-only non-Rust JSON string behavior {i}: {q!r} -> C++ {x!r}; Rust {y!r}")
print(f"{len(rows) - len(d)} exact matches across {len(rows)} cases; {len(d)} explicitly documented Qt-only string cases.")
print(f"Cases: {sum(q['op']=='load' for q in rows)} loads, {sum(q['op']=='save' for q in rows)} saved JSON bodies, {sum(q['op']=='select' for q in rows)} restore decisions.")
