//! Boost: safe Windows tweaks around playing, all on the player's press.
//!
//! What it never does (anti-cheat and licence safety): it never opens, reads or changes the game's
//! process or memory (the game, its launcher and Easy Anti-Cheat are skipped by name before any
//! handle is opened), never "cleans" RAM, and never closes an app unless the player presses Close
//! for that one app. What it does:
//! * power plan: switch to High performance (or Ultimate) while playing and put the old plan back;
//! * heavy apps: lists the player's own apps using lots of memory or CPU, closes one on a press;
//! * checks: Windows Game Mode and hardware-accelerated GPU scheduling, with links to Settings;
//! * shader cache: clears %LOCALAPPDATA%\Star Citizen (caches only) while the game is closed.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const HIGH_PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const ULTIMATE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";

/// Never listed, never touched: the game, its launcher and anti-cheat, Windows itself, security
/// software, graphics drivers and this app.
const PROTECTED: &[&str] = &[
    "starcitizen.exe", "starcitizen_launcher.exe", "rsi launcher.exe", "rsilauncher.exe", "easyanticheat.exe", "easyanticheat_eos.exe", "eac_launcher.exe",
    "system", "[system process]", "idle", "registry", "memory compression", "secure system", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe",
    "services.exe", "lsass.exe", "lsaiso.exe", "svchost.exe", "dwm.exe", "explorer.exe", "fontdrvhost.exe", "sihost.exe", "ctfmon.exe",
    "runtimebroker.exe", "searchhost.exe", "searchindexer.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "textinputhost.exe",
    "taskhostw.exe", "conhost.exe", "audiodg.exe", "dllhost.exe", "applicationframehost.exe", "smartscreen.exe", "taskmgr.exe", "msedgewebview2.exe",
    "msmpeng.exe", "nissrv.exe", "mpdefendercoreservice.exe", "securityhealthsystray.exe", "securityhealthservice.exe",
    "nvcontainer.exe", "nvdisplay.container.exe", "atieclxx.exe", "atiesrxx.exe", "amdrsserv.exe",
    "verselink.exe", "versedeck.exe", "sc telemetry dashboard.exe", "scdash.exe", "sc-telemetry-dashboard.exe", "sc-telemetry-dashboard",
];

/// The game is running (found by name in the process list; no handle to it is opened).
const GAME: &[&str] = &["starcitizen.exe"];

pub fn protected(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    PROTECTED.contains(&n.as_str()) || n.starts_with("easyanticheat")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub pid: u32,
    pub name: String,
    pub mem_mb: u64,
    /// Percent of the whole CPU over the half second sampled.
    pub cpu: f32,
    /// Start time, so a Close press can't hit a different app that got the same id.
    pub started: u64,
}

/// Apps worth closing: the player's own apps over 300 MB or 5 % CPU, biggest first.
pub fn heavy_apps() -> Vec<AppInfo> {
    let mut v: Vec<AppInfo> = imp::apps().into_iter().filter(|a| a.mem_mb >= 300 || a.cpu >= 5.0).collect();
    v.sort_by(|a, b| (b.mem_mb as f32 + b.cpu * 40.0).total_cmp(&(a.mem_mb as f32 + a.cpu * 40.0)));
    v.truncate(15);
    v
}

pub fn game_running() -> bool {
    imp::process_names().iter().any(|n| GAME.contains(&n.to_ascii_lowercase().as_str()))
}

/// Closes one app: asks its windows to close (it may ask to save), or with `force` ends it.
pub fn close_app(pid: u32, name: &str, started: u64, force: bool) -> Result<String, String> {
    if protected(name) || pid == std::process::id() {
        return Err("That one is protected and won't be closed.".into());
    }
    imp::close(pid, name, started, force)
}

// ---------------------------------------------------------------- power plan

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Plan {
    pub guid: String,
    pub name: String,
    pub active: bool,
}

/// Parses `powercfg /list` (works in any Windows language: only GUIDs, names in brackets and *).
pub fn parse_plans(out: &str) -> Vec<Plan> {
    let mut v = Vec::new();
    let is_guid = |g: &[char]| g.len() == 36 && g.iter().enumerate().all(|(k, c)| if [8, 13, 18, 23].contains(&k) { *c == '-' } else { c.is_ascii_hexdigit() });
    for line in out.lines() {
        let chars: Vec<char> = line.chars().collect();
        let Some(i) = (0..chars.len().saturating_sub(35)).find(|&i| is_guid(&chars[i..i + 36])) else { continue };
        let guid: String = chars[i..i + 36].iter().collect();
        let rest: String = chars[i..].iter().collect();
        let rest = rest.as_str();
        let name = rest.find('(').and_then(|a| rest.rfind(')').map(|b| rest[a + 1..b].to_string())).unwrap_or_default();
        v.push(Plan { guid: guid.to_ascii_lowercase(), name, active: line.trim_end().ends_with('*') });
    }
    v
}

