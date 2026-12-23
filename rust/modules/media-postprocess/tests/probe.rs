use glyphfall_media_postprocess::Frame;
use std::io::{self, BufRead, Write};
fn main() {
    let raw=std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let stdout=io::stdout();let mut output=io::BufWriter::new(stdout.lock());
    for line in io::stdin().lock().lines(){
        let nums: Vec<i32>=line.unwrap().split_whitespace().map(|s|s.parse().unwrap()).collect();
        let (w,h,a,fs,cs,source,n,d)=(nums[0] as usize,nums[1] as usize,nums[2],nums[3],nums[4],nums[5],nums[6],nums[7]);
        let matrix = |start: usize| {
            let mut v=vec![0u8;64];for (i,j) in [0usize,1,3,4].into_iter().enumerate(){
                v[4*j..4*j+4].copy_from_slice(&nums[start+i].to_ne_bytes());
            }
            v
        };
        let fm=matrix(8);let cm=matrix(12);
        let mut rgba=Vec::with_capacity(4*w*h);
        for i in 0..w*h {
            if source==1 {rgba.extend_from_slice(&raw[i*4..i*4+4]);}
            else {rgba.extend_from_slice(&[(i%256) as u8,255-(i%256) as u8,((i*47+11)%256) as u8,((i/256)%256) as u8]);}
        }
        let mut f=Frame{width:w,height:h,sar:n as f64/d as f64,rgba};
        let r=f.postprocess(a!=0,(fs>=0).then(|| &fm[..fs as usize]),(cs>=0).then(|| &cm[..cs as usize]));
        if r.is_err(){output.write_all(&[0]).unwrap();continue}
        output.write_all(&[1]).unwrap();output.write_all(&(f.width as i32).to_ne_bytes()).unwrap();output.write_all(&(f.height as i32).to_ne_bytes()).unwrap();
        output.write_all(&f.sar.to_ne_bytes()).unwrap();output.write_all(&f.rgba).unwrap();
    }
}
