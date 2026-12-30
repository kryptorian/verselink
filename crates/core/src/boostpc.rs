//! Boost, part two: what this PC is (graphics card, video memory, processor, memory, screen, the
//! game's drive) and which game settings suit it.
//!
//! Read-only, except one normal Windows setting changed on the player's press: which graphics
//! card Windows gives the game (Settings › Display › Graphics). The game's own files are never
//! written (SDK licence §4), so the settings below are advice the player sets in the game.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::boost::{self, BoostState};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Gpu {
    pub name: String,
    /// nvidia, amd, intel or other
    pub vendor: String,
    pub vram_mb: u64,
    pub integrated: bool,
    pub driver: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    /// Highest refresh rate Windows offers at this resolution.
    pub max_hz: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameDrive {
    pub folder: String,
    pub free_gb: Option<u64>,
    pub ssd: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Pc {
    pub gpus: Vec<Gpu>,
    pub cpu: String,
    pub threads: usize,
    pub ram_mb: u64,
    pub page_file_mb: Option<u64>,
    pub page_file_auto: Option<bool>,
    pub screen: Option<Screen>,
    pub game: Option<GameDrive>,
}

impl Pc {
    /// The card the game should be using: the strongest separate one, else whatever there is.
    pub fn main_gpu(&self) -> Option<&Gpu> {
        self.gpus.iter().max_by_key(|g| (!g.integrated, g.vram_mb))
    }
}

pub fn vendor(id: u32) -> &'static str {
    match id {
        0x10DE => "nvidia",
        0x1002 | 0x1022 => "amd",
        0x8086 => "intel",
        _ => "other",
    }
}

/// Graphics built into the processor report little memory of their own.
pub fn integrated(vendor: &str, vram_mb: u64) -> bool {
    vram_mb < if vendor == "nvidia" { 512 } else { 2048 }
}

/// Windows' four-part driver number; NVIDIA's own number is its last five digits (32.0.15.6094 -> 560.94).
pub fn driver_name(vendor: &str, raw: i64) -> String {
    let p = [(raw >> 48) & 0xffff, (raw >> 32) & 0xffff, (raw >> 16) & 0xffff, raw & 0xffff];
    if vendor == "nvidia" {
        let n = (p[2] % 10) * 10_000 + p[3];
        return format!("{}.{:02}", n / 100, n % 100);
    }
    format!("{}.{}.{}.{}", p[0], p[1], p[2], p[3])
}

pub fn gb(mb: u64) -> u64 {
    (mb + 512) / 1024
}

// ---------------------------------------------------------------- advice

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rec {
    pub setting: &'static str,
    pub value: String,
    pub why: String,
    /// What it takes work off: gpu, cpu, vram (matches the live "what's holding you back").
    pub helps: &'static [&'static str],
}

