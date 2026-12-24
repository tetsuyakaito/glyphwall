#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare backend selection and no-retry failure handling without any display connection."""
import itertools,os,subprocess,sys
from pathlib import Path
root=Path(sys.argv[1]).resolve()
here=Path(__file__).resolve().parent
assert subprocess.check_output(["git","-C",root,"rev-parse","HEAD"],text=True).strip()=="0f116dcf5f874911bbeea8f7b94891472deda453"
subprocess.run(["git","-C",root,"diff","--quiet","HEAD","--","platform/desktop.cpp"],check=True)
dest=here.parent/"target"/"backend-policy"
dest.mkdir(parents=True,exist_ok=True)
text=(root/"platform/desktop.cpp").read_text()
start=text.index("struct Desktop::Impl")
end=text.index("std::vector<Output> Desktop::outputs()",start)
(dest/"desktop_policy.inc").write_text(text[start:end])
oracle=dest/"oracle"
subprocess.run(["c++","-std=c++20","-O2",f"-I{dest}",here/"backend_policy.cpp","-o",oracle],check=True)
rust=here.parent/"target"/"debug"/"examples"/"backend_policy"
n=0
for request,display,socket,reject in itertools.product(
        ["auto","x11","wayland","dummy",""],[None,"","wayland-3"],[None,"","27"],["none","x11","wayland"]):
    env=dict(os.environ)
    for k,v in [("WAYLAND_DISPLAY",display),("WAYLAND_SOCKET",socket)]:
        env.pop(k,None)
        if v is not None:env[k]=v
    a,b=[subprocess.check_output([binary,request,reject],env=env,text=True) for binary in [oracle,rust]]
    assert a==b,(request,display,socket,reject,a,b)
    n+=1
print(f"{n} backend choices / selected connection failures matched the pinned C++ policy, including empty environment values and no fallback on failure.")