pub fn plans() -> Result<Vec<Plan>, String> {
    imp::run("powercfg", &["/list"]).map(|o| parse_plans(&o))
}

pub fn set_plan(guid: &str) -> Result<(), String> {
    if guid.len() != 36 || !guid.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("Unknown power plan.".into());
    }
    imp::run("powercfg", &["/setactive", guid]).map(|_| ())
}

/// The fastest plan this PC has: Ultimate, then High performance.
pub fn fast_plan(plans: &[Plan]) -> Option<&Plan> {
    plans.iter().find(|p| p.guid == ULTIMATE).or_else(|| plans.iter().find(|p| p.guid == HIGH_PERFORMANCE))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BoostState {
    /// The plan to put back when boosting ends.
    pub saved_plan: Option<String>,
    /// Switch the power plan automatically while the game is connected.
    pub auto: bool,
    /// Windows' graphics choice for the game before Boost changed it (exe path -> old value, None = not set).
    pub saved_gpu: std::collections::BTreeMap<String, Option<String>>,
}

pub fn read_state(path: &Path) -> BoostState {
    std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn write_state(path: &Path, s: &BoostState) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(s).unwrap()).map_err(|e| e.to_string())
}

/// Turns the fast plan on, remembering the current one. Returns the plan's name.
pub fn boost_on(state_path: &Path) -> Result<String, String> {
    let list = plans()?;
    let fast = fast_plan(&list).cloned().ok_or("This PC has no High performance plan (many laptops hide it). Use Settings › Power › Power mode › Best performance instead.")?;
    let mut st = read_state(state_path);
    if let Some(cur) = list.iter().find(|p| p.active) {
        if cur.guid != fast.guid {
            st.saved_plan = Some(cur.guid.clone());
        }
    }
    set_plan(&fast.guid)?;
    write_state(state_path, &st)?;
    Ok(fast.name)
}

/// Puts back the plan that was active before boosting, if any.
pub fn boost_off(state_path: &Path) -> Result<Option<String>, String> {
    let mut st = read_state(state_path);
    let Some(saved) = st.saved_plan.take() else { return Ok(None) };
    let list = plans()?;
    let name = list.iter().find(|p| p.guid == saved).map(|p| p.name.clone());
    if name.is_some() {
        set_plan(&saved)?;
    }
    write_state(state_path, &st)?;
    Ok(name)
}

// ---------------------------------------------------------------- checks

fn reg_dword(key: &str, val: &str) -> Option<u32> {
    let v = reg_text(key, val)?;
    u32::from_str_radix(v.strip_prefix("0x")?, 16).ok()
}

/// One registry value as text (`reg query`), or None when it isn't there.
pub fn reg_text(key: &str, val: &str) -> Option<String> {
    parse_reg(&imp::run("reg", &["query", key, "/v", val]).ok()?)
}

/// The data in `reg query` output: whatever follows the REG_ type word.
pub fn parse_reg(out: &str) -> Option<String> {
    out.lines().find_map(|l| {
        let (_, rest) = l.split_once("    REG_")?;
        Some(rest.split_once("    ").map(|(_, d)| d.trim().to_string()).unwrap_or_default())
    })
}

/// Runs `reg` to write or delete one value.
pub fn reg_write(args: &[&str]) -> Result<(), String> {
    imp::run("reg", args).map(|_| ())
}

/// Windows Game Mode and hardware-accelerated GPU scheduling (None = couldn't tell).
pub fn checks() -> Value {
    let dword = reg_dword;
    let windows = cfg!(windows);
    // Game Mode is on unless switched off (no value means on).
    let game_mode = windows.then(|| dword(r"HKCU\Software\Microsoft\GameBar", "AutoGameModeEnabled").is_none_or(|v| v != 0));
    let hags = if windows { dword(r"HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode").map(|v| v == 2) } else { None };
    // Background recording ("record what happened") is off unless switched on.
    let recording = windows.then(|| dword(r"HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR", "HistoricalCaptureEnabled").is_some_and(|v| v != 0));
    json!({ "gameMode": game_mode, "gpuScheduling": hags, "recording": recording })
}

