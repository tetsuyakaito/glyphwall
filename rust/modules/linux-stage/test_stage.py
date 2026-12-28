#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Real ELF relocation/capture and isolated staging filesystem checks."""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile
from stage_linux import ASSETS, BASELINE, WIPE, WIPE_SHA256

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("reference",type=Path)
parser.add_argument("binary",type=Path)
args=parser.parse_args()
root=args.reference.resolve(strict=True)
binary=args.binary.resolve(strict=True)
script=Path(__file__).resolve().with_name("stage_linux.py")
env=dict(os.environ,LIBGL_ALWAYS_SOFTWARE="1",LP_NUM_THREADS="2",GLYPHFALL_DUMP_GRIDS="",LC_ALL="C")
for var in ("DISPLAY","WAYLAND_DISPLAY","WAYLAND_SOCKET","GLYPHFALL_ROOT"):
    env.pop(var,None)


def hash_bytes(content):
    return hashlib.sha256(content).hexdigest()


def stage(dest, ref=root, exe=binary, *, ok=True):
    r=subprocess.run([sys.executable,script,"--reference",ref,"--binary",exe,"--dest",dest],
        capture_output=True,text=True)
    assert r.returncode==(0 if ok else 1),(r.returncode,r.stderr)
    return r


def verify(prefix):
    manifest=json.loads((prefix/"stage-manifest.json").read_bytes())
    assert manifest["resource_commit"]==BASELINE
    assert manifest["resource_overrides"]=={WIPE: WIPE_SHA256}
    files={f["path"]:f for f in manifest["files"]}
    assert sorted(files)==sorted(["bin/glyphfall",*ASSETS])
    assert sorted(p.relative_to(prefix).as_posix() for p in prefix.rglob("*") if p.is_file())==sorted([*files,"stage-manifest.json"])
    for rel,metadata in files.items():
        p=prefix/rel
        data=p.read_bytes()
        src=binary.read_bytes() if rel=="bin/glyphfall" else subprocess.check_output(
            ["git","-C",root,"cat-file","blob",f"{BASELINE}:{rel}"]
        )
        if rel == WIPE:
            assert hash_bytes(data)==WIPE_SHA256 and data!=src
        else:
            assert data==src,rel
        assert metadata["sha256"]==hash_bytes(data)
        assert p.stat().st_size==metadata["bytes"]
        assert stat.S_IMODE(p.stat().st_mode)==int(metadata["mode"],8)
        assert p.stat().st_mtime==manifest["resource_source_date_epoch"]
    return manifest


def run(exe,*argv,cwd,resources=None):
    this_env=env if resources is None else env|{"GLYPHFALL_ROOT":str(resources)}
    r=subprocess.run([exe,*argv],cwd=cwd,env=this_env,text=True,capture_output=True,timeout=60)
    assert r.returncode==0,(argv,r.returncode,r.stderr)
    assert r.stderr=="",r.stderr
    return r.stdout


with tempfile.TemporaryDirectory(prefix="glyphwall-linux-stage-proof-") as workspace:
    workspace=Path(workspace)
    stage_a=workspace/"first prefix";stage_b=workspace/"second prefix"
    stage(stage_a);stage(stage_b)
    manifest=verify(stage_a)
    assert verify(stage_b)==manifest
    assert (stage_a/"stage-manifest.json").read_bytes()==(stage_b/"stage-manifest.json").read_bytes()
    kept=(stage_a/"bin/glyphfall").read_bytes()
    assert "Refusing to replace" in stage(stage_a,ok=False).stderr
    assert (stage_a/"bin/glyphfall").read_bytes()==kept
    symlink=workspace/"existing symlink"
    symlink.symlink_to(workspace/"not-existing")
    assert "Refusing to replace" in stage(symlink,ok=False).stderr and symlink.is_symlink()
    bogus=workspace/"not-elf";bogus.write_text("not ELF",encoding="utf-8");bogus.chmod(0o755)
    bad=workspace/"bad stage"
    assert "ELF executable" in stage(bad,exe=bogus,ok=False).stderr and not bad.exists()
    missing_ref=workspace/"not a git repository";missing_ref.mkdir()
    bad=workspace/"no resources"
    assert "Pinned resources unavailable" in stage(bad,ref=missing_ref,ok=False).stderr and not bad.exists()

    # Move the whole prefix, and run from a working directory containing no
    # shaders. GLYPHFALL_ROOT is absent for the staged executable.
    moved=workspace/"relocated with spaces"
    stage_a.rename(moved)
    cwd=workspace/"empty cwd";cwd.mkdir()
    installed=moved/"bin"/"glyphfall"
    assert run(installed,"--version",cwd=cwd)=="glyphfall 1.0.3\n"
    assert run(installed,"--help",cwd=cwd)==run(binary,"--help",cwd=cwd)
    fixture=root/"examples/media/landscape.png"
    out_a=workspace/"reference output";out_b=workspace/"staged output"
    capture=("capture","--to",fixture,"--size","96x64","--times","0,0.35","--transition","none")
    a=json.loads(run(binary,*capture,"--dir",out_a,cwd=cwd,resources=root))
    b=json.loads(run(installed,*capture,"--dir",out_b,cwd=cwd))
    keys=("backend","gpu","gl","samples","png")
    assert {k:a[k] for k in keys}=={k:b[k] for k in keys}
    assert b["samples"]==2
    identical=[]
    for path in sorted(out_a.iterdir()):
        if path.suffix in (".png",".grid"):
            assert path.read_bytes()==(out_b/path.name).read_bytes(),path.name
            identical.append(path.name)
    assert len(identical)==4,identical
    with (out_a/"frames.csv").open() as f:
        rows_a=[row[:7] for row in csv.reader(f)]
    with (out_b/"frames.csv").open() as f:
        rows_b=[row[:7] for row in csv.reader(f)]
    assert rows_a==rows_b and len(rows_b)==3
    print("17 staged payload files verified against the input ELF and pinned assets including the wipe override; manifests reproduced.")
    print("Existing destination and dangling symlink, invalid ELF and missing pinned repository correctly refused.")
    print(f"Relocated bin/glyphfall: version/help, automatic original-resource lookup, 2 identical PNGs + 2 identical grids, 2 deterministic CSV rows ({b['gpu']}).")
