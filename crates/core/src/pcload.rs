//! What VerseLink takes of this PC, next to everything else that runs, for the one who hosts a squad.
//! VerseLink is this program and what it started itself: its window and its AI engine. Everything else
//! is only counted together, from the same counters that Task Manager shows. The game isn't looked into.

use serde::Serialize;
use std::{collections::HashMap, time::Instant};

/// VerseLink's part and everything else's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Part {
    pub own: f64,
    pub rest: f64,
}

impl Part {
    fn of(own: f64, all: f64) -> Self {
        let (own, all) = (own.max(0.0), all.max(0.0));
        Self { own, rest: (all - own).max(0.0) }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Load {
    /// Percent of the whole processor. None on the first look: it takes two.
    pub cpu: Option<Part>,
    /// MB.
    pub ram: Part,
    pub ram_total: f64,
    /// Percent of the graphics card's busiest part. None: this PC doesn't tell.
    pub gpu: Option<Part>,
    /// MB.
    pub vram: Option<Part>,
}

/// Seconds the processor worked since the start, all cores together: this program's, everybody's, and what there was.
struct Work {
    at: Instant,
    own: HashMap<u32, f64>,
    busy: f64,
}

pub struct Meter {
    last: Option<Work>,
    cores: f64,
    gpu: Option<os::Gpu>,
}

/// This program and all that it started, from (id, the one that started it).
fn family(all: &[(u32, u32)], me: u32) -> Vec<u32> {
    let mut out = vec![me];
    let mut i = 0;
    while i < out.len() {
        let p = out[i];
        for (id, parent) in all {
            if *parent == p && !out.contains(id) {
                out.push(*id);
            }
        }
        i += 1;
    }
    out
}

/// (this program's, everybody's) use of the busiest part of the card. `rows`: which program, which part, percent.
fn busiest(rows: &[(u32, String, f64)], own: &[u32]) -> Part {
    let mut parts: HashMap<&str, (f64, f64)> = HashMap::new();
    for (pid, part, v) in rows {
        let e = parts.entry(part).or_default();
        e.1 += v;
        if own.contains(pid) {
            e.0 += v;
        }
    }
    let (own, all) = parts.into_values().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or_default();
    Part::of(own.min(100.0), all.min(100.0))
}

impl Default for Meter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter {
    pub fn new() -> Self {
        Self { last: None, cores: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64, gpu: os::Gpu::open() }
    }

    pub fn read(&mut self) -> Load {
        let own = family(&os::parents(), std::process::id());
        let used: HashMap<u32, (f64, f64)> = own.iter().filter_map(|p| Some((*p, os::process(*p)?))).collect();
        let now = Work { at: Instant::now(), own: used.iter().map(|(p, u)| (*p, u.0)).collect(), busy: os::busy() };
        let cpu = self.last.as_ref().map(|l| {
            let there = ((now.at - l.at).as_secs_f64() * self.cores).max(1e-6);
            let mine: f64 = now.own.iter().filter_map(|(p, s)| Some(s - l.own.get(p)?)).sum();
            Part::of((mine / there * 100.0).min(100.0), ((now.busy - l.busy) / there * 100.0).min(100.0))
        });
        let (total, free) = os::memory();
        let (gpu, vram) = self.gpu.as_mut().map(|g| g.read()).map_or((None, None), |(busy, mem)| {
            let mine: f64 = mem.iter().filter(|m| own.contains(&m.0)).map(|m| m.1).sum();
            (Some(busiest(&busy, &own)), Some(Part::of(mine, mem.iter().map(|m| m.1).sum())))
        });
        self.last = Some(now);
        Load { cpu, ram: Part::of(used.values().map(|u| u.1).sum(), total - free), ram_total: total, gpu, vram }
    }
}

#[cfg(windows)]
mod os {
    use windows::{
        core::{HSTRING, PCWSTR},
        Win32::{
            Foundation::{CloseHandle, FILETIME},
            System::{
                Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
                Performance::{PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW, PDH_FMT, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY},
                ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
                SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
                Threading::{GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
            },
        },
    };

    fn secs(f: FILETIME) -> f64 {
        (((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64) as f64 / 1e7
    }

    pub fn parents() -> Vec<(u32, u32)> {
        let mut v = Vec::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            if Process32FirstW(snap, &mut e).is_ok() {
                loop {
                    v.push((e.th32ProcessID, e.th32ParentProcessID));
                    if Process32NextW(snap, &mut e).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
        v
    }

    /// Seconds of work so far, and MB. Only asked of VerseLink's own programs.
    pub fn process(pid: u32) -> Option<(f64, f64)> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let (mut c, mut x, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
            let times = GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u).is_ok();
            let mut m = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
            let mem = K32GetProcessMemoryInfo(h, &mut m, m.cb).as_bool();
            let _ = CloseHandle(h);
            times.then(|| (secs(k) + secs(u), if mem { m.WorkingSetSize as f64 / 1_048_576.0 } else { 0.0 }))
        }
    }

    pub fn busy() -> f64 {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        match unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) } {
            // Windows counts the idle time as the kernel's.
            Ok(()) => secs(kernel) + secs(user) - secs(idle),
            Err(_) => 0.0,
        }
    }

    pub fn memory() -> (f64, f64) {
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        match unsafe { GlobalMemoryStatusEx(&mut m) } {
            Ok(()) => (m.ullTotalPhys as f64 / 1_048_576.0, m.ullAvailPhys as f64 / 1_048_576.0),
            Err(_) => (0.0, 0.0),
        }
    }

    pub struct Gpu {
        query: PDH_HQUERY,
        busy: PDH_HCOUNTER,
        memory: PDH_HCOUNTER,
    }
    // The handles work from any thread, one at a time.
    unsafe impl Send for Gpu {}

    impl Gpu {
        pub fn open() -> Option<Self> {
            unsafe {
                let mut g = Gpu { query: PDH_HQUERY::default(), busy: PDH_HCOUNTER::default(), memory: PDH_HCOUNTER::default() };
                if PdhOpenQueryW(PCWSTR::null(), 0, &mut g.query) != 0 {
                    return None;
                }
                let ok = PdhAddEnglishCounterW(g.query, &HSTRING::from("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut g.busy) == 0
                    && PdhAddEnglishCounterW(g.query, &HSTRING::from("\\GPU Process Memory(*)\\Dedicated Usage"), 0, &mut g.memory) == 0;
                PdhCollectQueryData(g.query);
                ok.then_some(g)
            }
        }

        fn rows(&self, counter: PDH_HCOUNTER) -> Vec<(u32, String, f64)> {
            unsafe {
                let (mut size, mut count) = (0u32, 0u32);
                let fmt = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000); // not cut off at 100
                PdhGetFormattedCounterArrayW(counter, fmt, &mut size, &mut count, None);
                if size == 0 {
                    return vec![];
                }
                let mut buf = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); size as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1];
                if PdhGetFormattedCounterArrayW(counter, fmt, &mut size, &mut count, Some(buf.as_mut_ptr())) != 0 {
                    return vec![];
                }
                buf[..count as usize].iter().filter(|i| i.FmtValue.CStatus <= 1).filter_map(|i| {
                    // "pid_1234_luid_0x…_phys_0_eng_0_engtype_3D"
                    let name = i.szName.to_string().ok()?;
                    let (pid, part) = name.strip_prefix("pid_")?.split_once('_')?;
                    Some((pid.parse().ok()?, part.to_owned(), i.FmtValue.Anonymous.doubleValue))
                }).collect()
            }
        }

        pub fn read(&mut self) -> (Vec<(u32, String, f64)>, Vec<(u32, f64)>) {
            unsafe { PdhCollectQueryData(self.query) };
            (self.rows(self.busy), self.rows(self.memory).into_iter().map(|r| (r.0, r.2 / 1_048_576.0)).collect())
        }
    }
    impl Drop for Gpu {
        fn drop(&mut self) {
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}

#[cfg(not(windows))]
mod os {
    fn stat(pid: &str) -> Option<Vec<String>> {
        let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        Some(s.rsplit_once(')')?.1.split_whitespace().map(str::to_owned).collect())
    }

    pub fn parents() -> Vec<(u32, u32)> {
        std::fs::read_dir("/proc").map(|d| d.flatten().filter_map(|e| {
            let p = e.file_name().to_str()?.to_owned();
            Some((p.parse().ok()?, stat(&p)?.get(1)?.parse().ok()?))
        }).collect()).unwrap_or_default()
    }

    pub fn process(pid: u32) -> Option<(f64, f64)> {
        let f = stat(&pid.to_string())?;
        let n = |i: usize| f.get(i)?.parse::<f64>().ok();
        Some(((n(11)? + n(12)?) / 100.0, n(21)? * 4096.0 / 1_048_576.0))
    }

    pub fn busy() -> f64 {
        let s = std::fs::read_to_string("/proc/stat").unwrap_or_default();
        let v: Vec<f64> = s.lines().next().unwrap_or("").split_whitespace().skip(1).filter_map(|n| n.parse().ok()).collect();
        // user, nice, system, then idle and waiting for a disk.
        (v.iter().take(8).sum::<f64>() - v.get(3).unwrap_or(&0.0) - v.get(4).unwrap_or(&0.0)) / 100.0
    }

    pub fn memory() -> (f64, f64) {
        let s = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let kb = |k: &str| s.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0;
        (kb("MemTotal:"), kb("MemAvailable:"))
    }

    pub struct Gpu;
    impl Gpu {
        pub fn open() -> Option<Self> {
            None
        }
        pub fn read(&mut self) -> (Vec<(u32, String, f64)>, Vec<(u32, f64)>) {
            (vec![], vec![])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_what_it_started_and_nothing_else() {
        assert_eq!(family(&[(1, 0), (5, 1), (9, 5), (12, 9), (7, 1), (13, 12)], 9), [9, 12, 13]);
        // A program can name itself or a circle after an id was used again.
        assert_eq!(family(&[(9, 9), (12, 9), (9, 12)], 9), [9, 12]);
    }

    #[test]
    fn the_busiest_part_of_the_card() {
        let r = |p, e: &str, v| (p, e.to_owned(), v);
        let p = busiest(&[r(1, "3D", 80.0), r(9, "3D", 3.0), r(9, "Copy", 20.0)], &[9]);
        assert_eq!(p, Part { own: 3.0, rest: 80.0 });
        assert_eq!(busiest(&[], &[9]), Part::default());
    }

    #[test]
    fn measures_this_pc() {
        let mut m = Meter::new();
        assert!(m.read().cpu.is_none());
        std::thread::sleep(std::time::Duration::from_millis(60));
        let l = m.read();
        let c = l.cpu.unwrap();
        assert!(c.own >= 0.0 && c.own + c.rest <= 100.1 && l.ram.own > 0.0 && l.ram_total > l.ram.own, "{l:?}");
    }
}