fn rec(setting: &'static str, value: impl Into<String>, why: impl Into<String>, helps: &'static [&'static str]) -> Rec {
    Rec { setting, value: value.into(), why: why.into(), helps }
}

/// Starting points for Star Citizen's Graphics page on this PC (community guides and RSI's support
/// pages, December 2026). They are starting points: the page's before/after test shows what works.
pub fn game_settings(pc: &Pc) -> Vec<Rec> {
    let Some(g) = pc.main_gpu() else { return vec![] };
    let v = gb(g.vram_mb);
    let name = g.name.to_ascii_lowercase();
    let rtx = g.vendor == "nvidia" && name.contains("rtx");
    let weak = g.integrated || v < 8;
    let px = pc.screen.as_ref().map(|s| s.width as u64 * s.height as u64).unwrap_or(2560 * 1440);
    let mut out = vec![];

    let (tech, why) = if rtx {
        ("DLSS", "Your RTX card has hardware for it.")
    } else if g.vendor == "amd" {
        ("AMD FSR", "Made for Radeon cards. CIG TSR is the other one to try.")
    } else if g.vendor == "intel" {
        ("CIG TSR", "DLSS needs an RTX card. Pick XeSS instead if your game version lists it.")
    } else {
        ("CIG TSR", "DLSS needs an RTX card. AMD FSR also works on yours.")
    };
    out.push(rec("Upscaling technique", tech, why, &["gpu", "vram"]));
    let mode = if g.integrated {
        "Performance"
    } else if px > 6_000_000 {
        if v >= 20 { "Quality" } else if v >= 12 { "Balanced" } else { "Performance" }
    } else if px > 2_500_000 {
        if v >= 12 { "Quality" } else { "Balanced" }
    } else if v >= 8 {
        "Quality"
    } else {
        "Balanced"
    };
    let at = pc.screen.as_ref().map(|s| format!("For {} GB at {}×{}.", v, s.width, s.height)).unwrap_or_else(|| format!("For {v} GB."));
    out.push(rec("Upscaling quality", mode, format!("{at} One step lower gives more FPS and a softer picture."), &["gpu", "vram"]));
    out.push(rec("Graphics renderer", "Vulkan", if weak || v <= 8 { "If FPS collapses or video memory stays full, try DirectX 11: it can cope better with little video memory." } else { "Go back to DirectX 11 only if FPS collapses or the game crashes at start." }, &["cpu", "gpu"]));
    out.push(rec("Graphics quality", if weak { "High" } else if v >= 12 { "Very High" } else { "High" }, "The game is often held back by the processor, so Low rarely gains much.", &["gpu"]));
    let tex = if g.integrated || v < 6 { "Low" } else if v <= 8 { "Medium" } else if v < 16 { "High" } else { "Very High" };
    out.push(rec("Textures quality", tex, format!("Depends on video memory, and yours is {v} GB. Lower it if the bar in the game's menu turns red."), &["vram"]));
    let clouds = if weak { "Off" } else if v < 12 { "Low" } else if v < 16 { "Medium" } else { "High" };
    out.push(rec("Planet volumetric clouds", clouds, "The heaviest setting for the graphics card. Never use Photo Mode for play.", &["gpu"]));
    out.push(rec("Water quality", if weak { "Low" } else { "Medium" }, "Costs both the card and the processor near the sea.", &["gpu", "cpu"]));
    let view = if pc.threads >= 16 && !weak { "High" } else { "Medium" };
    out.push(rec("Object view distances", view, "Mostly processor work. In cities, try these first.", &["cpu"]));
    out.push(rec("Motion blur, film grain, chromatic aberration", "Off", "A small gain and a clearer picture.", &["gpu"]));
    out.push(rec("VSync", "Off", "It can hold FPS down to your screen's steps. Turn it on only if tearing bothers you.", &["cap"]));
    out
}

/// Switches in the card maker's own app.
pub fn driver_settings(pc: &Pc) -> Vec<Rec> {
    let Some(g) = pc.main_gpu() else { return vec![] };
    match g.vendor.as_str() {
        "nvidia" => vec![
            rec("Shader Cache Size", "10 GB or more", "NVIDIA Control Panel › Manage 3D settings. Fewer stutters from rebuilding shaders.", &["cpu"]),
            rec("Power management mode", "Prefer maximum performance", "Set it for Star Citizen only, under Program Settings.", &["gpu"]),
            rec("Smooth Motion", "Off", "Reported to cause black screens in Star Citizen.", &[]),
        ],
        "amd" => vec![
            rec("AMD Fluid Motion Frames", "Off", "Reported to cause black screens in Star Citizen.", &[]),
            rec("Radeon Chill", "Off", "It lowers FPS on purpose to save power.", &["cap"]),
        ],
        _ => vec![],
    }
}

/// Things about the PC itself worth fixing. `page` is a Settings page Boost can open.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Note {
    pub ok: bool,
    pub label: String,
    pub detail: String,
    pub page: Option<&'static str>,
}

pub fn pc_notes(pc: &Pc) -> Vec<Note> {
    let mut out = vec![];
    let mut add = |ok: bool, label: &str, detail: String, page: Option<&'static str>| out.push(Note { ok, label: label.into(), detail, page });
    let ram = gb(pc.ram_mb);
    if ram > 0 {
        add(ram >= 30, "Memory", if ram >= 30 { format!("{ram} GB, what RSI recommends.") } else { format!("{ram} GB. RSI recommends 32 GB: close browsers and other big apps while you play.") }, None);
    }
    if let Some(p) = pc.page_file_mb {
        let auto = pc.page_file_auto == Some(true);
        let ok = auto || p >= 8000 || (ram >= 30 && p > 0);
        let detail = if ok {
            format!("{:.0} GB{}.", p as f64 / 1024.0, if auto { ", managed by Windows" } else { "" })
        } else {
            format!("{:.0} GB, which is small. RSI's advice: let Windows manage it, or with 16 GB of memory set 8000 to 12000 MB on the game's SSD. In the window that opens: Advanced, Virtual memory, Change.", p as f64 / 1024.0)
        };
        add(ok, "Page file", detail, if ok { None } else { Some("pagefile") });
    }
    if let Some(s) = pc.screen.as_ref().filter(|s| s.hz > 0) {
        let ok = s.max_hz <= s.hz + 5;
        add(ok, "Screen", if ok { format!("{}×{} at {} Hz.", s.width, s.height, s.hz) } else { format!("{}×{} at {} Hz, but Windows offers {} Hz.", s.width, s.height, s.hz, s.max_hz) }, if ok { None } else { Some("display") });
    }
    if let Some(d) = &pc.game {
        if let Some(ssd) = d.ssd {
            add(ssd, "Game drive", if ssd { "SSD.".into() } else { "A hard disk. Star Citizen needs an SSD: moving it is the biggest gain you can get.".into() }, None);
        }
        if let Some(f) = d.free_gb {
            add(f >= 20, "Free space on it", if f >= 20 { format!("{f} GB.") } else { format!("Only {f} GB. Leave at least 20 GB for patches, shaders and the page file.") }, None);
        }
    }
    out
}

