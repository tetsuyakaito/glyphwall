#!/usr/bin/env python3
"""Black-box capture checks. Pass executable, fixture directory and scratch directory."""
import argparse
import csv
from pathlib import Path
from statistics import median
import subprocess

from PIL import Image, ImageChops, ImageStat

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("binary", type=Path)
parser.add_argument("fixtures", type=Path)
parser.add_argument("out", type=Path)
parser.add_argument("--stills-only", action="store_true")
args = parser.parse_args()
sky, red, video = "landscape.png", "scarlet.png", "motion.mp4"
beats = [0, .20, .55, .85, 1.25, 1.45, 1.90, 2.25, 2.70, 2.80, 3.50]


def capture(name, old, new, times, *flags, size="1920x1080", defaults=False):
    folder = args.out / name
    cmd = [args.binary.resolve(), "capture", "--dir", folder, "--size", size,
           "--to", args.fixtures/new, "--seed", "42", *flags]
    # These reference crops and timestamps use the original 2.8 s, 320-column storyboard.
    if not defaults and "--duration-ms" not in flags:
        cmd += ["--duration-ms", "2800"]
    if not defaults and "--cols" not in flags:
        cmd += ["--cols", "320"]
    if old:
        cmd += ["--from", args.fixtures/old]
    if times:
        cmd += ["--times", ",".join(map(str, times))]
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, timeout=180)
    with (folder/"frames.csv").open() as stream:
        rows = list(csv.DictReader(stream))
    if times:
        assert len(rows) == len(times)
        assert all(abs(float(r["seconds"])-t) < 1e-7 for r, t in zip(rows, times))

    def frame(i):
        with Image.open(folder/f"{i:06}.png") as im:
            assert size == f"{im.width}x{im.height}"
            assert im.getchannel("A").getextrema() == (255, 255)
            return im.convert("RGB")
    return frame, rows


def same(a, b):
    delta = ImageChops.difference(a, b)
    assert not delta.getbbox(), (delta.getbbox(), ImageStat.Stat(delta).mean)


def track(old, new, x):
    # 12 rows of the amber sun's upper edge in one original text column.
    patch = old.crop((x, 192, x+6, 336))
    strip = new.crop((x, 192, x+6, 1080))
    def profile(im):
        return im.convert("L").resize((1, im.height)).tobytes()
    src, dst = profile(patch)[::6], profile(strip)
    shift = min(range(strip.height-143), key=lambda j:
                sum(abs(u-v) for u, v in zip(src, dst[j:j+144:6])))
    # Verify all RGB strokes after estimating shift with a sparse 1D search.
    match = strip.crop((0, shift, 6, shift+144))
    error = sum(ImageStat.Stat(ImageChops.difference(patch, match)).mean)/3
    return shift, error


