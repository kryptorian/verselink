//! What one program uses right now: processor, memory, graphics card and video memory.
//! Only the app's own AI engine is measured with it, never the game.

use std::time::Instant;

use serde::Serialize;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// Percent of the whole processor.
    pub cpu: f64,
    pub ram_mb: u64,
    /// Percent of the graphics card. None: this PC doesn't tell.
    pub gpu: Option<f64>,
    pub vram_mb: Option<u64>,
}

impl Usage {
    pub fn max(&self, o: &Usage) -> Usage {
        let top = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        Usage { cpu: self.cpu.max(o.cpu), ram_mb: self.ram_mb.max(o.ram_mb), gpu: top(self.gpu, o.gpu), vram_mb: self.vram_mb.max(o.vram_mb) }
    }
    pub fn differs(&self, o: &Usage) -> bool {
        let far = |a: f64, b: f64, d: f64| (a - b).abs() >= d;
        far(self.cpu, o.cpu, 2.0) || far(self.gpu.unwrap_or(0.0), o.gpu.unwrap_or(0.0), 2.0) || self.ram_mb.abs_diff(o.ram_mb) > 20 || self.vram_mb.unwrap_or(0).abs_diff(o.vram_mb.unwrap_or(0)) > 20
    }
}

pub struct Meter {
    os: os::Process,
    last: Option<(Instant, f64)>,
    cores: f64,
}

impl Meter {
    pub fn new(pid: u32) -> Self {
        Self { os: os::Process::open(pid), last: None, cores: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64 }
    }
    /// None when the program has ended.
    pub fn read(&mut self) -> Option<Usage> {
        let (secs, ram_mb) = self.os.time_and_memory()?;
        let now = Instant::now();
        let cpu = self.last.map(|(t, s)| ((secs - s) / (now - t).as_secs_f64() / self.cores * 100.0).clamp(0.0, 100.0)).unwrap_or(0.0);
        self.last = Some((now, secs));
        let (gpu, vram_mb) = self.os.graphics();
        Some(Usage { cpu: cpu.round(), ram_mb, gpu, vram_mb })
    }
}

#[cfg(windows)]
pub use os::Job;

#[cfg(windows)]
mod os {
    use std::os::windows::io::AsRawHandle;

