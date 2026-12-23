#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Fail closed on model source drift, same-path generation, or incomplete v1 receipt."""
import importlib.util, pathlib, subprocess, sys, tempfile
p=pathlib.Path
m=p(__file__).resolve().parents[1]; ref=p(sys.argv[1]).resolve()
original=ref/"gui"/"PerformanceModel.cpp"
def run(src,dst): return subprocess.run([sys.executable,m/"qt"/"port_model.py",src,dst],capture_output=True)
with tempfile.TemporaryDirectory() as tmp:
    t=p(tmp)
    assert run(original,t/"ok.cpp").returncode==0
    assert run(original,original).returncode!=0
    bad=t/"drift.cpp";bad.write_bytes(original.read_bytes()+b"\n")
    assert run(bad,t/"bad-out.cpp").returncode!=0 and not (t/"bad-out.cpp").exists()
v=m.parent/"windows-picker-bridge"/"tests"/"full"/"verify_cross.py"
spec=importlib.util.spec_from_file_location("cross_verifier",v)
verifier=importlib.util.module_from_spec(spec);spec.loader.exec_module(verifier)
verifier.ensure_v1_receipt_supported({"Qt6Core.dll","glyphfall_wire.dll"})
try:verifier.ensure_v1_receipt_supported({"Qt6Core.dll","GLYPHFALL_PERFORMANCE_MODEL.DLL"})
except ValueError as e:assert "does not cover" in str(e)
else:raise AssertionError("legacy receipt accepted untracked opt-in DLL")
print("PASS: pinned copy generation, source-drift/same-path refusals, legacy receipt acceptance/refusal")
