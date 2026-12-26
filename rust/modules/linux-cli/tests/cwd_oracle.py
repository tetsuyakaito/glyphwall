#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare native argv forwarding inside a private Linux socket and working directory."""
import argparse
import os
from pathlib import Path
import socket
import subprocess
import tempfile


def run(exe, cwd, runtime, args):
    with socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET) as server:
        sock = runtime / "glyphfall.sock"
        sock.unlink(missing_ok=True)
        server.bind(str(sock))
        server.listen(1)
        server.settimeout(3)
        env = {"HOME": str(runtime), "XDG_RUNTIME_DIR": str(runtime)}
        with subprocess.Popen([exe, *args], cwd=cwd, env=env, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as proc:
            try:
                peer, _ = server.accept()
                with peer:
                    peer.settimeout(3)
                    request = peer.recv(65536)
                    if request:
                        peer.sendall(b'{"result":true}')
                stdout, stderr = proc.communicate(timeout=4)
                return proc.returncode, stdout, stderr, request
            finally:
                if proc.poll() is None:
                    proc.kill()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--scratch", type=Path, required=True)
    options = parser.parse_args()
    programs = [p.resolve(strict=True) for p in (options.reference, options.candidate)]
    mismatches = total = 0
    with tempfile.TemporaryDirectory(dir=options.scratch.resolve()) as tmp:
        runtime = Path(tmp)
        for sub in (b"normal", b"bad-\xff", b"bad-\xe2\x82"):
            cwd = runtime / os.fsdecode(sub)
            cwd.mkdir()
            for command in ("set", "playlist"):
                for arg in ("foo.png", "a//./b", "/fixed/file", "夜.png", b"raw-\xff", "\ue000\ue1ff"):
                    expected, actual = [run(p, cwd, runtime, [command, arg]) for p in programs]
                    if expected[0] or not expected[-1]:
                        raise RuntimeError(f"Invalid reference response {expected}")
                    total += 1
                    if expected != actual:
                        mismatches += 1
                        print(sub, command, arg, expected, actual)
    print("mismatches", mismatches, "of", total)
    return int(bool(mismatches))


if __name__ == "__main__":
    raise SystemExit(main())
