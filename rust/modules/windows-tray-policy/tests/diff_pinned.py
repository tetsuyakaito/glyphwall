#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compile mechanically extracted pinned C++ tray policy behind host mocks."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from random import Random
from shlex import split
from subprocess import run
from tempfile import TemporaryDirectory

PIN = "0f116dcf5f874911bbeea8f7b94891472deda453"
ROOT = Path(__file__).resolve().parent.parent

def output(args, *, data=None):
    return run(args, input=data, check=True, stdout=-1).stdout

def section(text, begin, end):
    assert text.count(begin) == 1, begin
    i = text.index(begin)
    j = text.index(end, i)
    return text[i:j]

def oracle(reference):
    assert output(["git", "-C", reference, "rev-parse", "HEAD"]).decode().strip() == PIN
    assert not output(["git", "-C", reference, "status", "--porcelain", "--untracked-files=no"])
    tray = output(["git", "-C", reference, "show", f"{PIN}:platform/tray.cpp"]).decode()
    daemon = output(["git", "-C", reference, "show", f"{PIN}:src/daemon.cpp"]).decode()
    source = (ROOT / "tests/oracle.cpp.in").read_text(encoding="utf-8")
    pieces = {
        "@@TOOLTIP@@": section(tray, "std::wstring tooltip(", "} // namespace"),
        "@@TIP_COPY@@": section(tray, "            auto tip =", "\n        }\n        installed = "),
        "@@OPEN_MENU@@": section(tray, "    void open() {", "    static LRESULT CALLBACK procedure"),
        "@@UPDATE_COMMAND@@": section(tray, "void Tray::update(", "} // namespace gf"),
        "@@DAEMON_TICK@@": section(daemon, "        if (tray) {", "        if (generation != display.generation())"),
    }
    for key, value in pieces.items():
        assert source.count(key) == 1
        source = source.replace(key, value)
    return source

def cases():
    samples = [
        b"", b"Policy", b"Battery / unplugged", b"GPU build", b"error!", bytes(range(256)),
        b"x" * 127 + b"\xc3\xa9", b"x" * 128 + b"y", b"embedded\0NUL", b"\0", b"\xf0\x9f\x90\x88",
    ]
    r = Random(41733)
    for offline in (0, 1):
        for one in range(8):
            for two in range(8):
                for i in range(16):
                    reason, host, last = (r.choice(samples) for _ in range(3))
                    flags = [r.choice([-1, 0, 1]) for _ in range(2)]
                    count = r.choice([-999, -1, 0, 1, 2, 20, 2147483647])
                    row = [offline, reason.hex() or "-", host.hex() or "-", last.hex() or "-",
                           *flags, count, one, two, i % 2]
                    yield " ".join(map(str, row))

def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("--cflags", default="", help="e.g. -I/path/to/nlohmann/include")
    parser.add_argument("--target", type=Path, help="Optional separate Cargo target directory")
    args = parser.parse_args()
    assert __debug__, "run check without Python -O"
    with TemporaryDirectory(prefix="glyphwall-tray-policy-") as temp:
        work = Path(temp)
        target = args.target or (work / "target")
        cpp = work / "tray.cpp"
        cpp.write_text(oracle(args.reference.resolve()), encoding="utf-8")
        cxx = work / "tray-oracle"
        run(["g++", "-std=c++20", "-O2", "-pthread", *split(args.cflags), cpp, "-o", cxx], check=True)
        run(["cargo", "build", "--offline", "--locked", "--release", "--manifest-path",
             ROOT / "Cargo.toml", "--target-dir", target, "--example", "transcript"], check=True)
        rust = target / "release/examples/transcript"
        rows = list(cases())
        payload = ("\n".join(rows) + "\n").encode()
        left, right = output([cxx], data=payload).splitlines(), output([rust], data=payload).splitlines()
        assert len(left) == len(right) == len(rows), (len(left), len(right), len(rows))
        for i, (a, b) in enumerate(zip(left, right)):
            if a != b:
                for j, (x, y) in enumerate(zip(a.split(b"|"), b.split(b"|"))):
                    if x != y:
                        raise AssertionError((i, rows[i], j, x, y))
                raise AssertionError((i, rows[i], a, b))
        print(f"Pinned C++: {PIN}")
        print(f"Matched {len(rows)} exact transcripts with two menus and five daemon ticks per scenario.")
        digest = sha256(b"\n".join(left)).hexdigest()
        print(f"Trace SHA-256: {digest}")
        print("Host mock only: no Windows shell, native Unicode conversion, IPC, or desktop.")

if __name__ == "__main__":
    main()
