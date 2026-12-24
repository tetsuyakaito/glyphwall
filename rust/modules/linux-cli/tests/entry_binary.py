#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import os
import subprocess
import sys
cases=[[], ["--help"], ["--version"], ["--version","--help"], ["daemon","--help"],
       ["capture","--","--help"], ["never-a-command"], ["status","--this-flag-does-not-exist"]]
env=dict(os.environ)
for key in ("DISPLAY","WAYLAND_DISPLAY","WAYLAND_SOCKET"):
    env.pop(key,None)
env["GLYPHFALL_ROOT"]="/nonexistent-test-fixture"
for args in cases:
    runs=[subprocess.run([binary,*args],env=env,capture_output=True) for binary in sys.argv[1:3]]
    values=[(r.returncode,r.stdout,r.stderr) for r in runs]
    assert values[0]==values[1],(args,values)
print(f"{len(cases)} actual CLI invocations matched pinned C++ byte-for-byte (help/version/invalid args), without any compositor or socket.")
