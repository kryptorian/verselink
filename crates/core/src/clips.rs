//! Finds the video the player's own recorder saved (NVIDIA Instant Replay, AMD Instant Replay or
//! Xbox Game Bar), to show it next to a black box replay. Only file names, dates and lengths are
//! looked at, and only in the recorder's folder. The app never records a video; moving or deleting is in footage.rs.

use std::{
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

pub const RECORDERS: [&str; 5] = ["auto", "nvidia", "amd", "gamebar", "off"];
const EXTS: [&str; 4] = ["mp4", "mkv", "mov", "webm"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub on: bool,
    /// Also heavy damage and injuries, not only deaths and going down.
    pub damage: bool,
    /// What happens with a death, a crash and the like: "save" (saved by itself), "ask" (waits until the player saves
    /// it, and is forgotten when the app closes) or "off" (only what the player saves by hand).
    pub auto: String,
    /// Right after it is saved: "open" (deaths open by themselves, the rest ask), "card" or "off".
    pub after: String,
    /// Which recorder the player uses, see RECORDERS.
    pub recorder: String,
    /// Where it saves, if not in the usual place.
    pub folder: String,
    /// The copilot reminds the player to press their recorder's hotkey.
    pub remind: bool,
    /// The recorder's own "save replay" shortcut, such as "Ctrl+Shift+S" ("" = not set). When the
    /// player presses it, the black box saves the same minute.
    pub replay_key: String,
    /// "Save the last minute" in the app also presses that shortcut, once.
    pub press_key: bool,
    /// The player's own folder for footage ("" = "VerseLink footage" in Videos), see footage.rs.
    pub library: String,
    /// What happens to new videos: footage::COLLECT.
    pub collect: String,
    /// Only videos from this moment on are gathered by themselves.
    pub collect_since: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { on: true, damage: true, auto: "save".into(), after: "open".into(), recorder: "auto".into(), folder: String::new(), remind: true, replay_key: String::new(), press_key: true, library: String::new(), collect: "leave".into(), collect_since: 0 }
    }
}

impl Settings {
    pub fn check(&self) -> Result<(), String> {
        if !RECORDERS.contains(&self.recorder.as_str()) || !["open", "card", "off"].contains(&self.after.as_str()) || !["save", "ask", "off"].contains(&self.auto.as_str()) || !crate::footage::COLLECT.contains(&self.collect.as_str()) {
            return Err("Bad request".into());
        }
        if !self.folder.is_empty() && !Path::new(&self.folder).is_dir() {
            return Err("That video folder doesn't exist.".into());
        }
        if !self.replay_key.is_empty() && !is_shortcut(&self.replay_key) {
            return Err("Use Ctrl, Alt or Shift with a key, or an F key, so normal typing never saves anything.".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub name: String,
    #[serde(skip)]
    pub path: PathBuf,
    /// When the video ends, as far as the file tells (see `ended`).
    pub end_ms: i64,
    /// Length in milliseconds, when the file says it.
    pub dur_ms: Option<i64>,
    /// In the player's own footage folder, under whatever name they gave it.
    pub own: bool,
    /// Gathered, renamed or cut here, so it counts whatever it is called.
    #[serde(skip)]
    pub mine: bool,
    /// Saved from a replay with the stats on it. Never taken for a replay's own video.
    pub stats: bool,
}

/// A key combination that normal typing and flying don't hit: an F key, or something with a modifier.
fn is_shortcut(k: &str) -> bool {
    let k = k.to_ascii_lowercase();
    let parts: Vec<&str> = k.split('+').collect();
    let (key, mods) = parts.split_last().unwrap();
    let f_key = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=24).contains(&n));
    k.len() <= 40
        && !key.is_empty()
        && key.bytes().all(|c| c.is_ascii_alphanumeric())
        && !["ctrl", "alt", "shift"].contains(key)
        && mods.iter().all(|m| ["ctrl", "alt", "shift"].contains(m))
        && (f_key || !mods.is_empty())
}

/// A key that no keyboard has and the game doesn't use (F13 to F24, alone): the only kind the app may press while
/// the game is in front, because the game gets the press too.
pub fn unused(k: &str) -> bool {
    k.strip_prefix(['F', 'f']).and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (13..=24).contains(&n))
}

