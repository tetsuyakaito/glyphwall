#!/usr/bin/env python3
import hashlib, os, pathlib, struct, subprocess as sp, sys, tempfile
ROOT=pathlib.Path(__file__).resolve().parents[1]
ref=pathlib.Path(sys.argv[1]).resolve()
test_target=pathlib.Path(sys.argv[2]).resolve()
pin='0f116dcf5f874911bbeea8f7b94891472deda453'
src=sp.check_output(['git','-C',ref,'show',f'{pin}:media/media.cpp'])
assert hashlib.sha256(src).hexdigest()=='14ad86008240167b0465ea8627c356d110ac9a549e6d884eb226b85e169a3f14'
sp.run(['cargo','build','--offline','--release','--example','probe','--target-dir',test_target],cwd=ROOT,check=True)
candidate=test_target/'release/examples/probe'
def both(cmd,args,cwd):
    return sp.check_output([cmd,*args],cwd=cwd,stderr=sp.DEVNULL,timeout=45)
def make(working):
    def ff(*argv):
        sp.run(['ffmpeg','-v','error',*argv],cwd=working,check=True)
    sp.run([sys.executable,'-c',"""
from PIL import Image
im=Image.new('RGBA',(71,51),(199,29,43,80))
im.save('alpha.png')
im.save('alpha.webp',lossless=True)
im.convert('RGB').save('flat.jpg',quality=95)
exif=Image.Exif()
exif[274]=6
im.convert('RGB').save('exif.jpg',quality=95,exif=exif)
"""],cwd=working,check=True)
    ff('-f','lavfi','-i','testsrc2=s=70x50:r=10:d=1','-f','lavfi','-i','sine=duration=1.5',
       '-vf',r'setpts=if(lt(N\,3)\,N\,N+2)+5,setsar=2','-fps_mode','vfr','-c:v','libx264','-colorspace','bt709','variable frames.mp4')
    ff('-display_rotation','90','-i','variable frames.mp4','-c','copy','rotated.mp4')
    ff('-i','variable frames.mp4','-map','0:a','-c','copy','audio.mp4')
    for range_name in ['pc','tv']:
        ff('-f','lavfi','-i','nullsrc=s=70x50:r=8:d=1,geq=98:85:178',
           '-c:v','libx264','-qp','0','-color_range',range_name,'-colorspace','bt709',range_name+'.mp4')
    ff('-f','lavfi','-i','testsrc2=s=70x50:r=30:d=2','-c:v','libvpx-vp9','video.webm')
    ff('-f','lavfi','-i','testsrc=s=79x53:r=10:d=2','-c:v','ffv1','-threads','1','video.mkv')
    (working/'broken.png').write_bytes((working/'alpha.png').read_bytes()[:30])
    (working/'playlist.m3u8').write_text('#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:1,\nrotated.mp4\n#EXT-X-ENDLIST\n')
with tempfile.TemporaryDirectory() as temp:
    w=pathlib.Path(temp)
    (w/'media.cpp').write_bytes(src)
    command=['g++','-std=c++20','-O2','-ffp-contract=off','-pthread','-I',ref/'include']
    if key:=os.getenv('GLYPHFALL_FFMPEG_INCLUDE'): command+=['-I',key]
    if key:=os.getenv('GLYPHFALL_FFMPEG_LIBDIR'): command+=['-L',key]
    command+=['-include',ROOT/'tests/swscale7_compat.hpp',w/'media.cpp',ROOT/'tests/oracle.cpp',
              '-lavformat','-lavcodec','-lavutil','-lswscale','-o',w/'oracle']
    sp.run(command,check=True)
    make(w)
    times=['-1','0','.002','.04','.09','.1','.12','.199999989','.199999991','.2','.23','.49','.49999999','.5','1','1.19999','1.2','1.3','2.39999','2.4','2.99999','3','6','6.5','864.5']
    valid=[str(ref/'examples/media'/i) for i in ['landscape.png','motion.mp4','scarlet.png']]
    valid+=['alpha.png','alpha.webp','flat.jpg','exif.jpg','variable frames.mp4','rotated.mp4','pc.mp4','tv.mp4','video.webm','video.mkv']
    payload=hashlib.sha256()
    pixels=0
    for file in valid:
        expect=both(w/'oracle',[file,*times],w)
        actual=both(candidate,[file,*times],w)
        assert not expect.startswith(b'error:'),(file,expect)
        assert expect==actual,(file,hashlib.sha256(expect).hexdigest(),hashlib.sha256(actual).hexdigest(),
            next((j for j,(a,b) in enumerate(zip(expect,actual)) if a!=b),None))
        payload.update(actual)
        at=9
        for _ in times:
            width,height=struct.unpack_from('=ii',actual,at+1)
            pixels+=width*height
            at+=33+4*width*height
        assert at==len(actual)
        print(f'{pathlib.Path(file).name}: {len(times)} frames ({len(actual):,} bytes exact)')
    rejects=['broken.png','playlist.m3u8','audio.mp4','missing','.','/dev/null','https://invalid/clip']
    for bad in rejects:
        expect=both(w/'oracle',[bad],w)
        actual=both(candidate,[bad],w)
        assert expect.startswith(b'error:') and expect==actual,(bad,expect,actual)
    print(f'{len(valid)*len(times)} exact native RGBA frames, {pixels:,} pixels; {len(rejects)} equal rejects.')
    print('All dimensions, SAR / PTS / duration / FPS bits, held-frame identity and raw RGBA bytes match.')
    print('Output SHA256:',payload.hexdigest())
