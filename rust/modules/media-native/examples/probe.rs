use std::{io::{self,Write},path::Path,sync::Arc};
fn main(){
    let mut args=std::env::args().skip(1);
    let path=args.next().expect("path");
    match glyphfall_media_native::open(Path::new(&path)){
        Err(e)=>println!("error: {e}"),
        Ok(mut d)=>{
            let mut out=io::BufWriter::new(io::stdout().lock());
            out.write_all(&[u8::from(d.still())]).unwrap();
            out.write_all(&d.fps().to_ne_bytes()).unwrap();
            let mut previous=None;
            for at in args{
                let p=d.at(at.parse().unwrap()).unwrap();
                let hold=u8::from(previous.as_ref().is_some_and(|r| Arc::ptr_eq(r,&p)));
                out.write_all(&[hold]).unwrap();
                out.write_all(&(p.pixels.width as i32).to_ne_bytes()).unwrap();
                out.write_all(&(p.pixels.height as i32).to_ne_bytes()).unwrap();
                for x in [p.pixels.sar,p.pts,p.duration]{out.write_all(&x.to_ne_bytes()).unwrap();}
                out.write_all(&p.pixels.rgba).unwrap();
                previous=Some(p);
            }
        }
    }
}