/// "Ctrl+Shift+S" as the copilot says it.
pub fn spoken(k: &str) -> String {
    k.replace("Ctrl", "Control").replace('+', " ")
}

/// Where videos can be: the Videos folder, and the folders set in the recorders' own programs.
#[derive(Debug, Clone, Default)]
pub struct Places {
    pub videos: Option<PathBuf>,
    pub amd: Option<PathBuf>,
    pub nvidia: Option<PathBuf>,
}

impl Places {
    /// This PC's places. The recorders' settings are read again at most every 30 s.
    pub fn now() -> Self {
        static KNOWN: Mutex<Option<(Instant, Places)>> = Mutex::new(None);
        let mut k = KNOWN.lock().unwrap();
        if let Some((_, p)) = k.as_ref().filter(|(t, _)| t.elapsed() < Duration::from_secs(30)) {
            return p.clone();
        }
        let p = Places { videos: dirs::video_dir(), amd: amd_folder(), nvidia: nvidia_folder() };
        *k = Some((Instant::now(), p.clone()));
        p
    }
}

/// The save folder set in AMD Software. AMD doesn't document this value, so it is only a hint next
/// to the usual folder.
fn amd_folder() -> Option<PathBuf> {
    as_folder(&crate::boost::reg_text(r"HKCU\Software\AMD\DVR", "CaptureFileOutput")?)
}

/// The same for NVIDIA: UTF-16 text, which `reg query` shows as hex digits.
fn nvidia_folder() -> Option<PathBuf> {
    as_folder(&utf16_hex(&crate::boost::reg_text(r"HKCU\Software\NVIDIA Corporation\Global\ShadowPlay\NVSPCAPS", "DefaultPathW")?)?)
}

fn utf16_hex(hex: &str) -> Option<String> {
    let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect::<Option<_>>()?;
    let wide: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16(&wide).ok()
}

/// A folder as a setting writes it, with "%USERPROFILE%" and the like filled in.
fn as_folder(text: &str) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"');
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, name, after)) = rest.split_once('%').and_then(|(b, r)| r.split_once('%').map(|(n, a)| (b, n, a))) {
        out += before;
        out += &std::env::var(name).ok()?;
        rest = after;
    }
    out += rest;
    (!out.is_empty()).then(|| PathBuf::from(out))
}

fn is_game(name: &str) -> bool {
    name.to_lowercase().replace([' ', '_', '-'], "").contains("starcitizen")
}

/// The folders to look in: the one the player chose, else where their recorder saves.
pub fn folders(s: &Settings, places: &Places) -> Vec<PathBuf> {
    if s.recorder == "off" {
        return vec![];
    }
    let mut out = vec![];
    if !s.folder.is_empty() {
        out.push(PathBuf::from(&s.folder));
    }
    // With a folder of the player's own, the usual places are left alone. The one set in the recorder's
    // program still counts: videos are there, whatever was chosen here.
    let videos = places.videos.as_ref().filter(|_| s.folder.is_empty() || !Path::new(&s.folder).is_dir());
    let want = |r: &str| s.recorder == "auto" || s.recorder == r;
    if want("nvidia") {
        // One folder per game; "Desktop" when it recorded the whole screen.
        for root in places.nvidia.iter().chain(videos) {
            for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if e.path().is_dir() && (is_game(&n) || n == "Desktop") {
                    out.push(e.path());
                }
            }
        }
    }
    if want("amd") {
        out.extend(places.amd.clone());
        out.extend(videos.map(|v| v.join("Radeon ReLive")));
    }
    if want("gamebar") {
        out.extend(videos.map(|v| v.join("Captures")));
    }
    if s.recorder == "auto" && cfg!(target_os = "linux") {
        // OBS and GPU Screen Recorder save replays in the Videos folder itself. Not the folders in
        // it (see scan): those are the player's other videos.
        out.extend(videos.cloned());
    }
    let mut seen: Vec<String> = vec![];
    out.retain(|p| {
        let k = p.to_string_lossy().trim_end_matches(['/', '\\']).to_lowercase();
        let new = !seen.contains(&k);
        seen.push(k);
        new && p.is_dir()
    });
    out
}

