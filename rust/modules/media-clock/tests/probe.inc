use std::{io::{self,Read},fmt::Write,sync::{Arc,atomic::Ordering}};
use glyphfall_media_clock::{Decoder,FrameTime,StreamTiming,test_adapter::{Counters,Fixture,queue_probe}};
fn main(){
    let mut data=String::new();
    io::stdin().read_to_string(&mut data).unwrap();
    let mut words=data.split_whitespace();
    macro_rules! p{()=>{words.next().unwrap().parse().unwrap()}}
    let mut out=String::new();
    while let Some(kind)=words.next(){
        if kind=="clock"{
            let tick=p!();let duration=p!();let start=p!();let rate:f64=p!();let count:usize=p!();let queries:usize=p!();
            let optional=|v:i64| if v==i64::MIN{None}else{Some(v)};
            let frames=(0..count).map(|_|FrameTime{best_effort_timestamp:optional(p!()),duration:p!()}).collect();
            let stats=Arc::new(Counters::default());
            stats.last_seek.store(i64::MIN,Ordering::SeqCst);
            let mut d=Decoder::new(Fixture{timing:StreamTiming{tick,duration:optional(duration),start_time:optional(start),guessed_rate:(rate>0.).then_some(rate)},
              frames,counts:Arc::clone(&stats),pos:0,rgba_bytes:128}).unwrap();
            let mut last=None;
            for _ in 0..queries{
                match d.at(p!()){
                    Ok(cur)=>{
                        writeln!(&mut out,"{} {} {} {} {} {} {} {} {} {}",cur.pixels,cur.pts.to_bits(),
                            cur.duration.to_bits(),d.fps().to_bits(),u8::from(d.still()),
                            u8::from(last.as_ref().is_some_and(|v|Arc::ptr_eq(v,&cur))),
                            stats.conversions.load(Ordering::SeqCst),stats.seeks.load(Ordering::SeqCst),
                            stats.last_seek.load(Ordering::SeqCst),stats.reads.load(Ordering::SeqCst)).unwrap();
                        last=Some(cur);
                    }
                    Err(_)=>out.push_str("invalid\n"),
                }
            }
        }else{
            let target=p!();
            let count:usize=p!();
            let ops:usize=p!();
            let frames=(0..count).map(|_|(p!(),p!(),p!())).collect::<Vec<_>>();
            let times=(0..ops).map(|_|p!()).collect::<Vec<_>>();
            out.push_str(&queue_probe(target,&frames,&times));
        }
    }
    print!("{out}");
}