// ---------------------------------------------------------------- Windows' graphics choice

const GPU_KEY: &str = r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences";

/// Sets the GpuPreference part of Windows' per-app value and keeps its other parts.
pub fn with_high_performance(old: Option<&str>) -> String {
    let mut s: String = old.unwrap_or("").split(';').map(str::trim).filter(|p| !p.is_empty() && !p.starts_with("GpuPreference=")).map(|p| format!("{p};")).collect();
    s.push_str("GpuPreference=2;");
    s
}

pub fn prefers_high(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.split(';').any(|p| p.trim() == "GpuPreference=2"))
}

/// The game's program in each version folder (LIVE, PTU…). Only its path is used.
pub fn game_exes(folders: &[PathBuf]) -> Vec<String> {
    folders.iter().map(|f| f.join("Bin64").join("StarCitizen.exe")).filter(|p| p.is_file()).map(|p| p.display().to_string()).collect()
}

pub fn gpu_choice(exes: &[String]) -> Option<bool> {
    (cfg!(windows) && !exes.is_empty()).then(|| exes.iter().all(|e| prefers_high(boost::reg_text(GPU_KEY, e).as_deref())))
}

pub fn gpu_choice_on(state_path: &Path, exes: &[String]) -> Result<(), String> {
    if exes.is_empty() {
        return Err("Star Citizen wasn't found. Set its ScreenShots folder on the Gallery page and try again.".into());
    }
    let mut st: BoostState = boost::read_state(state_path);
    for e in exes {
        let old = boost::reg_text(GPU_KEY, e);
        if prefers_high(old.as_deref()) {
            continue;
        }
        // Saved first, so Restore still works if something fails halfway.
        st.saved_gpu.entry(e.clone()).or_insert_with(|| old.clone());
        boost::write_state(state_path, &st)?;
        boost::reg_write(&["add", GPU_KEY, "/v", e, "/t", "REG_SZ", "/d", &with_high_performance(old.as_deref()), "/f"])?;
    }
    Ok(())
}

pub fn gpu_choice_off(state_path: &Path) -> Result<bool, String> {
    let mut st: BoostState = boost::read_state(state_path);
    let saved = st.saved_gpu.clone();
    for (e, old) in &saved {
        match old {
            Some(v) => boost::reg_write(&["add", GPU_KEY, "/v", e, "/t", "REG_SZ", "/d", v, "/f"])?,
            None if boost::reg_text(GPU_KEY, e).is_some() => boost::reg_write(&["delete", GPU_KEY, "/v", e, "/f"])?,
            None => {}
        }
        st.saved_gpu.remove(e);
        boost::write_state(state_path, &st)?;
    }
    Ok(!saved.is_empty())
}

// ---------------------------------------------------------------- detection

