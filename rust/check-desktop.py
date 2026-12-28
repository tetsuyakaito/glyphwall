#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Exercise the release daemon only on disposable Xvfb and Wayland outputs."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess as sp
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]


@contextmanager
def child(args, env, log):
    with log.open("xb") as output:
        proc = sp.Popen(args, env=env, stdin=sp.DEVNULL, stdout=output, stderr=sp.STDOUT)
        try:
            yield proc
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=3)
                except sp.TimeoutExpired:
                    proc.kill()
                    proc.wait()


def wait(proc, description, probe, timeout=12):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if proc.poll() is not None:
            raise RuntimeError(f"{description}: child exited with {proc.returncode}")
        result = probe()
        if result:
            return result
        time.sleep(0.1)
    raise TimeoutError(description)


def exercise(binary, backend, env, work):
    def command(*args, retry=False):
        run = sp.run([binary, *args], env=env, capture_output=True, timeout=10)
        if run.returncode and not retry:
            raise RuntimeError(run.stderr.decode(errors="replace"))
        return run.stdout if not run.returncode else None

    def status():
        return json.loads(command("status", "--json", retry=True) or b"{}")

    def screen():
        return (status().get("outputs") or [{}])[0]

    with child([binary, "daemon", "--backend", backend], env, work / "daemon.log") as daemon:
        wait(daemon, "daemon startup", lambda: status().get("outputs"))
        if status()["backend"] != backend:
            raise RuntimeError("Unexpected fallback backend")
        for filename, effect in [("landscape.png", "none"), ("motion.mp4", "wipe")]:
            source = (ROOT / "examples/media" / filename).resolve(strict=True)
            command("set", source, "--transition", effect, "--duration-ms", "400", "--fps", "30")
            wait(daemon, filename, lambda: screen().get("source") == str(source))

        def progress():
            before = screen()
            def advanced():
                now = screen()
                return now["frames"] >= before["frames"] + 3 and now["pts"] != before["pts"]
            wait(daemon, "playback progress", advanced)

        progress()
        command("pause")
        wait(daemon, "pause", lambda: status().get("paused"))
        time.sleep(0.2)
        paused = screen()
        time.sleep(0.35)
        current = screen()
        if any(paused[key] != current[key] for key in ("frames", "pts")):
            raise RuntimeError("Playback advanced while paused")
        command("resume")
        progress()
        command("adjust", "--mono")
        wait(daemon, "live edit", lambda: screen()["settings"]["mono"])
        command("stop")
        if daemon.wait(timeout=5):
            raise RuntimeError("Unexpected daemon exit")


def run(mode, binary, work):
    # Never use the caller's compositor, sockets, session bus or settings.
    env = {k: os.environ[k] for k in ("PATH", "LD_LIBRARY_PATH", "XAUTHORITY") if k in os.environ}
    env.update(HOME=str(work), GLYPHFALL_ROOT=str(ROOT), XDG_RUNTIME_DIR=str(work),
               XDG_STATE_HOME=str(work/"state"), XDG_CONFIG_HOME=str(work/"config"),
               XDG_CACHE_HOME=str(work/"cache"), LIBGL_ALWAYS_SOFTWARE="1", LP_NUM_THREADS="2")
    if mode in ("x11", "niri"):
        # xvfb-run creates the X authority file and socket for this invocation.
        env["DISPLAY"] = os.environ["DISPLAY"]
        if not env["DISPLAY"].startswith(":") or not env.get("XAUTHORITY"):
            raise RuntimeError("Private Xvfb session required")
    if mode == "x11":
        exercise(binary, mode, env, work)
    else:
        config = work / "compositor.conf"
        config.write_text("xwayland disable\noutput * mode 800x600\n" if mode == "sway" else "")
        if mode == "sway":
            env.update(WLR_BACKENDS="headless", WLR_RENDERER="pixman",
                       WLR_LIBINPUT_NO_DEVICES="1", WLR_HEADLESS_OUTPUTS="1")
        with child([mode, "-c", config], env, work/"compositor.log") as compositor:
            def socket():
                return next((p.name for p in work.glob("wayland-*") if p.is_socket()), None)
            env["WAYLAND_DISPLAY"] = wait(compositor, "Wayland socket", socket)
            env.pop("DISPLAY", None)
            exercise(binary, "wayland", env, work)
    print(f"{mode}: still, wipe, video, pause, resume, live edit and stop passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=["x11", "sway", "niri"])
    parser.add_argument("binary", type=Path)
    args = parser.parse_args()
    if os.geteuid() == 0:
        parser.error("Use an ordinary user")
    binary = args.binary.resolve(strict=True)
    work = Path(tempfile.mkdtemp(prefix=args.mode + "-", dir=binary.parent.parent.parent))
    print("Test directory", work, flush=True)
    run(args.mode, binary, work)
