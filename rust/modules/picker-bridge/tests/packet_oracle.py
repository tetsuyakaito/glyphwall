#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
from hashlib import sha256
from pathlib import Path
import itertools, json, random, re, subprocess, sys, tempfile
reference, headers, runner = map(Path, sys.argv[1:])
pin = "0f116dcf5f874911bbeea8f7b94891472deda453"
assert subprocess.check_output(["git","-C",reference,"rev-parse","HEAD"],text=True).strip()==pin
assert not subprocess.check_output(["git","-C",reference,"diff","--name-only",pin,"--","gui/Bridge.cpp"],text=True)
original=(reference/"gui/Bridge.cpp").read_text()
body=re.search(r"auto bytes = (.*?);",original).group(1)
limit=int(re.search(r"bytes.size\(\) > (\d+)",original).group(1))
timer=re.search(r"QTimer::singleShot\((args\[0\] == .*?), this",original).group(1)
error=re.search(r'throw std::runtime_error\(("Cannot send [^"]+")\)',original).group(1)
cpp=f'''
#include <glyphfall/app.hpp>
#include <iostream>
int main() {{
  std::string line;
  while(std::getline(std::cin,line)) {{
    auto args=gf::Json::parse(line).get<gf::Args>();
    auto bytes={body};
    auto data=bytes.size()>{limit}?gf::Json{{{{"error",{error}}}}}:gf::Json{{{{"packet",bytes}}}};
    std::cout << gf::Json({{{{"result",data}},{{"timeout_ms",{timer}}}}}).dump() << '\\n';
  }}
}}'''
commands=["status","status ","set","adjust","stop","playlist","rotation"]
special=["","\x00","\x01","\x1f","\r\n","\t","\"\\","/","夜","🎮","–","emoji\u2028and\u2029"]
cases=[[cmd,*args] for cmd in commands for args in itertools.product(special,repeat=2)]
for cmd in commands:
    prefix=len(json.dumps({"args":[cmd,""],"version":1},separators=(",",":")))
    for n in range(65536-prefix-2,65536-prefix+3):
        cases.append([cmd,"x"*n])
    cases.extend([[cmd, "夜"*((65536-prefix)//3)+("x"*extra)] for extra in range(7)])
rng=random.Random(4411)
for _ in range(350):
    cases.append([rng.choice(commands),*["".join(rng.choices(special,k=rng.randrange(25))) for _ in range(rng.randrange(8))]])
payload="\n".join(json.dumps(a,ensure_ascii=False) for a in cases)+"\n"
with tempfile.TemporaryDirectory() as tmp:
    root=Path(tmp)
    (root/"probe.cpp").write_text(cpp)
    subprocess.run(["c++","-std=c++20","-O2","-I"+str(reference/"include"),"-I"+str(headers),root/"probe.cpp","-o",root/"cpp"],check=True)
    def run(bin):
        return [json.loads(line) for line in subprocess.run([bin],input=payload,text=True,capture_output=True,check=True).stdout.rstrip("\n").split("\n")]
    a,b=run(root/"cpp"),run(runner)
    assert len(a)==len(b)==len(cases)
    for i,(expected,actual) in enumerate(zip(a,b)):
        assert expected==actual,(i,str(cases[i])[:200],str(expected)[:200],str(actual)[:200])
print(f"PASS: {len(cases)} exact pinned C++ request serialization, rejection and timeout comparisons.")