pub fn id_of(p: &Path) -> String {
    format!("{:016x}", p.to_string_lossy().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)))
}

/// "Save replay" videos, by the names AMD, NVIDIA and OBS give them.
fn is_save(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("replay") || n.contains(".dvr")
}

/// When the picture in a video ends. An ordinary recording ends when its file is finished. A saved
/// replay ends when the player pressed the key: that is when the file was made, and writing it can
/// take many seconds more.
fn ended(name: &str, m: &std::fs::Metadata) -> i64 {
    let ms = |t: std::io::Result<std::time::SystemTime>| t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64);
    let done = ms(m.modified()).unwrap_or(0);
    // A copied file is newer than its date: then the date is all there is.
    ms(m.created()).filter(|made| is_save(name) && (0..120_000).contains(&(done - made))).unwrap_or(done)
}

/// Videos in these folders and up to two folders deeper, newest first (at most 300).
pub fn scan(dirs: &[PathBuf]) -> Vec<Clip> {
    let mut out: Vec<Clip> = vec![];
    let mut look = |dir: &Path, deeper: &mut Vec<PathBuf>| {
        // Game Bar puts every program's videos in one folder: only the game's.
        let mixed = dir.file_name().is_some_and(|n| n == "Captures");
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                deeper.push(p);
                continue;
            }
            if !p.extension().and_then(|x| x.to_str()).is_some_and(|x| EXTS.contains(&x.to_ascii_lowercase().as_str())) || (mixed && !is_game(&name)) {
                continue;
            }
            let end_ms = ended(&name, &m);
            out.push(Clip { id: id_of(&p), name, path: p, end_ms, dur_ms: None, own: false, mine: false, stats: false });
        }
    };
    let whole = dirs::video_dir();
    for d in dirs {
        let mut sub = vec![];
        look(d, &mut sub);
        if whole.as_ref() == Some(d) && cfg!(target_os = "linux") {
            continue;
        }
        for s in sub {
            let mut deeper = vec![];
            look(&s, &mut deeper);
            for d in deeper {
                look(&d, &mut vec![]);
            }
        }
    }
    out.sort_by_key(|c| -c.end_ms);
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| seen.insert(c.id.clone()));
    out.truncate(300);
    out
}

/// The clip that shows `at_ms`. With `by_hand` the player saved the replay and the video together:
/// then a video from anywhere in that minute belongs to it, however short it is.
pub fn best(clips: &[Clip], at_ms: i64, by_hand: bool) -> Option<Clip> {
    let (before, after) = if by_hand { (60_000, 60_000) } else { (3_000, 8_000) };
    clips
        .iter()
        .filter(|c| c.end_ms >= at_ms - before && c.end_ms <= at_ms + 25 * 60_000)
        .filter(|c| c.from_recorder() && !c.stats)
        .map(Clip::measured)
        .filter(|c| !c.being_written() && (-before..=after).contains(&c.off(at_ms)))
        // The whole video before a piece that was cut out of it.
        .min_by_key(|c| (c.off(at_ms).abs(), c.name.contains(" cut"), (c.end_ms - at_ms).abs()))
        .map(|c| if by_hand { c.saved_at(at_ms) } else { c })
}

impl Clip {
    /// Recorders put the date in the name, or the game's name in it or on the folder. Anything else
    /// ("out.mp4") is some other program's, and is only shown when the player picks it.
    pub fn from_recorder(&self) -> bool {
        self.mine || self.name.bytes().filter(u8::is_ascii_digit).count() >= 6 || is_game(&self.name) || self.path.parent().and_then(Path::file_name).is_some_and(|n| is_game(&n.to_string_lossy()))
    }

