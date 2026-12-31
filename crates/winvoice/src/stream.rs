//! Plays a voice while it is still being spoken (a private call in the squad): pieces of sound come in,
//! a little is kept back so that a late one leaves no gap, and it goes on where it stopped.

use std::collections::VecDeque;

/// Kept back at the start, and again after a gap.
const AHEAD_S: f32 = 0.3;
/// Older sound than this is dropped: whoever listens must not fall behind.
const MOST_S: f32 = 2.0;

/// What waits to be heard, one channel.
struct Queue {
    rate: u32,
    wait: VecDeque<f32>,
    pos: f64,
    playing: bool,
}

impl Queue {
    fn put(&mut self, sound: &[f32], last: bool) {
        self.wait.extend(sound);
        let most = (self.rate as f32 * MOST_S) as usize;
        if self.wait.len() > most {
            self.wait.drain(..self.wait.len() - most / 2);
        }
        if last || self.wait.len() as f32 >= self.rate as f32 * AHEAD_S {
            self.playing = true;
        }
    }

    /// The next sample for a device that runs at `out`.
    fn next(&mut self, out: u32) -> f32 {
        if !self.playing {
            return 0.0;
        }
        let (Some(a), b) = (self.wait.front().copied(), self.wait.get(1).copied()) else {
            self.playing = false;
            return 0.0;
        };
        let y = a + (b.unwrap_or(0.0) - a) * self.pos as f32;
        self.pos += self.rate as f64 / out as f64;
        while self.pos >= 1.0 {
            self.pos -= 1.0;
            self.wait.pop_front();
        }
        y
    }
}

#[cfg(any(windows, target_os = "linux"))]
mod out {
    use super::Queue;
    use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    /// The default sound output, open for as long as this is kept.
    pub struct Player {
        queue: Arc<Mutex<Queue>>,
        lost: Arc<AtomicBool>,
        runs: Arc<AtomicBool>,
        _stream: cpal::Stream,
    }

    impl Player {
        pub fn open(rate: u32) -> Result<Self, String> {
            let e = |e: cpal::Error| format!("Sound output: {e}");
            let dev = cpal::default_host().default_output_device().ok_or("No sound output found.")?;
            let cfg = dev.default_output_config().map_err(e)?;
            let (out, n) = (cfg.sample_rate(), cfg.channels().max(1) as usize);
            let queue = Arc::new(Mutex::new(Queue { rate, wait: Default::default(), pos: 0.0, playing: false }));
            let lost = Arc::new(AtomicBool::new(false));
            let gone = lost.clone();
            let on_err = move |e: cpal::Error| {
                eprintln!("[call] {e}");
                if !crate::mic::goes_on(e.kind()) {
                    gone.store(true, Ordering::Relaxed);
                }
            };
            let q = queue.clone();
            let runs = Arc::new(AtomicBool::new(false));
            let started = runs.clone();
            macro_rules! stream {
                ($t:ty, $f:expr) => {
                    dev.build_output_stream(cfg.clone().into(), move |d: &mut [$t], _: &_| {
                        started.store(true, Ordering::Relaxed);
                        let mut q = q.lock().unwrap();
                        for frame in d.chunks_mut(n) {
                            frame.fill($f(q.next(out)));
                        }
                    }, on_err, None)
                };
            }
            let stream = match cfg.sample_format() {
                cpal::SampleFormat::F32 => stream!(f32, |v: f32| v),
                cpal::SampleFormat::I16 => stream!(i16, |v: f32| (v * 32767.0) as i16),
                cpal::SampleFormat::I32 => stream!(i32, |v: f32| (v as f64 * 2147483647.0) as i32),
                f => return Err(format!("Sound output format {f:?} isn't supported.")),
            }
            .map_err(e)?;
            stream.play().map_err(e)?;
            Ok(Self { queue, lost, runs, _stream: stream })
        }

        /// `last`: nothing more comes for now, so what is kept back plays too.
        pub fn put(&self, sound: &[f32], last: bool) {
            self.queue.lock().unwrap().put(sound, last);
        }

        /// The device has asked for sound at least once.
        pub fn runs(&self) -> bool {
            self.runs.load(Ordering::Relaxed)
        }

        /// The headset was unplugged, or something like that.
        pub fn lost(&self) -> bool {
            self.lost.load(Ordering::Relaxed)
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod out {
    pub struct Player;
    impl Player {
        pub fn open(_: u32) -> Result<Self, String> {
            Err("Not on this system.".into())
        }
        pub fn put(&self, _: &[f32], _: bool) {}
        pub fn runs(&self) -> bool {
            false
        }
        pub fn lost(&self) -> bool {
            false
        }
    }
}

pub use out::Player;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_piece_leaves_no_crackle() {
        let mut q = Queue { rate: 16_000, wait: Default::default(), pos: 0.0, playing: false };
        let mut heard = |q: &mut Queue, ms: usize| (0..48 * ms).filter(|_| q.next(48_000) != 0.0).count() / 48;
        q.put(&vec![0.5; 3200], false);
        // Too little to start with.
        assert_eq!(heard(&mut q, 100), 0);
        q.put(&vec![0.5; 3200], false);
        assert_eq!(heard(&mut q, 100), 100);
        // The rest, and then silence until there is enough again.
        assert!((299..=301).contains(&heard(&mut q, 1000)));
        q.put(&vec![0.5; 3200], false);
        assert_eq!(heard(&mut q, 100), 0);
        // The end of the sentence is never kept back.
        q.put(&vec![0.5; 800], true);
        assert!((249..=251).contains(&heard(&mut q, 1000)));
        // Behind: the newest counts.
        for _ in 0..30 {
            q.put(&vec![0.5; 3200], false);
        }
        assert!(q.wait.len() <= 32_000);
    }
}
