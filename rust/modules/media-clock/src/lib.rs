// SPDX-License-Identifier: GPL-3.0-or-later
use std::{
    collections::VecDeque,
    sync::{atomic::{AtomicBool, Ordering}, Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
};

const EPSILON: f64 = 1e-8;
// At 1080p two extra RGBA pictures alone cost 16.6 MB. Keep the
// displayed picture and one decoded successor, as for 4K streams.
const PAIR_ONLY_BYTES: usize = 1920 * 1080 * 4;

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameTime {
    pub best_effort_timestamp: Option<i64>,
    /// Value in stream timebase ticks.
    pub duration: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct StreamTiming {
    pub tick: f64,
    pub guessed_rate: Option<f64>,
    pub duration: Option<i64>,
    pub start_time: Option<i64>,
}

/// A native decoder adapter. Frames should own references until dropped.
/// `read_frame` distinguishes clean decoder EOF from error and drains delayed frames.
/// `rewind` seeks to the supplied stream tick with backward seek and clears decoder/drain state.
/// `convert` is called for the selected frame only.
pub trait FrameSource {
    type Raw;
    type Pixels: Send + Sync + 'static;
    fn timing(&self) -> StreamTiming;
    fn timing_of(&self, frame: &Self::Raw) -> FrameTime;
    fn read_frame(&mut self) -> Result<Option<Self::Raw>, String>;
    fn rewind(&mut self, timestamp: i64) -> Result<(), String>;
    fn convert(&mut self, frame: &Self::Raw) -> Result<(Self::Pixels, usize), String>;
}

#[derive(Debug)]
pub struct Picture<P> {
    pub pixels: P,
    pub rgba_bytes: usize,
    pub pts: f64,
    pub duration: f64,
}

struct Sample<P> {
    picture: Arc<Picture<P>>,
    begin: f64,
    end: f64,
}

struct Source<S: FrameSource> {
    backend: S,
    current: S::Raw,
    pending: Option<S::Raw>,
    timing: StreamTiming,
    origin: Option<i64>,
    still: bool,
    rate: f64,
    base: f64,
    pts: f64,
    next: f64,
}

impl<S: FrameSource> Source<S> {
    fn new(mut backend: S) -> Result<Self, String> {
        let timing = backend.timing();
        if !(timing.tick.is_finite() && timing.tick > 0.) {
            return Err("Invalid media timebase".into());
        }
        let rate = timing.guessed_rate.filter(|x| x.is_finite() && *x > 0.).unwrap_or(30.);
        let current = backend.read_frame()?.ok_or("Media contains no readable frames")?;
        let origin = backend.timing_of(&current).best_effort_timestamp;
        let mut source = Self {
            backend, current, pending: None, timing, origin, still: false, rate,
            base: 0., pts: 0., next: 0.,
        };
        source.look_ahead()?;
        source.still = source.pending.is_none();
        if source.still {
            source.rate = 0.;
            source.next = f64::INFINITY;
        }
        Ok(source)
    }

    fn look_ahead(&mut self) -> Result<(), String> {
        let tick = self.timing.tick;
        let dur = self.backend.timing_of(&self.current).duration;
        let step = if dur > 0 { (dur as f64) * tick } else { 1. / self.rate };
        self.next = self.pts + step;
        self.pending = self.backend.read_frame()?;
        if let Some(pending) = self.pending.as_ref() {
            if let (Some(ts), Some(origin)) = (self.backend.timing_of(pending).best_effort_timestamp, self.origin) {
                let candidate = (ts as f64 - origin as f64) * tick;
                if candidate > self.pts {
                    self.next = candidate;
                }
            }
        } else if let Some(d) = self.timing.duration {
            let end = (d as f64) * tick;
            if end > self.pts && (end - self.next).abs() <= tick {
                self.next = end;
            }
        }
        Ok(())
    }

    fn advance(&mut self, target: f64) -> Result<(), String> {
        if let Some(next) = self.pending.take() {
            self.current = next;
            self.pts = self.next;
        } else {
            self.base += self.next * (((target - self.base + EPSILON) / self.next).floor().max(1.));
            self.backend.rewind(self.timing.start_time.unwrap_or(0))?;
            self.current = self.backend.read_frame()?.ok_or("No frame after rewind")?;
            self.pts = 0.;
        }
        self.look_ahead()
    }

    fn sample(&mut self, target: f64) -> Result<Sample<S::Pixels>, String> {
        while self.base + self.next <= target + EPSILON {
            self.advance(target)?;
        }
        let (pixels, rgba_bytes) = self.backend.convert(&self.current)?;
        Ok(Sample {
            picture: Arc::new(Picture {
                pixels, rgba_bytes, pts: self.pts,
                duration: if self.still { 0. } else { self.next - self.pts },
            }),
            begin: self.base + self.pts,
            end: self.base + self.next,
        })
    }
}

pub struct Decoder<S: FrameSource> {
    // A confirmed single frame has an infinite hold. Its converted pixels own
    // their storage; the codec, scaler, input and raw frame can go away.
    video: Option<Source<S>>,
    current: Sample<S::Pixels>,
}

impl<S: FrameSource> Decoder<S> {
    pub fn new(backend: S) -> Result<Self, String> {
        let mut source = Source::new(backend)?;
        let current = source.sample(0.)?;
        let video = if source.still { None } else { Some(source) };
        Ok(Self { video, current })
    }
    pub fn still(&self) -> bool { self.video.is_none() }
    pub fn fps(&self) -> f64 { self.video.as_ref().map_or(0., |source| source.rate) }
    pub fn at(&mut self, time: f64) -> Result<Arc<Picture<S::Pixels>>, String> {
        if !time.is_finite() {
            return Err("Invalid media time".into());
        }
        if let Some(source) = &mut self.video {
            if time + EPSILON >= self.current.end {
                self.current = source.sample(time)?;
            }
        }
        Ok(self.current.picture.clone())
    }
}

struct Queue<P> {
    frames: VecDeque<Sample<P>>,
    rate: f64,
    image: bool,
    target: f64,
    error: String,
}

fn cpp_max(a: f64, b: f64) -> f64 { if a < b { b } else { a } }

impl<P> Queue<P> {
    fn new(target: f64) -> Self {
        Self { frames: VecDeque::new(), rate: 0., image: false, target, error: String::new() }
    }
    fn capacity(&self) -> usize {
        if self.frames.back().expect("nonempty worker queue").picture.rgba_bytes >= PAIR_ONLY_BYTES {
            2
        } else {
            4
        }
    }
    fn poll(&mut self, time: f64) -> Option<Arc<Picture<P>>> {
        self.frames.front()?;
        if time.is_finite() {
            self.target = cpp_max(self.target, time);
        }
        while self.frames.get(1).is_some_and(|f| f.begin <= self.target + EPSILON) {
            self.frames.pop_front();
        }
        self.frames.front().map(|f| Arc::clone(&f.picture))
    }
    fn next_time(&self) -> f64 {
        cpp_max(self.target, self.frames.back().expect("nonempty worker queue").end)
    }
}

pub struct Stream<P> {
    state: Arc<(Mutex<Queue<P>>, Condvar)>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl<P: Send + Sync + 'static> Stream<P> {
    /// The factory opens the native decoder on the worker. It should use `stop`
    /// in read and I/O interrupt callbacks, so a blocking read does not stall Drop.
    pub fn new<S, F>(display_name: String, start: f64, open: F) -> std::io::Result<Self>
    where
        S: FrameSource<Pixels = P>,
        F: FnOnce(Arc<AtomicBool>) -> Result<S, String> + Send + 'static,
    {
        if !start.is_finite() {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "Invalid media time"));
        }
        let state = Arc::new((Mutex::new(Queue::new(start)), Condvar::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let q = Arc::clone(&state);
        let quit = Arc::clone(&stop);
        let worker = thread::Builder::new().name("glyphfall-media".into()).spawn(move || {
            let (lock, changed) = &*q;
            let run = || -> Result<(), String> {
                let mut src = Source::new(open(Arc::clone(&quit))?)?;
                let mut time = start;
                while !quit.load(Ordering::SeqCst) {
                    let sample = src.sample(time)?;
                    let mut queue = lock.lock().unwrap();
                    if quit.load(Ordering::SeqCst) { return Ok(()); }
                    queue.rate = src.rate;
                    queue.image = src.still;
                    queue.frames.push_back(sample);
                    if queue.image { return Ok(()); }
                    let cap = queue.capacity();
                    queue = changed.wait_while(queue, |q| {
                        !quit.load(Ordering::SeqCst) && q.frames.len() >= cap
                    }).unwrap();
                    time = queue.next_time();
                }
                Ok(())
            };
            if let Err(error) = run() {
                lock.lock().unwrap().error = format!("{display_name}: {error}");
            }
        })?;
        Ok(Self { state, stop, worker: Some(worker) })
    }

    pub fn at(&self, time: f64) -> Option<Arc<Picture<P>>> {
        let mut q = self.state.0.lock().unwrap();
        let frame = q.poll(time)?;
        self.state.1.notify_one();
        Some(frame)
    }
    pub fn still(&self) -> bool { self.state.0.lock().unwrap().image }
    pub fn fps(&self) -> f64 { self.state.0.lock().unwrap().rate }
    pub fn error(&self) -> String { self.state.0.lock().unwrap().error.clone() }
}

impl<P> Drop for Stream<P> {
    fn drop(&mut self) {
        {
            let _q = self.state.0.lock().unwrap();
            self.stop.store(true, Ordering::SeqCst);
        }
        self.state.1.notify_one();
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

#[cfg(any(test, feature = "oracle-probe"))]
pub mod test_adapter {
    use super::*;
    use std::sync::atomic::{AtomicI64, AtomicUsize};

    #[derive(Default)]
    pub struct Counters {
        pub conversions: AtomicUsize,
        pub reads: AtomicUsize,
        pub seeks: AtomicUsize,
        pub last_seek: AtomicI64,
    }
    pub struct Fixture {
        pub timing: StreamTiming,
        pub frames: Vec<FrameTime>,
        pub counts: Arc<Counters>,
        pub pos: usize,
        pub rgba_bytes: usize,
    }
    impl FrameSource for Fixture {
        type Raw = usize;
        type Pixels = usize;
        fn timing(&self) -> StreamTiming { self.timing }
        fn timing_of(&self, frame: &Self::Raw) -> FrameTime { self.frames[*frame] }
        fn read_frame(&mut self) -> Result<Option<Self::Raw>, String> {
            self.counts.reads.fetch_add(1, Ordering::SeqCst);
            if self.pos == self.frames.len() {return Ok(None)}
            let old=self.pos;self.pos+=1;Ok(Some(old))
        }
        fn rewind(&mut self,time:i64) -> Result<(),String> {
            self.counts.seeks.fetch_add(1, Ordering::SeqCst);
            self.counts.last_seek.store(time, Ordering::SeqCst);
            self.pos=0;Ok(())
        }
        fn convert(&mut self, frame:&Self::Raw) -> Result<(Self::Pixels,usize),String> {
            self.counts.conversions.fetch_add(1, Ordering::SeqCst);
            Ok((*frame,self.rgba_bytes))
        }
    }
    pub fn queue_probe(target:f64, frames:&[(i32,f64,f64)], times:&[f64])->String {
        use std::fmt::Write;
        let mut queue=Queue::new(target);
        for &(id,begin,end) in frames{
            queue.frames.push_back(Sample{picture:Arc::new(Picture{pixels:id,rgba_bytes:0,pts:0.,duration:0.}),begin,end});
        }
        let mut result=String::new();
        for &time in times{
            let id=queue.poll(time).map_or(-1,|p|p.pixels);
            let next=if queue.frames.is_empty() {0} else {queue.next_time().to_bits()};
            writeln!(&mut result,"{} {} {} {}",id,queue.target.to_bits(),queue.frames.len(),next).unwrap();
        }
        result
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    use std::{sync::mpsc, time::{Duration, Instant}};
    use test_adapter::{Fixture,Counters};

    fn delayed_condition(mut predicate: impl FnMut()->bool) {
        let deadline=Instant::now()+Duration::from_secs(3);
        while !predicate() {
            assert!(Instant::now()<deadline, "media worker deadline");
            thread::sleep(Duration::from_millis(1));
        }
    }
    fn fixture(n:usize, bytes:usize, stats:Arc<Counters>)->Fixture {
        Fixture {
            timing:StreamTiming{tick:0.1f64,guessed_rate:Some(10.),duration:Some(n as i64),start_time:Some(13)},
            frames:(0..n).map(|i|FrameTime{duration:1,best_effort_timestamp:Some(i as i64+13)}).collect(),
            counts:stats,pos:0,rgba_bytes:bytes
        }
    }

    #[test]
    fn sync_decoder_lifetime_and_holds() {
        // The fake backend owns the only extra reference to 'counts'; this
        // checks destruction of the source, not process-global heap behavior.
        let counts = Arc::new(Counters::default());
        let mut still = Decoder::new(fixture(1, 4, counts.clone())).unwrap();
        assert_eq!(Arc::strong_count(&counts), 1, "still source retained");
        assert!(still.still());
        assert_eq!(still.fps(), 0.);
        let held = still.at(0.).unwrap();
        for t in [-f64::MAX, -1., 0., 0.1, 60., f64::MAX] {
            assert!(Arc::ptr_eq(&held, &still.at(t).unwrap()));
        }
        for t in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(still.at(t).unwrap_err(), "Invalid media time");
        }
        assert_eq!(counts.reads.load(Ordering::SeqCst), 2);
        assert_eq!(counts.conversions.load(Ordering::SeqCst), 1);
        assert_eq!(counts.seeks.load(Ordering::SeqCst), 0);
        drop(still);
        assert_eq!((held.pixels, held.pts, held.duration), (0, 0., 0.));

        let mut video = Decoder::new(fixture(2, 4, counts.clone())).unwrap();
        assert_eq!(Arc::strong_count(&counts), 2, "video source released early");
        assert!(!video.still());
        assert_eq!(video.fps(), 10.);
        assert_eq!(video.at(0.1).unwrap().pixels, 1);
        assert_eq!(video.at(0.2).unwrap().pixels, 0);
        assert_eq!(counts.seeks.load(Ordering::SeqCst), 1);
        drop(video);
        assert_eq!(Arc::strong_count(&counts), 1);
    }

    #[test]
    fn queue_ready_hold_and_recover_stall() {
        let stats=Arc::new(Counters::default());
        let worker_stats=Arc::clone(&stats);
        let (ready_tx,ready_rx)=mpsc::sync_channel(0);
        let stream=Stream::new("mock.mp4".into(),0.,move |_|{
            ready_rx.recv().unwrap();
            Ok(fixture(25,1024,worker_stats))
        }).unwrap();
        assert!(stream.at(120.).is_none());
        assert_eq!(stream.fps(),0.);
        ready_tx.send(()).unwrap();
        delayed_condition(||stream.at(0.).is_some());
        let first=stream.at(0.).unwrap();
        assert_eq!(first.pixels,0);
        assert_eq!(stream.fps(),10.);
        assert!(!stream.still());
        assert!(Arc::ptr_eq(&first,&stream.at(f64::NAN).unwrap()));
        assert!(Arc::ptr_eq(&first,&stream.at(0.05).unwrap()));
        delayed_condition(||stats.conversions.load(Ordering::SeqCst)==4);
        assert_eq!(stats.conversions.load(Ordering::SeqCst),4);
        delayed_condition(||stream.at(52.25).unwrap().pixels==22);
        assert!(stats.seeks.load(Ordering::SeqCst)>0);
        assert_eq!(stats.last_seek.load(Ordering::SeqCst),13);
        assert_eq!(first.pixels,0);
    }

    #[test]
    fn hd_prefetch_holds_one_future_frame() {
        for (bytes, limit) in [(960 * 540 * 4, 4), (1920 * 1080 * 4, 2), (3840 * 2160 * 4, 2)] {
            let mut queue = Queue::new(0.);
            queue.frames.push_back(Sample {
                picture: Arc::new(Picture { pixels: (), rgba_bytes: bytes, pts: 0., duration: 0.04 }),
                begin: 0., end: 0.04,
            });
            assert_eq!(queue.capacity(), limit);
        }
    }

    #[test]
    fn high_resolution_caps_queue_at_two() {
        let stats=Arc::new(Counters::default());
        let w=Arc::clone(&stats);
        let stream=Stream::new("4k.mp4".into(),0.,move |_|Ok(fixture(8,PAIR_ONLY_BYTES,w))).unwrap();
        delayed_condition(||stream.state.0.lock().unwrap().frames.len()==2);
        assert_eq!(stats.conversions.load(Ordering::SeqCst),2);
        assert_eq!(stream.state.0.lock().unwrap().capacity(),2);
        delayed_condition(||stream.at(0.1).is_some_and(|p|p.pixels==1));
        delayed_condition(||stats.conversions.load(Ordering::SeqCst)==3);
    }

    #[test]
    fn worker_bounds_frames_across_loops_and_joins_on_switch() {
        // Count native frame references separately from the RGBA queue.
        struct Tracked(Fixture, Arc<()>);
        impl FrameSource for Tracked {
            type Raw = (usize, Arc<()>);
            type Pixels = usize;
            fn timing(&self) -> StreamTiming { self.0.timing() }
            fn timing_of(&self, f: &Self::Raw) -> FrameTime { self.0.timing_of(&f.0) }
            fn read_frame(&mut self) -> Result<Option<Self::Raw>, String> {
                Ok(self.0.read_frame()?.map(|n| (n, self.1.clone())))
            }
            fn rewind(&mut self, t: i64) -> Result<(), String> { self.0.rewind(t) }
            fn convert(&mut self, f: &Self::Raw) -> Result<(usize, usize), String> {
                self.0.convert(&f.0)
            }
        }
        let live = Arc::new(());
        for bytes in [PAIR_ONLY_BYTES, 960 * 540 * 4].repeat(4) {
            let raw = live.clone();
            let stream = Stream::new("switch".into(), 0., move |_| {
                Ok(Tracked(fixture(5, bytes, Arc::default()), raw))
            }).unwrap();
            let limit = if bytes == PAIR_ONLY_BYTES { 2 } else { 4 };
            for i in 0..65 {
                let time = f64::from(i) / 10.;
                delayed_condition(|| stream.at(time).is_some_and(|p| p.pixels == i as usize % 5));
                delayed_condition(|| stream.state.0.lock().unwrap().frames.len() == limit);
                let q = stream.state.0.lock().unwrap();
                let pending = usize::from(q.frames.back().unwrap().picture.pixels != 4);
                drop(q);
                // Test + source + at most the current frame and lookahead.
                assert!(Arc::strong_count(&live) <= 3 + pending);
            }
            let last = Arc::downgrade(&stream.at(6.4).unwrap());
            drop(stream);
            assert!(last.upgrade().is_none());
            assert_eq!(Arc::strong_count(&live), 1);
        }
    }

    #[test]
    fn still_and_failed_open() {
        let stats=Arc::new(Counters::default());
        let stream=Stream::new("still.png".into(),20.,move |_|Ok(fixture(1,4,stats))).unwrap();
        delayed_condition(||stream.at(20.).is_some());
        let frame=stream.at(20.).unwrap();
        assert_eq!(frame.duration,0.);
        assert!(Arc::ptr_eq(&frame,&stream.at(900.).unwrap()));
        assert!(stream.still());
        let bad=Stream::new::<Fixture,_>("missing.mp4".into(),0.,move |_|Err("Open media".into())).unwrap();
        delayed_condition(||!bad.error().is_empty());
        assert_eq!(bad.error(),"missing.mp4: Open media");
        assert!(bad.at(1.).is_none());
    }

    #[test]
    fn drop_cancels_and_joins_opening_worker() {
        assert_eq!(Stream::new::<Fixture,_>("bad".into(),f64::INFINITY,move |_|panic!()).err().unwrap().kind(),std::io::ErrorKind::InvalidInput);
        let (begin_tx,begin_rx)=mpsc::channel();
        let (end_tx,end_rx)=mpsc::channel();
        let stream=Stream::new::<Fixture,_>("blocked".into(),0.,move |quit|{
            begin_tx.send(()).unwrap();
            while !quit.load(Ordering::SeqCst){thread::sleep(Duration::from_millis(1));}
            end_tx.send(()).unwrap();
            Err("Playback stopped".into())
        }).unwrap();
        begin_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        drop(stream);
        end_rx.try_recv().unwrap();
    }
}