    /// Star Citizen's, by its name or its folder's.
    pub fn of_the_game(&self) -> bool {
        is_game(&self.name) || self.path.parent().and_then(Path::file_name).is_some_and(|n| is_game(&n.to_string_lossy()))
    }

    /// Finished: an MP4 has its length, and nothing was written for a few seconds.
    pub fn settled(&self) -> bool {
        let mp4 = self.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4") || e.eq_ignore_ascii_case("mov"));
        (self.dur_ms.is_some() || !mp4) && std::fs::metadata(&self.path).and_then(|m| m.modified()).ok().is_some_and(|t| t.elapsed().map_or(true, |e| e > Duration::from_secs(3)))
    }

    /// With its length read from the file.
    pub fn measured(&self) -> Clip {
        Clip { dur_ms: duration_ms(&self.path), ..self.clone() }
    }

    /// How far the moment lies outside the video: 0 = it's in it, negative = the video ended before.
    pub fn off(&self, at_ms: i64) -> i64 {
        let start = self.end_ms - self.dur_ms.unwrap_or(60_000);
        if start > at_ms { start - at_ms } else { (self.end_ms - at_ms).min(0) }
    }

    /// Lined up with a replay the player saved at `at_ms` with the same press: the picture can't be
    /// from after it, the file was only finished later.
    pub fn saved_at(mut self, at_ms: i64) -> Clip {
        if is_save(&self.name) && (0..120_000).contains(&(self.end_ms - at_ms)) {
            self.end_ms = at_ms;
        }
        self
    }

    pub fn covers(&self, at_ms: i64) -> bool {
        self.end_ms >= at_ms - 3_000 && self.end_ms - self.dur_ms.unwrap_or(60_000) <= at_ms + 3_000
    }

    /// The recorder isn't done: an MP4 gets its length written last. Only for a file changed just now.
    pub fn being_written(&self) -> bool {
        let mp4 = self.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4") || e.eq_ignore_ascii_case("mov"));
        mp4 && self.dur_ms.is_none() && std::fs::metadata(&self.path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|e| e < Duration::from_secs(10))
    }
}

/// How far back "Save the last minute" looks for a video the player just saved with their recorder.
pub const JUST_SAVED_MS: i64 = 5 * 60_000;

/// The newest video, if the player's recorder saved it in the last few minutes.
pub fn just_saved(clips: &[Clip], now_ms: i64) -> Option<Clip> {
    clips.iter().filter(|c| c.from_recorder() && !c.stats).max_by_key(|c| c.end_ms).filter(|c| (-3_000..=JUST_SAVED_MS).contains(&(now_ms - c.end_ms))).map(Clip::measured)
}

/// Length of an MP4 or MOV, from its "mvhd" record. None for other files or a damaged one.
pub fn duration_ms(p: &Path) -> Option<i64> {
    let mut f = std::fs::File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    let find = |f: &mut std::fs::File, mut at: u64, end: u64, want: &[u8; 4]| -> Option<(u64, u64)> {
        for _ in 0..200 {
            if at + 8 > end {
                return None;
            }
            f.seek(SeekFrom::Start(at)).ok()?;
            let mut h = [0u8; 16];
            f.read_exact(&mut h[..8]).ok()?;
            let mut size = u32::from_be_bytes(h[..4].try_into().unwrap()) as u64;
            let mut head = 8;
            if size == 1 {
                f.read_exact(&mut h[8..]).ok()?;
                size = u64::from_be_bytes(h[8..].try_into().unwrap());
                head = 16;
            } else if size == 0 {
                size = end - at;
            }
            if size < head {
                return None;
            }
            if &h[4..8] == want {
                return Some((at + head, at.checked_add(size)?.min(end)));
            }
            at = at.checked_add(size)?;
        }
        None
    };
    let (a, b) = find(&mut f, 0, len, b"moov")?;
    let (a, _) = find(&mut f, a, b, b"mvhd")?;
    f.seek(SeekFrom::Start(a)).ok()?;
    let mut d = [0u8; 32];
    f.read_exact(&mut d).ok()?;
    let u32_at = |i: usize| u32::from_be_bytes(d[i..i + 4].try_into().unwrap()) as u64;
    let (scale, dur) = if d[0] == 1 { (u32_at(20), u64::from_be_bytes(d[24..32].try_into().unwrap())) } else { (u32_at(12), u32_at(16)) };
    (scale > 0 && dur > 0 && dur / scale < 48 * 3600).then(|| (dur * 1000 / scale) as i64)
}

