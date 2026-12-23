#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
from pathlib import Path
from PIL import Image
from tempfile import TemporaryDirectory
import subprocess
import sys

probe,ref=map(Path,sys.argv[1:])
with TemporaryDirectory() as d:
    root=Path(d)
    def picture(name,w,h,mode):
        p=root/name
        a=Image.new(mode,(w,h))
        a.putdata([((11*x+19*y)%256,(13*x+53*y)%256,(29*x+31*y)%256,*([17+(13*x+37*y)%225] if mode=="RGBA" else [])) for y in range(h) for x in range(w)])
        a.save(p)
        return p
    alpha=picture("透明 ‘ alpha #.png",47,93,"RGBA")
    opaque=picture("wide - 石.webp",158,37,"RGB")
    portrait=picture("portrait.jpg",25,77,"RGB")
    rotated=root/"rotated.mp4"
    sar=root/"wide-sar.mp4"
    non_sar=root/"tall-sar.mp4"
    def ff(*args):
        subprocess.run(["ffmpeg","-hide_banner","-loglevel","error","-nostdin","-y",*args],check=True)
    for target,scale in [(sar,"7/3"),(non_sar,"2/7")]:
        ff("-f","lavfi","-i",f"testsrc2=size=80x46:rate=20,setsar={scale}",
           "-t","0.15","-vcodec","libx264","-pix_fmt","yuv420p","-threads","1",str(target))
    ff("-display_rotation:v:0","90","-i",str(sar),"-c","copy",str(rotated))
    # Assert metadata exists independently, not just by fixture filename.
    def ffprobe(path,key):
        return subprocess.check_output(["ffprobe","-v","error","-select_streams","v:0",
             "-show_entries",key,"-of","default=noprint_wrappers=1",str(path)],text=True)
    assert "7:3" in ffprobe(sar,"stream=sample_aspect_ratio")
    assert "2:7" in ffprobe(non_sar,"stream=sample_aspect_ratio")
    assert "rotation=90" in ffprobe(rotated,"stream_side_data=rotation")
    bad=root/"other.png"; bad.write_bytes(b"not a picture")
    short=root/"short.jpg"; short.write_bytes(portrait.read_bytes()[:16])
    empty=root/"empty.mp4"; empty.touch()
    alias=root/"link.PNG"; alias.symlink_to(alpha)
    fixtures=[ref/"examples/media"/n for n in ("landscape.png","scarlet.png","motion.mp4")]
    subprocess.run([probe,*fixtures,alpha,opaque,portrait,sar,non_sar,rotated,alias,
                    bad,short,empty,root/"missing.png"],check=True)