/// Opens a Windows Settings page from a fixed list.
pub fn open_settings(which: &str) -> Result<(), String> {
    let uri = match which {
        "gamemode" => "ms-settings:gaming-gamemode",
        "graphics" => "ms-settings:display-advancedgraphics",
        "power" => "ms-settings:powersleep",
        "capture" => "ms-settings:gaming-gamedvr",
        "display" => "ms-settings:display-advanced",
        // Windows' own Performance Options window: Advanced, Virtual memory.
        "pagefile" => return imp::open_uri(r"C:\Windows\System32\SystemPropertiesPerformance.exe"),
        _ => return Err("Unknown page.".into()),
    };
    imp::open_uri(uri)
}

// ---------------------------------------------------------------- shader cache

pub fn shader_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("Star Citizen"))
}

fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else { return 0 };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

pub fn shader_info(dir: Option<&Path>) -> Value {
    match dir {
        Some(d) if d.is_dir() => json!({ "folder": d.display().to_string(), "exists": true, "sizeMb": (dir_size(d) as f64 / 1_048_576.0).round() }),
        Some(d) => json!({ "folder": d.display().to_string(), "exists": false, "sizeMb": 0 }),
        None => json!({ "folder": null, "exists": false, "sizeMb": 0 }),
    }
}

/// Deletes everything inside the game's local cache folder (not the folder, never the game
/// install). Refuses while the game runs. Returns MB freed.
pub fn clear_shaders(dir: &Path, game_running: bool) -> Result<f64, String> {
    if game_running {
        return Err("Close Star Citizen first: the cache is in use while it runs.".into());
    }
    if dir.file_name().and_then(|n| n.to_str()) != Some("Star Citizen") || !dir.is_dir() {
        return Err("There's no shader cache to clear.".into());
    }
    let before = dir_size(dir);
    for e in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let t = e.file_type().map_err(|e| e.to_string())?;
        let r = if t.is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
        if let Err(err) = r {
            return Err(format!("Couldn't remove {}: {err}", e.file_name().to_string_lossy()));
        }
    }
    Ok(((before - dir_size(dir)) as f64 / 1_048_576.0).round())
}

// ---------------------------------------------------------------- Windows

#[cfg(windows)]
pub(crate) use imp::own_session_processes;