def center(im):
    # Isolate the gold sun against the predominantly blue landscape.
    r, g, b = im.resize((320, 180), Image.Resampling.BOX).split()
    signal = ImageChops.subtract(g, b).crop((45, 28, 135, 98)).tobytes()
    return [6*sum(v*coord(i) for i, v in enumerate(signal))/sum(signal)
            for coord in (lambda i: i % 90 + 45.5, lambda i: i // 90 + 28.5)]


def stills():
    fall, rows = capture("fall", sky, red, beats)
    back, _ = capture("reverse", red, sky, beats)
    for name, frames, source in [("red", fall, red), ("blue", back, sky)]:
        direct, _ = capture(name, None, source, [0], "--transition", "none")
        coarse, _ = capture(name+"80", None, source, [0], "--transition", "none", "--cols", "80")
        for i in [4, 5]:
            same(frames(i), coarse(0))
        for i in [8, 9, 10]:
            same(frames(i), direct(0))
        for i in range(len(beats)):
            assert frames(i).convert("L").getextrema()[1] > 90
    same(fall(0), back(9))
    same(back(0), fall(9))
    assert [r["phase"] for r in rows] == ["fall"]*4 + ["hold"]*2 + ["refine"]*2 + ["resolved"] + ["steady"]*2

    old, mid = fall(0), fall(2)
    shifts = [track(old, mid, x) for x in range(420, 684, 6)]
    good = [d for d, err in shifts if err < 27 and d > 120]
    print("Sun travel at 550ms, px (unmatched = '-')", [d if e < 27 else "-" for d, e in shifts])
    assert len(good) >= 32 and median(good) > 210
    assert sum(abs(x-y) > 24 for x, y in zip(good, good[1:])) >= 4
    top = (0, 0, 1920, 144)
    assert ImageStat.Stat(ImageChops.difference(back(2).crop(top), back(4).crop(top))).mean[2] < 6
    # Check that the outgoing red subject keeps its hue near the bottom.
    r, g, b = ImageStat.Stat(back(2).crop((0, 880, 1920, 1080))).mean
    assert r > 2*max(g, b), (r, g, b)
    positions = [center(back(i)) for i in range(4, 10)]
    print("Sun center, px", [[round(v, 1) for v in xy] for xy in positions])
    for x, y in positions:
        assert abs(x-549) < 24 and abs(y-434) < 48
    for direction in ("left-to-right", "right-to-left"):
        wipe, _ = capture(direction, sky, red, [0, .001, .6, 1.25, 2.8], "--transition", "wipe", "--direction", direction)
        same(wipe(0), old)
        # At 1 ms the wipe shader runs but the first glyph has not changed.
        # Every pixel must still match the outgoing still shader exactly.
        same(wipe(1), old)
        same(wipe(3), fall(4))
        same(wipe(4), fall(9))
        sides = [(0, 0, 288, 1080), (1632, 0, 1920, 1080)]
        if direction == "right-to-left":
            sides.reverse()
        for box, expected in zip(sides, [fall(4), old]):
            same(wipe(2).crop(box), expected.crop(box))
    instant, _ = capture("zero", sky, red, [0], "--duration-ms", "0")
    same(instant(0), fall(9))
    blank, _ = capture("spaces", sky, red, beats, "--spaces")
    for i in range(len(beats)):
        assert all(lo == hi and hi <= 5 for lo, hi in blank(i).getextrema())
    mono, _ = capture("mono", None, sky, [0], "--mono", "--transition", "none")
    r, g, b = mono(0).split()
    assert ImageChops.difference(r, b).getextrema()[1] <= 3
    assert ImageChops.difference(r, g).getextrema()[1] <= 3
    assert ImageStat.Stat(r).stddev[0] > 20
    for y in [0, 1078]:
        assert old.crop((0, y, 1920, y+1)).tobytes() != old.crop((0, y+1, 1920, y+2)).tobytes()
    print("Still endpoints, hold, motion, wipe, spaces and mono passed")


def cadence():
    def run(hz):
        return capture(str(hz), sky, red, None, "--fps", str(hz), "--seconds", "3.5",
                       "--cols", "160", size="960x600")
    slow, s = run(30)
    fast, f = run(60)
    assert (len(s), len(f)) == (106, 211)
    for i, row in enumerate(s):
        assert row["seconds"] == f[2*i]["seconds"]
        same(slow(i), fast(2*i))
    widths = [float(r["a"])**(1-float(r["mix"]))*float(r["b"])**float(r["mix"]) for r in f]
    assert widths == sorted(widths) and set(r["a"] for r in f) == {"80", "120", "160"}
    for i in range(len(f)):
        assert fast(i).convert("L").getextrema()[1] > 90
    # At 1920px wide, 60px bands are exactly five final grid rows.
    fit, _ = capture("contain", None, sky, [0], "--transition", "none", "--fit", "contain", size="1920x1200")
    ref, _ = capture("reference", None, sky, [0], "--transition", "none")
    im = fit(0)
    for y in (0, 1152):
        assert im.crop((0, y, 1920, y+48)).convert("L").getextrema()[1] <= 5
    diff = ImageChops.difference(im.crop((0, 60, 1920, 1140)), ref(0))
    assert max(ImageStat.Stat(diff).mean) < 2, ImageStat.Stat(diff).mean
    print("106 matching frames at 30/60 Hz, monotonic detail, 16:10 contain passed")


def movies():
    times = beats + [4.5, 5.95, 6.0, 6.1, 6.5]
    moving, rows = capture("image-video", sky, video, times)
    assert all(r["phase"] == "steady" for r in rows[9:])
    # Prime only the coarse grid at t=0. The short reference transition is
    # over before its next sample, giving both 320 grids a cold start at 2.70.
    reference, direct_rows = capture("play-progressive", None, video, [0]+times[8:],
                                     "--duration-ms", "1")
    for i in range(8, len(times)):
        assert direct_rows[i-7]["phase"] == "steady"
        same(moving(i), reference(i-7))
    for i in range(1, len(times)):
        assert rows[i]["pts"] != rows[i-1]["pts"]
        assert ImageChops.difference(moving(i), moving(i-1)).getbbox()
    end, _ = capture("video-image", video, red, beats, "--old-time", ".55")
    old, _ = capture("video-old", None, video, [.55], "--transition", "none")
    same(end(0), old(0))
    same(end(9), end(10))
    # Give the same final grid identical frame history in both paths, including
    # every pre-roll sample, so glyph hysteresis is comparable across both loops.
    times = sorted(set(times + [2.95, 3, 3.05, 5.9, 6.05]))
    for code in ("mp4", "webm"):
        source = "motion."+code
        switched, rows = capture("v2v-"+code, "motion.mkv", source, times, "--old-time", ".55",
                                 "--start-cols", "320", "--cols", "320")
        steady, direct = capture("play-"+code, None, source, times, "--transition", "none", "--cols", "320")
        same(switched(0), old(0))
        assert [r["pts"] for r in rows] == [r["pts"] for r in direct]
        for i, t in enumerate(times):
            if t >= 1.25:
                same(switched(i), steady(i))
            if t >= 2.8:
                assert rows[i]["phase"] == "steady"
        for t in (3, 6):
            i = times.index(t)
            assert float(rows[i]["pts"]) < .05 and float(rows[i-1]["pts"]) > 2.85
    print("Video switches and history-matched playback through two loops passed")


if __name__ == "__main__":
    if not __debug__:
        parser.error("Run without Python optimization to enable assertions")
    default, rows = capture("default", sky, red, [0, 2.5, 4.9, 5.0], defaults=True)
    assert [r["phase"] for r in rows] == ["fall", "hold", "resolved", "steady"]
    assert rows[-1]["a"] == rows[-1]["b"] == "200"
    # Compare defaults against explicit settings with the same sampling history.
    explicit, _ = capture("explicit200", sky, red, [0, 2.5, 4.9, 5.0],
                          "--duration-ms", "5000", "--cols", "200")
    for index in range(4):
        same(default(index), explicit(index))
    same(default(2), default(3))
    print("5-second default transition and 200-column endpoint passed")
    stills()
    cadence()
    if not args.stills_only:
        movies()