    use windows::{
        core::{HSTRING, PCWSTR},
        Win32::{
            Foundation::{CloseHandle, FILETIME, HANDLE},
            System::{
                JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE},
                Performance::{PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY},
                ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
                Threading::{GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ},
            },
        },
    };

    /// Ends the engine with this app, also when the app crashes.
    pub struct Job(HANDLE);
    // A handle works from any thread; it is only closed, once.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}
    impl Job {
        pub fn hold(child: &std::process::Child) -> Option<Self> {
            unsafe {
                let job = Self(CreateJobObjectW(None, PCWSTR::null()).ok()?);
                let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&raw const i).cast(), size_of_val(&i) as u32).ok()?;
                AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
                Some(job)
            }
        }
    }
    impl Drop for Job {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// Windows' own counters for the graphics card (the ones Task Manager shows), for this program only.
    struct Gpu {
        /// Start of this program's entries in the counters.
        name: String,
        query: PDH_HQUERY,
        busy: PDH_HCOUNTER,
        memory: PDH_HCOUNTER,
    }
    impl Gpu {
        fn open(pid: u32) -> Option<Self> {
            unsafe {
                let mut g = Gpu { name: format!("pid_{pid}_"), query: PDH_HQUERY::default(), busy: PDH_HCOUNTER::default(), memory: PDH_HCOUNTER::default() };
                if PdhOpenQueryW(PCWSTR::null(), 0, &mut g.query) != 0 {
                    return None;
                }
                let busy = HSTRING::from("\\GPU Engine(*)\\Utilization Percentage");
                let memory = HSTRING::from("\\GPU Process Memory(*)\\Dedicated Usage");
                let ok = PdhAddEnglishCounterW(g.query, &busy, 0, &mut g.busy) == 0 && PdhAddEnglishCounterW(g.query, &memory, 0, &mut g.memory) == 0;
                PdhCollectQueryData(g.query);
                ok.then_some(g)
            }
        }
        fn values(&self, counter: PDH_HCOUNTER) -> Vec<f64> {
            unsafe {
                let (mut size, mut count) = (0u32, 0u32);
                let fmt = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000); // not cut off at 100
                PdhGetFormattedCounterArrayW(counter, fmt, &mut size, &mut count, None);
                if size == 0 {
                    return vec![];
                }
                // Room for the items and the names behind them, aligned for the items.
                let mut buf = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); size as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1];
                if PdhGetFormattedCounterArrayW(counter, fmt, &mut size, &mut count, Some(buf.as_mut_ptr())) != 0 {
                    return vec![];
                }
                buf[..count as usize].iter()
                    .filter(|i| i.FmtValue.CStatus <= 1 && i.szName.to_string().is_ok_and(|n| n.starts_with(&self.name)))
                    .map(|i| i.FmtValue.Anonymous.doubleValue).collect()
            }
        }
    }
    impl Drop for Gpu {
        fn drop(&mut self) {
            unsafe { PdhCloseQuery(self.query) };
        }
    }

    pub struct Process {
        handle: Option<HANDLE>,
        gpu: Option<Gpu>,
    }
    impl Process {
        pub fn open(pid: u32) -> Self {
            let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid) }.ok();
            Self { handle, gpu: Gpu::open(pid) }
        }
        pub fn time_and_memory(&mut self) -> Option<(f64, u64)> {
            const STILL_ACTIVE: u32 = 259;
            let h = self.handle?;
            unsafe {
                let mut code = 0;
                GetExitCodeProcess(h, &mut code).ok()?;
                if code != STILL_ACTIVE {
                    return None;
                }
                let (mut a, mut b, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
                GetProcessTimes(h, &mut a, &mut b, &mut kernel, &mut user).ok()?;
                let secs = |f: FILETIME| (((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64) as f64 / 1e7;
                let mut m = PROCESS_MEMORY_COUNTERS::default();
                let _ = K32GetProcessMemoryInfo(h, &mut m, size_of_val(&m) as u32);
                Some((secs(kernel) + secs(user), m.WorkingSetSize as u64 / 1_048_576))
            }
        }
        pub fn graphics(&mut self) -> (Option<f64>, Option<u64>) {
            let Some(g) = &self.gpu else { return (None, None) };
            unsafe { PdhCollectQueryData(g.query) };
            // One entry per part of the card (3D, compute, copy, ...): the busiest one, like Task Manager.
            let busy = g.values(g.busy).into_iter().fold(0.0, f64::max).min(100.0).round();
            let memory: f64 = g.values(g.memory).into_iter().sum();
            (Some(busy), Some((memory / 1_048_576.0) as u64))
        }
    }
    impl Drop for Process {
        fn drop(&mut self) {
            if let Some(h) = self.handle.take() {
                let _ = unsafe { CloseHandle(h) };
            }
        }
    }
}

#[cfg(not(windows))]
mod os {
    pub struct Process(u32);
    impl Process {
        pub fn open(pid: u32) -> Self {
            Self(pid)
        }
        pub fn time_and_memory(&mut self) -> Option<(f64, u64)> {
            let stat = std::fs::read_to_string(format!("/proc/{}/stat", self.0)).ok()?;
            // Fields after the name in brackets: state is the first, user and system time the 12th and 13th.
            let f: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
            if f.first() == Some(&"Z") {
                return None;
            }
            let ticks: f64 = f.get(11)?.parse::<f64>().ok()? + f.get(12)?.parse::<f64>().ok()?;
            let rss: u64 = f.get(21)?.parse().ok()?;
            Some((ticks / 100.0, rss * 4096 / 1_048_576))
        }
        pub fn graphics(&mut self) -> (Option<f64>, Option<u64>) {
            (None, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_this_test() {
        let mut m = Meter::new(std::process::id());
        m.read().unwrap();
        let t = Instant::now();
        let mut x = 0u64;
        while t.elapsed().as_millis() < 300 {
            x = x.wrapping_mul(31).wrapping_add(7);
        }
        std::hint::black_box(x);
        let u = m.read().unwrap();
        assert!(u.cpu > 3.0 && u.ram_mb > 1, "{u:?}");
        assert_eq!(Usage { gpu: Some(3.0), ..u }.max(&Usage { cpu: 0.0, ram_mb: 0, gpu: Some(9.0), vram_mb: Some(5) }), Usage { gpu: Some(9.0), vram_mb: Some(5), ..u });
    }
}
