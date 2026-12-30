//! What hosting a squad takes of this PC, apart from the rest of VerseLink. Four jobs are counted while they
//! run: the squad's line, the Discord bot, understanding what is said in the channel, and the station's voice.
//! The first two are timed as they work, so a busy PC makes them look a little bigger, never smaller. For the
//! last two, which use several cores, the whole program's processor time is compared before and after.

use serde_json::{json, Value};
use std::{
    cell::Cell,
    future::Future,
    pin::Pin,
    sync::{atomic::{AtomicU64, Ordering::Relaxed}, Mutex},
    task::{Context, Poll},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Job {
    /// Members' requests, the relay's line and its encryption.
    Squad,
    Bot,
    Listen,
    Speak,
}
const JOBS: [(Job, &str); 4] = [(Job::Squad, "squad"), (Job::Bot, "bot"), (Job::Listen, "listen"), (Job::Speak, "speak")];

const ZERO: AtomicU64 = AtomicU64::new(0);
/// Nanoseconds of processor time, how often, and MB that its model took when it was loaded.
static BUSY: [AtomicU64; 4] = [ZERO; 4];
static TIMES: [AtomicU64; 4] = [ZERO; 4];
static HELD: [AtomicU64; 4] = [ZERO; 4];
/// Loaded and not used yet: much of a model comes into memory only with its first use.
static FRESH: [std::sync::atomic::AtomicBool; 4] = [const { std::sync::atomic::AtomicBool::new(false) }; 4];
/// Bytes of members' requests and the answers.
static TRAFFIC: AtomicU64 = ZERO;
/// Since the session began, or the program.
static SINCE: Mutex<Option<Start>> = Mutex::new(None);

#[derive(Clone, Copy)]
struct Start {
    at: Instant,
    busy: [u64; 4],
    times: [u64; 4],
    traffic: u64,
}

fn now() -> Start {
    let mut busy = [0, 1, 2, 3].map(|i| BUSY[i].load(Relaxed));
    busy[Job::Bot as usize] += songbird::BUSY_NS.load(Relaxed);
    Start { at: Instant::now(), busy, times: [0, 1, 2, 3].map(|i| TIMES[i].load(Relaxed)), traffic: TRAFFIC.load(Relaxed) }
}

/// A session starts: averages and counts begin here.
pub fn begin() {
    *SINCE.lock().unwrap() = Some(now());
}

pub fn busy(job: Job, took: Duration) {
    BUSY[job as usize].fetch_add(took.as_nanos() as u64, Relaxed);
}

pub fn count(job: Job) {
    TIMES[job as usize].fetch_add(1, Relaxed);
}

pub fn traffic(bytes: u64) {
    TRAFFIC.fetch_add(bytes, Relaxed);
}

/// Runs something that keeps several cores busy, and counts what the program worked meanwhile.
pub fn work<T>(job: Job, f: impl FnOnce() -> T) -> T {
    let (before, fresh) = (crate::pcload::myself(), FRESH[job as usize].swap(false, Relaxed));
    let r = f();
    if let (Some(a), Some(b)) = (before, crate::pcload::myself()) {
        busy(job, Duration::from_secs_f64((b.0 - a.0).max(0.0)));
        let more = (b.1 - a.1).max(0.0) as u64;
        if fresh {
            HELD[job as usize].fetch_add(more, Relaxed);
        } else if FRESH[job as usize].swap(false, Relaxed) {
            // Loaded just now, by this very run.
            HELD[job as usize].fetch_max(more, Relaxed);
        }
    }
    count(job);
    r
}

/// Loads a model and keeps in mind how much memory it took.
pub fn loading<T>(job: Job, f: impl FnOnce() -> T) -> T {
    let before = crate::pcload::myself();
    let r = f();
    if let (Some(a), Some(b)) = (before, crate::pcload::myself()) {
        HELD[job as usize].store((b.1 - a.1).max(0.0) as u64, Relaxed);
        FRESH[job as usize].store(true, Relaxed);
    }
    r
}

pub fn unloaded(job: Job) {
    HELD[job as usize].store(0, Relaxed);
}

thread_local! { static INSIDE: Cell<bool> = const { Cell::new(false) }; }

/// Counts the time a task really runs, not the time it waits. One inside another counts once.
pub struct Timed<F>(Job, Pin<Box<F>>);

pub fn timed<F: Future>(job: Job, f: F) -> Timed<F> {
    Timed(job, Box::pin(f))
}

impl<F: Future> Future for Timed<F> {
    type Output = F::Output;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        if INSIDE.replace(true) {
            return self.1.as_mut().poll(cx);
        }
        let t = Instant::now();
        let r = self.1.as_mut().poll(cx);
        INSIDE.set(false);
        busy(self.0, t.elapsed());
        r
    }
}

/// Remembers the last look, to tell what is going on now.
#[derive(Default)]
pub struct Watch(Option<Start>);

impl Watch {
    /// Percent of the whole processor now and on average since the session began.
    pub fn read(&mut self, cores: f64) -> Value {
        let n = now();
        let start = SINCE.lock().unwrap().get_or_insert(n).to_owned();
        let share = |from: &Start, i: usize| (n.busy[i].saturating_sub(from.busy[i])) as f64 / 1e9 / ((n.at - from.at).as_secs_f64() * cores).max(1e-6) * 100.0;
        let parts: Vec<Value> = JOBS.iter().map(|(j, id)| {
            let (i, times) = (*j as usize, n.times[*j as usize].saturating_sub(start.times[*j as usize]));
            json!({
                "id": id, "cpu": self.0.as_ref().map(|l| share(l, i).min(100.0)), "avg": share(&start, i).min(100.0),
                "times": times, "each": (times > 0).then(|| n.busy[i].saturating_sub(start.busy[i]) as f64 / 1e9 / times as f64), "ram": HELD[i].load(Relaxed),
            })
        }).collect();
        let v = json!({
            "seconds": (n.at - start.at).as_secs(), "cores": cores, "parts": parts, "bytes": n.traffic.saturating_sub(start.traffic),
            "perSecond": self.0.map(|l| (n.traffic - l.traffic) as f64 / (n.at - l.at).as_secs_f64().max(1e-6)),
        });
        self.0 = Some(n);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn counts_work_and_not_waiting() {
        let of = |i: usize| BUSY[i].load(Relaxed);
        let was = of(1);
        timed(Job::Bot, async {
            tokio::time::sleep(Duration::from_millis(150)).await;
            // One inside another counts once, for the outer one.
            timed(Job::Bot, async { std::thread::sleep(Duration::from_millis(30)) }).await;
        })
        .await;
        let ms = (of(1) - was) / 1_000_000;
        assert!((29..100).contains(&ms), "{ms}");
        // Two threads busy for 0.15 s are 0.3 s of work.
        let was = of(2);
        work(Job::Listen, || {
            let spin = || { let t = Instant::now(); while t.elapsed() < Duration::from_millis(150) { std::hint::spin_loop() } };
            std::thread::scope(|s| { s.spawn(spin); s.spawn(spin); });
        });
        assert!((of(2) - was) / 1_000_000 >= 150);
        let mut w = Watch::default();
        assert!(w.read(4.0)["parts"][0]["cpu"].is_null());
        assert!(w.read(4.0)["parts"][0]["cpu"].is_number());
    }
}
