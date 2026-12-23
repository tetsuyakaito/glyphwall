#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
from pathlib import Path
import json, math, os, random, struct, subprocess, sys, tempfile

rng = random.Random(20261223)
cases=[]
with tempfile.TemporaryDirectory() as tmp:
    root=Path(tmp)
    for i in range(12):
        page=root/f"folder-{i}"
        page.mkdir()
        for leaf in ['A.jpg','B.webp','.png','.hidden.PNG','--.WEBM','view.Mp4','view.mKv','..mkv','trailing.',
                     'comma\\slash.png','a # \'観%.PNG','雪.jpeg','pic.jpg.jpg','ignore.JPG.tmp','🎮.mkv']:
            (page/leaf).touch()
        for name in ['Summer # 夏','.private','SubDir','dir.PNG','subdir']:
            (page/name).mkdir()
            (page/name/'nested.png').touch()
        (page/'symlink.jpeg').symlink_to(page/'A.jpg')
        (page/'dangling.mp4').symlink_to(page/'no.mp4')
        (page/'directory.png').symlink_to(page/'SubDir',target_is_directory=True)
        (page/'symlink.txt').symlink_to(page/'B.webp')
        os.mkfifo(page/'fifo.png')
        # A real non-UTF8 POSIX stem must be decoded in Qt only after native ordering.
        os.close(os.open(os.fsencode(page)+b'/raw-\xff.png',os.O_CREAT|os.O_WRONLY,0o600))
        if i<6:
            for j in range(24):
                name=f"{rng.randrange(1000):04d}[{j}].{rng.choice(['jpg','txt','pNG','mkv','docx'])}"
                (page/name).touch()
        paths=(str(page),str(page)+"/",str(page)+"/./",str(root)+"//"+page.name+"///",
               str(page/'A.jpg'),str(page/'missing'),str(page/'SubDir'/'..'))
        for path in paths:
            for browse in (False,True):
                for cancel in (False,True):
                    cases.append(dict(op="scan",path=path,browse=browse,cancel=cancel))
    for _ in range(4500):
        rows=rng.randrange(0,600); dirs=rng.randrange(rows+1)
        first=rng.randrange(-100,800); last=rng.randrange(-100,800)
        cases.append(dict(op="thumb",v=[first,last,dirs,rows,rng.randrange(4)==0 and 1 or 0],
                          cached=rng.sample(range(rows),rng.randrange(rows+1))))
    # Filled cache and high scroll ensure the first-miss loop's actual visit trace matches.
    cases.extend(dict(op="thumb",v=[0,600,0,600,0],cached=list(range(n))) for n in range(65))
    for i in range(1300):
        w,h=rng.randrange(1,65536),rng.randrange(1,65536)
        sar=rng.choice([1,2,.5,16/9,9/16,0,math.inf,math.nan,1e-80,1e80,rng.random()*3])
        cases.append(dict(op="crop",size=[w,h],sar=int.from_bytes(struct.pack("<d",sar),"little")))
    payload="".join(json.dumps(x,ensure_ascii=False)+"\n" for x in cases)
    s=subprocess.run([sys.argv[1]],input=payload,encoding="utf-8",capture_output=True,check=True)
    results=s.stdout.rstrip("\n").split("\n")
    assert len(results)==len(cases)
    for i,(line,x) in enumerate(zip(results,cases)):
        a,b=json.loads(line)
        if a!=b:
            raise AssertionError((i,x,str(a)[:400],str(b)[:400]))
    from collections import Counter
    print("PASS: exact C++/Rust results by operation:",dict(Counter(x["op"] for x in cases)))