pub fn content_type(name: &str) -> &'static str {
    match Path::new(name).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        _ => "video/mp4",
    }
}

/// "bytes=5-" and friends, as (first, last) within `len`. None: not a range this server serves.
pub fn range(header: &str, len: u64) -> Option<(u64, u64)> {
    let (a, b) = header.strip_prefix("bytes=")?.split_once('-')?;
    let last = len.checked_sub(1)?;
    let r = if a.is_empty() {
        (len.saturating_sub(b.parse().ok()?), last)
    } else {
        (a.parse().ok()?, if b.is_empty() { last } else { b.parse::<u64>().ok()?.min(last) })
    };
    (r.0 <= r.1).then_some(r)
}

/// Opens a video in the player's own video program, or shows it in its folder.
pub fn open(p: &Path, folder: bool) -> Result<(), String> {
    let mut c = if cfg!(windows) {
        let mut c = std::process::Command::new("explorer.exe");
        if folder {
            // Explorer wants /select, and the path as one argument.
            let mut a = std::ffi::OsString::from("/select,");
            a.push(p);
            c.arg(a);
        } else {
            c.arg(p);
        }
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(if folder { p.parent().unwrap_or(p) } else { p });
        crate::system_libraries(&mut c);
        c
    };
    c.spawn().map(|_| ()).map_err(|e| format!("Couldn't open it: {e}"))
}

/// Windows' own window to pick a folder. None: closed without picking.
pub fn pick_folder() -> Result<Option<PathBuf>, String> {
    pick(None).map(|l| l.into_iter().next())
}

/// The same for files, several at once: what they are called, and their endings ("*.mp3;*.ogg").
pub fn pick_files(what: &str, endings: &str) -> Result<Vec<PathBuf>, String> {
    pick(Some((what, endings)))
}

/// Folders without `files`. Nothing: closed without picking.
#[cfg(windows)]
fn pick(files: Option<(&str, &str)>) -> Result<Vec<PathBuf>, String> {
    use windows::{
        core::HSTRING,
        Win32::{
            System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
            UI::{
                Shell::{Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH},
                WindowsAndMessaging::GetForegroundWindow,
            },
        },
    };
    let ask = || -> windows::core::Result<Vec<PathBuf>> {
        unsafe {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let extra = if files.is_some() { FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST } else { FOS_PICKFOLDERS };
            d.SetOptions(d.GetOptions()? | extra | FOS_FORCEFILESYSTEM)?;
            if let Some((what, endings)) = files {
                let (what, endings) = (HSTRING::from(what), HSTRING::from(endings));
                d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: windows::core::PCWSTR(what.as_ptr()), pszSpec: windows::core::PCWSTR(endings.as_ptr()) }])?;
            }
            // Closing the window without picking is an error to Windows.
            if d.Show(Some(GetForegroundWindow())).is_err() {
                return Ok(Vec::new());
            }
            let (all, mut out) = (d.GetResults()?, Vec::new());
            for i in 0..all.GetCount()? {
                let name = all.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                out.extend(name.to_string().ok().map(PathBuf::from));
                CoTaskMemFree(Some(name.0 as _));
            }
            Ok(out)
        }
    };
    // On a thread of its own: Windows ties this window to the thread's set-up.
    std::thread::scope(|s| {
        s.spawn(|| {
            let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            let r = ask();
            if ready {
                unsafe { CoUninitialize() };
            }
            r
        })
        .join()
    })
    .map_err(|_| "Couldn't open the window to pick from.".to_owned())?
    .map_err(|e| format!("Couldn't open the window to pick from: {}", e.message()))
}

