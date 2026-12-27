#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compile the pinned C++ trace open/row statements and compare Rust engine output."""
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

pinned = "0f116dcf5f874911bbeea8f7b94891472deda453"
ref = Path(sys.argv[1]).resolve()
checked = subprocess.check_output(["git", "-C", ref, "rev-parse", "HEAD"], text=True).strip()
if checked != pinned:
    sys.exit(f"unexpected reference: {checked}")
daemon = subprocess.check_output(["git", "-C", ref, "show", f"{pinned}:src/daemon.cpp"], text=True)
windows = subprocess.check_output(["git", "-C", ref, "show", f"{pinned}:platform/windows.cpp"], text=True)
output = re.search(r'constexpr auto primary = "([^"]+)";', windows)[1]
opener = daemon.split('        if (auto file = std::getenv("GLYPHFALL_TRACE")) {', 1)[1].split(
    "\n        }", 1
)[0]
opener = 'if (auto file = std::getenv("GLYPHFALL_TRACE")) {' + opener + "\n}"
row = daemon.split("                    if (trace.is_open()) {", 1)[1].split(
    "\n                    }", 1
)[0]
row = "if (trace.is_open()) {" + row + "\n}"
main = r'''
#include <algorithm>
#include <cstdlib>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <string>
struct State { bool dirty; long long shown, due; double presentMs; };
double seconds(long long from, long long to) { return (to - from) / 1'000'000'000.; }
int main() {
    std::ofstream trace;
    try { OPEN }
    catch (const std::exception& e) { std::cerr << e.what(); return 1; }
    struct Output { std::string name; } o{"OUTPUT"};
    struct Pixel { double pts; } pixel{};
    auto frame = &pixel;
    struct Play { unsigned long long id; } play{};
    struct Scene { struct { std::string phase; } state; } scene{};
    auto emit = [&](unsigned long long id, double elapsed, double pts, const char* phase,
                    bool dirty, long long shown, long long due, long long stamp) {
        State s{dirty, shown, due, 3.125};
        const auto dispatch = stamp;
        const auto start = dispatch + 1'234'567;
        const auto period = 1. / 16.;
        play.id = id;
        frame->pts = pts;
        scene.state.phase = phase;
        ROW
    };
    emit(19, 0., 0., "fall", true, 0, 1'000'000'000, 1'000'000'000);
    emit(19, .25, .25, "fall", false, 1'000'000'000, 1'062'500'000, 1'250'000'000);
    // Resume shifts previous presentation and due time by the 1 s pause.
    emit(19, .5, .5, "fall", false, 2'250'000'000, 2'312'500'000, 2'500'000'000);
    emit(25, 0., 0., "still", true, 2'500'000'000, 3'125'000'000, 3'125'000'000);
}
'''
main = main.replace("OPEN", opener).replace("OUTPUT", output).replace("ROW", row)
root = Path(__file__).resolve().parent.parent
with tempfile.TemporaryDirectory(prefix="glyphfall-trace-oracle-") as scratch:
    scratch = Path(scratch)
    oracle, fixture, csv = (scratch / x for x in ("oracle", "oracle.cpp", "trace.csv"))
    fixture.write_text(main)
    subprocess.run(["g++", "-std=c++20", fixture, "-o", oracle], check=True)
    env = os.environ.copy()
    env.pop("GLYPHFALL_TRACE", None)
    subprocess.run([oracle], env=env, check=True)
    env["GLYPHFALL_TRACE"] = str(scratch / "missing" / "trace.csv")
    failure = subprocess.run([oracle], env=env, capture_output=True)
    if (failure.returncode, failure.stderr) != (1, b"Cannot open GLYPHFALL_TRACE"):
        sys.exit(f"incorrect C++ open failure: {failure}")
    env["GLYPHFALL_TRACE"] = str(csv)
    subprocess.run([oracle], env=env, check=True)
    result = subprocess.run(
        ["cargo", "test", "--release", "--offline", "--locked", "--test", "engine",
         "trace_uses_committed_ids", "--", "--nocapture"],
        cwd=root, capture_output=True, check=True,
    )
    rust = result.stdout.split(b"TRACE_BEGIN\n", 1)[1].split(b"TRACE_END", 1)[0]
    if rust != csv.read_bytes():
        sys.exit(f"trace differs:\nRust={rust!r}\nC++={csv.read_bytes()!r}")
    print("PASS: 4 exact C++/Rust CSV rows and their header; absent-env/open-error fixture")
