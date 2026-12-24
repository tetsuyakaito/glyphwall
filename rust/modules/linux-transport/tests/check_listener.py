#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import os
from pathlib import Path
import subprocess

path = Path(__file__).resolve().parent.parent
env = dict(os.environ, XDG_RUNTIME_DIR=str(path/"target"/"private"), LC_ALL="C")

def run(binary, mode, length):
    raw = subprocess.check_output([path/"target"/binary, str(mode), str(length)], env=env, text=True).rstrip("\n")
    outcome, *fields = raw.split("|")
    return outcome, dict(x.split("=", 1) for x in fields)

def c(mode, length=0):
    return run("listener_oracle", mode, length)
def rust(mode, length=0):
    return run("listener_probe", mode, length)

def parity(mode, length=0):
    a, b = c(mode,length), rust(mode,length)
    assert a[0] == b[0], (mode, length, a, b)
    keys = ("bad","trace","sent","body")
    assert all(a[1][k] == b[1][k] for k in keys), (mode,length,a,b)
    assert b[1]["bad"] == "0", (mode,length,a,b)
    assert all(b[1][k]=="0" for k in ("lock","socket","peer")), (mode,length,b)
    return a[1], b[1]

for mode in range(16):
    a,b=parity(mode)
    # C++ constructor failure leaves a successfully bound node behind.
    # The port unlinks its own node on chmod/listen failure.
    if mode in (8,9): assert a["unlink"]=="0" and b["unlink"]=="1", (mode,a,b)
    else: assert a["unlink"]==b["unlink"], (mode,a,b)
    if mode in (2,3,4,6,7,8,9): assert a["lock"]=="1", (mode,a)
for mode in (17,): parity(mode)
for n in (0,32,64,1024,65535,65536):
    a,b=parity(18,n)
    assert b["body"]=='{"ack":true}', (n,b)
# If the pathname changes before identity capture, fail rather than chmoding
# a replacement. If it changes while held, Rust drop leaves replacement alone.
a,b=c(16),rust(16);assert a[0]=="ok" and b[0].startswith("ERR:Bound runtime socket changed:"), (a,b)
assert b[1]["trace"]=="1234" and b[1]["unlink"]=="0" and b[1]["lock"]=="0" and b[1]["socket"]=="0", b
a,b=c(20),rust(20); assert a[0]==b[0]=="ok" and a[1]["unlink"]=="1" and b[1]["unlink"]=="0", (a,b)
print("23 C++/Rust listener parity cases matched; 2 deliberate replacement guards verified.")
print("Constructor failure and drop close live file descriptors held by the Rust listener; bound-node cleanup differs deliberately.")
assert not os.path.lexists(path/"target"/"private"/"glyphfall.sock"), "Use a fresh test-only runtime directory."
a,b=c(-1),rust(-1)
assert a==b,(a,b)
print("Native unmocked listener construction:", b[0])