#[cfg(not(windows))]
fn pick(_: Option<(&str, &str)>) -> Result<Vec<PathBuf>, String> {
    Err("Type the folder instead.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mp4(secs: u32) -> Vec<u8> {
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&(secs * 1000).to_be_bytes());
        let atom = |k: &[u8; 4], body: &[u8]| [&(body.len() as u32 + 8).to_be_bytes()[..], k, body].concat();
        [atom(b"ftyp", b"isom0000"), atom(b"mdat", &[7; 500]), atom(b"moov", &atom(b"mvhd", &mvhd))].concat()
    }

    #[test]
    fn finds_the_clip_that_covers_the_moment() {
        let v = std::env::temp_dir().join(format!("scdash-clips-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&v);
        let put = |rel: &str, secs: u32, end_s: u64| {
            let p = v.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, mp4(secs)).unwrap();
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(end_s)).unwrap();
        };
        put("Star Citizen/Star Citizen 1.DVR.mp4", 60, 1_000_020);
        put("Star Citizen/late.mp4", 20, 1_000_100);
        put("Radeon ReLive/Star Citizen/r.mp4", 60, 2_000_010);
        put("Captures/Star Citizen 3.mp4", 30, 3_000_010);
        put("Captures/Notepad.mp4", 30, 3_000_005);
        put("Holiday/beach.mp4", 60, 1_000_005);
        put("Holiday/2026.12.23-15.16.mp4", 60, 1_000_006);
        let places = Places { videos: Some(v.clone()), ..Default::default() };
        let s = |r: &str| Settings { recorder: r.into(), ..Default::default() };
        let at = |r: &str, t: i64| best(&scan(&folders(&s(r), &places)), t * 1000, false).map(|c| c.name);
        // On Linux "auto" takes in the whole folder.
        assert_eq!(at(if cfg!(target_os = "linux") { "nvidia" } else { "auto" }, 1_000_000).as_deref(), Some("Star Citizen 1.DVR.mp4"));
        assert_eq!(at("nvidia", 2_000_000), None);
        assert_eq!(at("amd", 2_000_000).as_deref(), Some("r.mp4"));
        assert_eq!(at("gamebar", 3_000_000).as_deref(), Some("Star Citizen 3.mp4"));
        assert_eq!(at("off", 1_000_000), None);
        // Saved long before, or too long after for its length.
        assert_eq!(at("nvidia", 1_000_060), None);
        assert_eq!(at("nvidia", 999_000), None);
        let own = Settings { folder: v.join("Holiday").display().to_string(), ..s("amd") };
        assert_eq!(best(&scan(&folders(&own, &Places::default())), 1_000_000_000, false).map(|c| (c.name, c.dur_ms)), Some(("2026.12.23-15.16.mp4".into(), Some(60_000))), "not a video of some other program");
        // AMD Software set to another folder, with a folder per game; the usual one is still looked at.
        put("other drive/Radeon ReLive/Star Citizen/Star Citizen_replay_2026.12.23-15.16.mp4", 60, 4_000_000);
        let moved = Places { amd: Some(v.join("other drive/Radeon ReLive")), ..places.clone() };
        let clips = scan(&folders(&s("amd"), &moved));
        assert_eq!(clips.len(), 2);
        // Saved with the recorder first, then in the app 40 s later: that is the one.
        assert_eq!(just_saved(&clips, 4_000_040_000).map(|c| (c.name, c.dur_ms)), Some(("Star Citizen_replay_2026.12.23-15.16.mp4".into(), Some(60_000))));
        assert_eq!(just_saved(&clips, 4_000_000_000 + JUST_SAVED_MS + 1), None);
        // A video that is still being written has no length yet.
        std::fs::write(v.join("Radeon ReLive/new.mp4"), [0u8; 50]).unwrap();
        assert!(scan(&folders(&s("amd"), &places))[0].measured().being_written());
        let _ = std::fs::remove_dir_all(&v);
    }

    #[test]
    fn the_recorders_own_folder_always_counts() {
        let v = std::env::temp_dir().join(format!("scdash-places-{}", std::process::id()));
        for d in ["Mine", "AMD", "Videos/Radeon ReLive"] {
            std::fs::create_dir_all(v.join(d)).unwrap();
        }
        let places = Places { amd: Some(v.join("AMD")), videos: Some(v.join("Videos")), ..Default::default() };
        let at = |folder: &str| folders(&Settings { recorder: "amd".into(), folder: if folder.is_empty() { String::new() } else { v.join(folder).display().to_string() }, ..Default::default() }, &places).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(at("Mine"), ["Mine", "AMD"]);
        assert_eq!(at("gone"), ["AMD", "Radeon ReLive"], "a folder that is gone doesn't hide the rest");
        assert_eq!(at(""), ["AMD", "Radeon ReLive"]);
        let _ = std::fs::remove_dir_all(&v);
    }

    #[test]
    fn a_short_video_saved_with_the_replay_is_found() {
        let v = std::env::temp_dir().join(format!("scdash-short-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&v);
        std::fs::create_dir_all(&v).unwrap();
        // 4 seconds long; the file was finished 20 s after the press.
        let (p, now) = (v.join("Star Citizen_replay_2026.12.26-02.30.mp4"), std::time::SystemTime::now());
        std::fs::write(&p, mp4(4)).unwrap();
        let date = |s: u64| std::fs::File::options().write(true).open(&p).unwrap().set_modified(now + Duration::from_secs(s)).unwrap();
        date(20);
        let ms = |t: std::time::SystemTime| t.duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let press = ms(now);
        let found = |at: i64, by_hand: bool| best(&scan(&[v.clone()]), at, by_hand);
        let c = found(press, true).unwrap();
        // A file's own time can be a few milliseconds behind the clock.
        assert!((c.end_ms - press).abs() < 1_000 && c.off(press).abs() < 1_000, "ends at the press, not when the file was done: {} ms, off {}", c.end_ms - press, c.off(press));
        assert!(found(press, false).is_some());
        // The file's making says nothing here (it was copied): still the one, up to a minute off.
        let copied = Clip { end_ms: press + 20_000, ..scan(&[v.clone()])[0].clone() };
        assert_eq!(best(&[copied.clone()], press, true).map(|c| c.end_ms), Some(press));
        assert_eq!(best(&[copied.clone()], press, false), None, "16 s after a death shows nothing of it");
        // Saved with the recorder half a minute before the app: that minute is in the replay.
        assert!(best(&[Clip { end_ms: press - 30_000, ..copied.clone() }], press, true).is_some());
        assert_eq!(best(&[Clip { end_ms: press - 90_000, ..copied }], press, true), None);
        let _ = std::fs::remove_dir_all(&v);
    }

    #[test]
    fn recorder_settings() {
        assert_eq!(utf16_hex("44003A005C00430000000000").as_deref(), Some("D:\\C"));
        assert_eq!(utf16_hex("zz"), None);
        assert_eq!(as_folder("D:\\Clips"), Some(PathBuf::from("D:\\Clips")));
        assert_eq!(as_folder(" "), None);
        for ok in ["Ctrl+Shift+S", "F10", "Alt+F10", "Ctrl+Numpad0"] {
            assert!(is_shortcut(ok), "{ok}");
        }
        for bad in ["S", "Space", "Ctrl", "Ctrl+", "Ctrl+Shift", "+S", "Win+G", ""] {
            assert!(!is_shortcut(bad), "{bad}");
        }
    }

    #[test]
    fn ranges() {
        assert_eq!(range("bytes=0-", 10), Some((0, 9)));
        assert_eq!(range("bytes=4-99", 10), Some((4, 9)));
        assert_eq!(range("bytes=-3", 10), Some((7, 9)));
        for bad in ["bytes=10-", "bytes=5-2", "items=0-1", "bytes=a-", "bytes=0-1,3-4"] {
            assert_eq!(range(bad, 10), None, "{bad}");
        }
        assert_eq!(range("bytes=0-", 0), None);
    }
}