#[cfg(windows)]
mod imp {
    use super::AppInfo;
    use std::os::windows::process::CommandExt;
    use windows::Win32::{
        Foundation::{CloseHandle, FILETIME, HWND, LPARAM, WPARAM},
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE},
        },
        UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE},
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    pub fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
        let out = std::process::Command::new(cmd).args(args).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| format!("{cmd}: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    pub fn open_uri(uri: &str) -> Result<(), String> {
        std::process::Command::new("explorer.exe").arg(uri).spawn().map(|_| ()).map_err(|e| e.to_string())
    }

    /// (pid, exe name) of every process, from a snapshot (no process is opened).
    fn snapshot() -> Vec<(u32, String)> {
        let mut v = Vec::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            if Process32FirstW(snap, &mut e).is_ok() {
                loop {
                    let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                    v.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
                    if Process32NextW(snap, &mut e).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
        v
    }

    pub fn process_names() -> Vec<String> {
        snapshot().into_iter().map(|(_, n)| n).collect()
    }

    fn ft(f: FILETIME) -> u64 {
        ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
    }

    /// (start time, cpu time, memory bytes) of a process that isn't protected.
    fn sample(pid: u32) -> Option<(u64, u64, u64)> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let (mut c, mut x, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
            let times = GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u).ok();
            let mut m = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
            let mem = K32GetProcessMemoryInfo(h, &mut m, m.cb).as_bool();
            let _ = CloseHandle(h);
            times?;
            Some((ft(c), ft(k) + ft(u), if mem { m.WorkingSetSize as u64 } else { 0 }))
        }
    }

    fn my_session() -> u32 {
        let mut s = 0;
        unsafe {
            let _ = ProcessIdToSessionId(std::process::id(), &mut s);
        }
        s
    }

    fn session(pid: u32) -> Option<u32> {
        let mut s = 0;
        unsafe { ProcessIdToSessionId(pid, &mut s).ok().map(|_| s) }
    }

    /// (pid, exe name) of the programs of the signed-in user's session.
    pub fn own_session_processes() -> Vec<(u32, String)> {
        let me = my_session();
        snapshot().into_iter().filter(|(pid, _)| session(*pid) == Some(me)).collect()
    }

    pub fn apps() -> Vec<AppInfo> {
        let me = my_session();
        let own = std::process::id();
        let list: Vec<(u32, String)> = snapshot().into_iter().filter(|(pid, name)| *pid != own && *pid > 4 && !super::protected(name) && session(*pid) == Some(me)).collect();
        let first: Vec<_> = list.iter().filter_map(|(pid, name)| sample(*pid).map(|s| (*pid, name.clone(), s))).collect();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32;
        // Group by name (browsers run many processes): memory and CPU add up; the Close button
        // closes the biggest one's windows, which closes the app.
        let mut by_name: std::collections::BTreeMap<String, AppInfo> = Default::default();
        for (pid, name, (start, cpu0, mem)) in first {
            let Some((start2, cpu1, _)) = sample(pid) else { continue };
            if start2 != start {
                continue;
            }
            let cpu = (cpu1.saturating_sub(cpu0)) as f32 / 5_000_000.0 * 100.0 / cpus; // 100 ns ticks over 0.5 s
            let mb = mem / 1_048_576;
            let e = by_name.entry(name.to_ascii_lowercase()).or_insert(AppInfo { pid, name: name.clone(), mem_mb: 0, cpu: 0.0, started: start });
            if mb > e.mem_mb {
                e.pid = pid;
                e.started = start;
            }
            e.mem_mb += mb;
            e.cpu += cpu;
        }
        by_name.into_values().collect()
    }

    fn windows_of(pid: u32) -> Vec<HWND> {
        struct Ctx {
            pid: u32,
            out: Vec<HWND>,
        }
        unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> windows::core::BOOL {
            let ctx = &mut *(l.0 as *mut Ctx);
            let mut p = 0u32;
            GetWindowThreadProcessId(h, Some(&mut p));
            if p == ctx.pid && IsWindowVisible(h).as_bool() {
                ctx.out.push(h);
            }
            true.into()
        }
        let mut ctx = Ctx { pid, out: Vec::new() };
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
        }
        ctx.out
    }

    pub fn close(pid: u32, name: &str, started: u64, force: bool) -> Result<String, String> {
        // Same app as listed? (same id, same name, same start time)
        if !snapshot().iter().any(|(p, n)| *p == pid && n.eq_ignore_ascii_case(name)) {
            return Err(format!("{name} isn't running any more."));
        }
        if sample(pid).map(|s| s.0) != Some(started) {
            return Err(format!("{name} restarted; refresh the list."));
        }
        if force {
            unsafe {
                let h = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(|e| e.message())?;
                let r = TerminateProcess(h, 1);
                let _ = CloseHandle(h);
                r.map_err(|e| e.message())?;
            }
            return Ok(format!("Ended {name}."));
        }
        let wins = windows_of(pid);
        if wins.is_empty() {
            return Err(format!("{name} has no window to close. Use Force close if you're sure."));
        }
        for h in wins {
            unsafe {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        Ok(format!("Asked {name} to close. It may ask you to save first."))
    }
}

// ---------------------------------------------------------------- other systems (development)

#[cfg(not(windows))]
mod imp {
    use super::AppInfo;

    pub fn run(cmd: &str, _args: &[&str]) -> Result<String, String> {
        Err(format!("{cmd} is only on Windows."))
    }

    pub fn open_uri(_uri: &str) -> Result<(), String> {
        Err("Windows Settings is only on Windows.".into())
    }

    fn read(pid: u32, f: &str) -> Option<String> {
        std::fs::read_to_string(format!("/proc/{pid}/{f}")).ok()
    }

    fn pids() -> Vec<u32> {
        std::fs::read_dir("/proc").map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect()).unwrap_or_default()
    }

    pub fn process_names() -> Vec<String> {
        pids().into_iter().filter_map(|p| read(p, "comm").map(|s| s.trim().to_string())).collect()
    }

    fn uid(pid: u32) -> Option<String> {
        read(pid, "status")?.lines().find(|l| l.starts_with("Uid:")).map(|l| l.split_whitespace().nth(1).unwrap_or("").to_string())
    }

    /// (start ticks, cpu ticks, rss bytes)
    fn sample(pid: u32) -> Option<(u64, u64, u64)> {
        let stat = read(pid, "stat")?;
        let after = &stat[stat.rfind(')')? + 2..];
        let f: Vec<&str> = after.split_whitespace().collect();
        let cpu = f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?;
        let start = f.get(19)?.parse().ok()?;
        let rss = f.get(21)?.parse::<u64>().ok()? * 4096;
        Some((start, cpu, rss))
    }

    pub fn apps() -> Vec<AppInfo> {
        let me = uid(std::process::id());
        let own = std::process::id();
        let list: Vec<(u32, String)> = pids().into_iter().filter(|p| *p != own && uid(*p) == me).filter_map(|p| read(p, "comm").map(|n| (p, n.trim().to_string()))).filter(|(_, n)| !super::protected(n)).collect();
        let first: Vec<_> = list.iter().filter_map(|(p, n)| sample(*p).map(|s| (*p, n.clone(), s))).collect();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32;
        first
            .into_iter()
            .filter_map(|(pid, name, (start, c0, mem))| {
                let (s2, c1, _) = sample(pid)?;
                (s2 == start).then(|| AppInfo { pid, name, mem_mb: mem / 1_048_576, cpu: (c1.saturating_sub(c0)) as f32 / 50.0 * 100.0 / cpus, started: start })
            })
            .collect()
    }

    pub fn close(pid: u32, name: &str, started: u64, force: bool) -> Result<String, String> {
        if read(pid, "comm").map(|s| s.trim().to_string()).as_deref() != Some(name) {
            return Err(format!("{name} isn't running any more."));
        }
        if sample(pid).map(|s| s.0) != Some(started) {
            return Err(format!("{name} restarted; refresh the list."));
        }
        let sig = if force { "-KILL" } else { "-TERM" };
        let ok = std::process::Command::new("kill").args([sig, &pid.to_string()]).status().map(|s| s.success()).unwrap_or(false);
        if ok {
            Ok(if force { format!("Ended {name}.") } else { format!("Asked {name} to close.") })
        } else {
            Err(format!("Couldn't close {name}."))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_powercfg() {
        let out = "Existing Power Schemes (* Active)\n-----------------------------------\nPower Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced) *\nPower Scheme GUID: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (High performance)\nPower Scheme GUID: a1841308-3541-4fab-bc81-f71556f20b4a  (Energiesparmodus)\n";
        let p = parse_plans(out);
        assert_eq!(p.len(), 3);
        assert!(p[0].active && p[0].name == "Balanced");
        assert_eq!(fast_plan(&p).unwrap().name, "High performance");
        assert!(set_plan("not-a-guid; rm").is_err());
    }

    #[test]
    fn game_and_system_are_protected() {
        for n in ["StarCitizen.exe", "EasyAntiCheat_EOS.exe", "RSI Launcher.exe", "svchost.exe", "MsMpEng.exe", "EasyAntiCheat_Setup.exe"] {
            assert!(protected(n), "{n}");
        }
        assert!(!protected("chrome.exe"));
        assert!(close_app(1, "StarCitizen.exe", 0, true).is_err());
        assert!(close_app(std::process::id(), "whatever", 0, true).is_err());
    }

    #[test]
    fn lists_and_closes_own_apps() {
        // A child process stands in for a heavy app.
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        let apps = imp::apps();
        let me = apps.iter().find(|a| a.pid == pid).expect("listed");
        assert!(close_app(pid, &me.name, me.started + 1, false).is_err(), "start time must match");
        close_app(pid, &me.name, me.started, false).unwrap();
        assert!(!child.wait().unwrap().success());
    }

    #[test]
    fn shader_cache_clear_is_limited() {
        let base = std::env::temp_dir().join(format!("scdash-boost-{}", std::process::id()));
        let d = base.join("Star Citizen");
        std::fs::create_dir_all(d.join("sc-alpha-4.0/shaders")).unwrap();
        std::fs::write(d.join("sc-alpha-4.0/shaders/a.bin"), vec![0u8; 2 * 1_048_576]).unwrap();
        assert!(clear_shaders(&d, true).is_err());
        assert!(clear_shaders(&base, false).is_err(), "only a folder named Star Citizen");
        assert_eq!(shader_info(Some(&d))["sizeMb"], 2.0);
        assert_eq!(clear_shaders(&d, false).unwrap(), 2.0);
        assert!(d.is_dir() && std::fs::read_dir(&d).unwrap().next().is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn state_roundtrip() {
        let p = std::env::temp_dir().join(format!("scdash-boost-state-{}.json", std::process::id()));
        write_state(&p, &BoostState { saved_plan: Some("x".into()), auto: true, ..Default::default() }).unwrap();
        let s = read_state(&p);
        assert!(s.auto && s.saved_plan.as_deref() == Some("x"));
        let _ = std::fs::remove_file(&p);
    }
}