pub fn detect(game: Option<&Path>) -> Pc {
    // For developing the page on a PC without Windows: a JSON file with a made-up PC.
    if let Some(p) = std::env::var_os("SCDASH_FAKE_PC") {
        if let Some(pc) = std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()) {
            return pc;
        }
    }
    imp::detect(game)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        core::{Interface, PCWSTR},
        Win32::{
            Foundation::CloseHandle,
            Graphics::{
                Dxgi::{CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE},
                Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE},
            },
            Storage::FileSystem::{CreateFileW, GetDiskFreeSpaceExW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
            System::{
                Ioctl::{PropertyStandardQuery, StorageDeviceSeekPenaltyProperty, DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_PROPERTY_QUERY},
                SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
                IO::DeviceIoControl,
            },
        },
    };

    pub fn detect(game: Option<&Path>) -> Pc {
        let (ram_mb, page) = memory();
        let paging = boost::reg_text(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management", "PagingFiles");
        Pc {
            gpus: gpus(),
            cpu: boost::reg_text(r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString").unwrap_or_default(),
            threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
            ram_mb,
            page_file_mb: page,
            // "?:\pagefile.sys" is Windows' word for "manage it for all drives".
            page_file_auto: paging.map(|p| p.starts_with("?:")),
            screen: screen(),
            game: game.map(drive),
        }
    }

    fn gpus() -> Vec<Gpu> {
        let mut out: Vec<Gpu> = vec![];
        unsafe {
            let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return out };
            let mut i = 0;
            while let Ok(a) = f.EnumAdapters1(i) {
                i += 1;
                let Ok(d) = a.GetDesc1() else { continue };
                if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                    continue;
                }
                let len = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
                let name = String::from_utf16_lossy(&d.Description[..len]).trim().to_string();
                let v = vendor(d.VendorId);
                let vram_mb = d.DedicatedVideoMemory as u64 / 1_048_576;
                let driver = a.CheckInterfaceSupport(&IDXGIDevice::IID).ok().map(|r| driver_name(v, r));
                // Some PCs list the same card twice (one entry per output).
                if !out.iter().any(|g| g.name == name && g.vram_mb == vram_mb) {
                    out.push(Gpu { name, vendor: v.into(), vram_mb, integrated: integrated(v, vram_mb), driver });
                }
            }
        }
        out
    }

    /// (memory, page file) in MB. Windows gives the two added up as its commit limit.
    fn memory() -> (u64, Option<u64>) {
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        match unsafe { GlobalMemoryStatusEx(&mut m) } {
            Ok(()) => (m.ullTotalPhys / 1_048_576, Some(m.ullTotalPageFile.saturating_sub(m.ullTotalPhys) / 1_048_576)),
            Err(_) => (0, None),
        }
    }

    /// The main screen.
    fn screen() -> Option<Screen> {
        unsafe {
            let mut m = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
            if !EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut m).as_bool() {
                return None;
            }
            let mut s = Screen { width: m.dmPelsWidth, height: m.dmPelsHeight, hz: m.dmDisplayFrequency, max_hz: m.dmDisplayFrequency };
            let mut i = 0;
            while EnumDisplaySettingsW(PCWSTR::null(), ENUM_DISPLAY_SETTINGS_MODE(i), &mut m).as_bool() {
                i += 1;
                if m.dmPelsWidth == s.width && m.dmPelsHeight == s.height {
                    s.max_hz = s.max_hz.max(m.dmDisplayFrequency);
                }
            }
            Some(s)
        }
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain([0]).collect()
    }

    fn drive(folder: &Path) -> GameDrive {
        let mut free = 0u64;
        let w = wide(folder.as_os_str());
        let free_gb = unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut free), None, None) }.ok().map(|_| free / 1_073_741_824);
        GameDrive { folder: folder.display().to_string(), free_gb, ssd: ssd(folder) }
    }

    /// Whether the drive has no seek time (an SSD). Opens the drive with no access rights at all.
    fn ssd(folder: &Path) -> Option<bool> {
        let text = folder.to_str()?;
        let b = text.as_bytes();
        if b.len() < 2 || !b[0].is_ascii_alphabetic() || b[1] != b':' {
            return None;
        }
        let dev = wide(std::ffi::OsStr::new(&format!(r"\\.\{}:", b[0] as char)));
        unsafe {
            let h = CreateFileW(PCWSTR(dev.as_ptr()), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None).ok()?;
            let q = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceSeekPenaltyProperty, QueryType: PropertyStandardQuery, ..Default::default() };
            let mut d = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
            let mut got = 0u32;
            let r = DeviceIoControl(
                h,
                IOCTL_STORAGE_QUERY_PROPERTY,
                Some(&q as *const _ as *const _),
                std::mem::size_of_val(&q) as u32,
                Some(&mut d as *mut _ as *mut _),
                std::mem::size_of_val(&d) as u32,
                Some(&mut got),
                None,
            );
            let _ = CloseHandle(h);
            r.ok()?;
            Some(!d.IncursSeekPenalty)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn detect(_game: Option<&Path>) -> Pc {
        Pc { threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0), ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(vendor: &str, name: &str, vram_gb: u64, w: u32, h: u32) -> Pc {
        let vram_mb = vram_gb * 1024 - 150;
        Pc { gpus: vec![Gpu { name: name.into(), vendor: vendor.into(), vram_mb, integrated: integrated(vendor, vram_mb), driver: None }], threads: 16, screen: Some(Screen { width: w, height: h, hz: 144, max_hz: 144 }), ..Default::default() }
    }

    fn value(pc: &Pc, setting: &str) -> String {
        game_settings(pc).into_iter().find(|r| r.setting == setting).unwrap().value
    }

    #[test]
    fn upscaler_follows_the_card() {
        for (v, n, want) in [("nvidia", "NVIDIA GeForce RTX 4070", "DLSS"), ("nvidia", "NVIDIA GeForce GTX 1080 Ti", "CIG TSR"), ("amd", "AMD Radeon RX 9070 XT", "AMD FSR"), ("intel", "Intel(R) Arc(TM) A770 Graphics", "CIG TSR")] {
            assert_eq!(value(&pc(v, n, 12, 2560, 1440), "Upscaling technique"), want, "{n}");
        }
    }

    #[test]
    fn video_memory_and_screen_change_the_advice() {
        let small = pc("nvidia", "NVIDIA GeForce RTX 3060 Ti", 8, 3840, 2160);
        assert_eq!((value(&small, "Upscaling quality").as_str(), value(&small, "Textures quality").as_str(), value(&small, "Planet volumetric clouds").as_str()), ("Performance", "Medium", "Low"));
        let big = pc("nvidia", "NVIDIA GeForce RTX 4090", 24, 3840, 2160);
        assert_eq!((value(&big, "Upscaling quality").as_str(), value(&big, "Textures quality").as_str()), ("Quality", "Very High"));
        assert!(game_settings(&Pc::default()).is_empty());
    }

    #[test]
    fn laptop_uses_the_separate_card() {
        let mut p = pc("nvidia", "NVIDIA GeForce RTX 4060 Laptop GPU", 8, 1920, 1080);
        p.gpus.insert(0, Gpu { name: "AMD Radeon(TM) Graphics".into(), vendor: "amd".into(), vram_mb: 512, integrated: integrated("amd", 512), driver: None });
        assert_eq!(p.main_gpu().unwrap().vendor, "nvidia");
        assert!(p.gpus[0].integrated && !p.gpus[1].integrated);
    }

    #[test]
    fn driver_numbers() {
        assert_eq!(driver_name("nvidia", (32 << 48) | (15 << 16) | 6094), "560.94");
        assert_eq!(driver_name("nvidia", (32 << 48) | (15 << 16) | 9), "500.09");
        assert_eq!(driver_name("amd", (32 << 48) | (12011 << 16) | 1036), "32.0.12011.1036");
    }

    #[test]
    fn windows_choice_keeps_other_parts() {
        assert_eq!(with_high_performance(None), "GpuPreference=2;");
        assert_eq!(with_high_performance(Some("SwapEffectUpgradeEnable=1;GpuPreference=1;")), "SwapEffectUpgradeEnable=1;GpuPreference=2;");
        assert!(prefers_high(Some("SwapEffectUpgradeEnable=1;GpuPreference=2;")) && !prefers_high(Some("GpuPreference=0;")) && !prefers_high(None));
        let out = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\DirectX\\UserGpuPreferences\r\n    C:\\Program Files\\Roberts Space Industries\\StarCitizen\\LIVE\\Bin64\\StarCitizen.exe    REG_SZ    GpuPreference=2;\r\n\r\n";
        assert_eq!(boost::parse_reg(out).as_deref(), Some("GpuPreference=2;"));
        assert_eq!(boost::parse_reg("    AutoGameModeEnabled    REG_DWORD    0x1\r\n").as_deref(), Some("0x1"));
    }

    #[test]
    fn notes_flag_what_needs_fixing() {
        let mut p = pc("amd", "AMD Radeon RX 7800 XT", 16, 2560, 1440);
        p.ram_mb = 16 * 1024 - 200;
        p.page_file_mb = Some(2048);
        p.page_file_auto = Some(false);
        p.screen.as_mut().unwrap().hz = 60;
        p.game = Some(GameDrive { folder: "D:\\x".into(), free_gb: Some(8), ssd: Some(false) });
        assert!(pc_notes(&p).iter().all(|n| !n.ok), "{:?}", pc_notes(&p));
        p.page_file_auto = Some(true);
        assert!(pc_notes(&p).iter().find(|n| n.label == "Page file").unwrap().ok);
    }
}
