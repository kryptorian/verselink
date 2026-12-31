//! The player's own footage: a folder they choose, in which VerseLink can gather new Star Citizen
//! videos by itself, and what they can do with a video: rename, cut, move, delete (to the recycle
//! bin). Files only change when the player asked for it, and nothing leaves this PC.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::clips::{self, Clip, Places, Settings};

/// What happens to new videos: "leave" (they stay with the recorder), "copy" or "move".
pub const COLLECT: [&str; 3] = ["leave", "copy", "move"];

/// Remembers what was gathered or renamed: the old file's id, the new file's, and when the video ends. So nothing
/// comes twice, and a replay keeps its video.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Ledger {
    done: HashMap<String, (String, i64)>,
    /// Videos made here with the stats on them.
    stats: std::collections::HashSet<String>,
}

impl Ledger {
    /// Where this video went. A recorder can use a name again after the first was moved: another end, another video.
    fn went(&self, c: &Clip) -> Option<&str> {
        self.done.get(&c.id).filter(|(_, end)| (end - c.end_ms).abs() < 2_000).map(|(to, _)| to.as_str())
    }
}

pub struct Footage {
    file: PathBuf,
    ledger: Mutex<Ledger>,
    /// The last thing that went wrong while gathering, and which videos to leave alone for a while.
    pub trouble: Mutex<Option<String>>,
    /// How the last recorder test went, for the page.
    pub tested: Mutex<Option<serde_json::Value>>,
    /// When the recorder's shortcut was last pressed, in milliseconds.
    pub key_at: std::sync::atomic::AtomicI64,
    failed: Mutex<HashMap<String, Instant>>,
    /// One change at a time.
    busy: Mutex<()>,
}

/// The folder for the player's footage: theirs, or "VerseLink footage" in Videos.
pub fn library(s: &Settings) -> Option<PathBuf> {
    if s.library.is_empty() { dirs::video_dir().map(|v| v.join("VerseLink footage")) } else { Some(PathBuf::from(&s.library)) }
}

/// A file name from what the player typed: Windows' forbidden signs become spaces.
pub fn file_name(typed: &str) -> Result<String, String> {
    let n: String = typed.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    let n = n.trim_matches(['.', ' ']).chars().take(120).collect::<String>().trim_end().to_owned();
    let base = n.split('.').next().unwrap_or("").to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.as_bytes()[3].is_ascii_digit());
    if n.is_empty() || device { Err("Type another name.".into()) } else { Ok(n) }
}

/// `dir/stem.ext`, or `dir/stem 2.ext` and so on when that is taken.
fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    (1..).map(|i| dir.join(if i == 1 { format!("{stem}.{ext}") } else { format!("{stem} {i}.{ext}") })).find(|p| !p.exists()).unwrap()
}

fn parts(p: &Path) -> (String, String) {
    let t = |x: Option<&std::ffi::OsStr>| x.map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    (t(p.file_stem()), t(p.extension()))
}

/// Gives a file the date its picture ends, by which replays find it.
fn date(p: &Path, end_ms: i64) {
    if let Ok(f) = std::fs::File::options().write(true).open(p) {
        let _ = f.set_modified(UNIX_EPOCH + Duration::from_millis(end_ms.max(0) as u64));
    }
}

fn copy(c: &Clip, dir: &Path) -> Result<PathBuf, String> {
    let (stem, ext) = parts(&c.path);
    let to = free_path(dir, &stem, &ext);
    // Under another name until it is complete, so half a video is never shown.
    let part = to.with_extension(format!("{ext}.part"));
    let done = std::fs::copy(&c.path, &part).map_err(|e| e.to_string()).and_then(|n| {
        let whole = std::fs::metadata(&c.path).map(|m| m.len()).unwrap_or(0);
        if n == whole { std::fs::rename(&part, &to).map_err(|e| e.to_string()) } else { Err("the video was still changing".into()) }
    });
    if let Err(e) = done {
        let _ = std::fs::remove_file(&part);
        return Err(format!("Couldn't copy {}: {e}", c.name));
    }
    date(&to, c.end_ms);
    Ok(to)
}

/// Moves a video into a folder. To another drive that is a copy first, and only then a delete.
fn relocate(c: &Clip, dir: &Path) -> Result<PathBuf, String> {
    let (stem, ext) = parts(&c.path);
    let to = free_path(dir, &stem, &ext);
    if std::fs::rename(&c.path, &to).is_ok() {
        date(&to, c.end_ms);
        return Ok(to);
    }
    let to = copy(c, dir)?;
    std::fs::remove_file(&c.path).map(|_| to.clone()).map_err(|e| {
        let _ = std::fs::remove_file(&to);
        format!("Couldn't move {}: another program may be using it ({e})", c.name)
    })
}

impl Footage {
    pub fn new(data_dir: &Path) -> Self {
        let file = data_dir.join("footage.json");
        let ledger = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { file, ledger: Mutex::new(ledger), trouble: Default::default(), tested: Default::default(), key_at: Default::default(), failed: Default::default(), busy: Default::default() }
    }

    /// The video with this id, also when it was moved, copied or renamed since.
    pub fn find<'a>(&self, id: &str, clips: &'a [Clip]) -> Option<&'a Clip> {
        let l = self.ledger.lock().unwrap();
        let mut id = id;
        for _ in 0..8 {
            if let Some(c) = clips.iter().find(|c| c.id == id) {
                return Some(c);
            }
            id = &l.done.get(id)?.0;
        }
        None
    }

    fn remember(&self, from: &str, to: &str, end_ms: i64) {
        let mut l = self.ledger.lock().unwrap();
        // Renamed later on: what was gathered as `from` is now `to`.
        l.done.values_mut().filter(|v| v.0 == from).for_each(|v| v.0 = to.to_owned());
        l.done.insert(from.to_owned(), (to.to_owned(), end_ms));
        if l.stats.remove(from) {
            l.stats.insert(to.to_owned());
        }
        let tmp = self.file.with_extension("tmp");
        if let Ok(b) = serde_json::to_vec(&*l) {
            let _ = std::fs::write(&tmp, b).and_then(|_| std::fs::rename(&tmp, &self.file));
        }
    }

    /// Every video there is: the player's folder and the recorder's. A video that was copied shows once.
    pub fn all(&self, s: &Settings) -> Vec<Clip> {
        self.all_in(s, &Places::now())
    }

    fn all_in(&self, s: &Settings, places: &Places) -> Vec<Clip> {
        let mut dirs = clips::folders(s, places);
        let lib = library(s).filter(|l| l.is_dir());
        if s.recorder != "off" {
            dirs.extend(lib.clone());
        }
        let mut out = clips::scan(&dirs);
        let ids: std::collections::HashSet<String> = out.iter().map(|c| c.id.clone()).collect();
        let l = self.ledger.lock().unwrap();
        let known: std::collections::HashSet<&str> = l.done.values().map(|v| v.0.as_str()).collect();
        for c in &mut out {
            c.own = lib.as_ref().is_some_and(|l| c.path.starts_with(l));
            c.stats = l.stats.contains(&c.id);
            c.mine = c.own || known.contains(c.id.as_str());
        }
        out.retain(|c| c.mine || l.went(c).is_none_or(|to| !ids.contains(to)));
        out
    }

    /// Gathers the videos the recorder finished since the player chose it. Answers (old id, new id).
    pub fn gather(&self, s: &Settings) -> Vec<(String, String)> {
        self.gather_in(s, &Places::now())
    }

    fn gather_in(&self, s: &Settings, places: &Places) -> Vec<(String, String)> {
        if s.collect == "leave" || s.recorder == "off" {
            return vec![];
        }
        let mut out = vec![];
        for c in self.all_in(s, places) {
            if c.mine || c.end_ms < s.collect_since || !c.of_the_game() || self.ledger.lock().unwrap().went(&c).is_some() || self.failed.lock().unwrap().get(&c.id).is_some_and(|t| t.elapsed() < Duration::from_secs(120)) {
                continue;
            }
            let c = c.measured();
            if !c.settled() {
                continue;
            }
            match self.bring(&c, s, s.collect == "move") {
                Ok(id) => {
                    *self.trouble.lock().unwrap() = None;
                    out.push((c.id, id));
                }
                Err(e) => {
                    self.failed.lock().unwrap().insert(c.id, Instant::now());
                    *self.trouble.lock().unwrap() = Some(e);
                }
            }
        }
        out
    }

    /// Puts one video in the player's folder. Answers its new id.
    pub fn bring(&self, c: &Clip, s: &Settings, and_delete: bool) -> Result<String, String> {
        let _one = self.busy.lock().unwrap();
        let dir = library(s).ok_or("Choose a folder for your footage first.")?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("Your footage folder can't be used: {e}"))?;
        let to = clips::id_of(&if and_delete { relocate(c, &dir)? } else { copy(c, &dir)? });
        self.remember(&c.id, &to, c.end_ms);
        Ok(to)
    }

    pub fn rename(&self, c: &Clip, name: &str) -> Result<String, String> {
        let _one = self.busy.lock().unwrap();
        let (stem, ext) = parts(&c.path);
        let name = file_name(name)?;
        let name = name.strip_suffix(&format!(".{ext}")).unwrap_or(&name);
        if name == stem {
            return Ok(c.id.clone());
        }
        let dir = c.path.parent().ok_or("That folder is gone.")?;
        let to = dir.join(format!("{name}.{ext}"));
        // Only capitals changed: Windows sees the same file.
        if to.exists() && name.to_lowercase() != stem.to_lowercase() {
            return Err("There is a video with this name already.".into());
        }
        std::fs::rename(&c.path, &to).map_err(|e| format!("Couldn't rename it: another program may be using it ({e})"))?;
        date(&to, c.end_ms);
        let id = clips::id_of(&to);
        self.remember(&c.id, &id, c.end_ms);
        Ok(id)
    }

    /// Where a video with the stats on it goes: the player's folder, named after the video it was made from.
    pub fn stats_path(&self, c: &Clip, s: &Settings, ext: &str) -> Result<PathBuf, String> {
        let dir = library(s).ok_or("Choose a folder for your footage first.")?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("Your footage folder can't be used: {e}"))?;
        Ok(free_path(&dir, &format!("{} with stats", parts(&c.path).0), ext))
    }

    /// Finishes a video the replay page recorded into `part`: an ordinary MP4 with its length in it. Answers its id.
    pub fn finish(&self, part: &Path, to: &Path) -> Result<String, String> {
        let _one = self.busy.lock().unwrap();
        let tidy = part.with_extension("tidy");
        if to.extension().is_some_and(|e| e == "mp4") && crate::mp4cut::cut(part, &tidy, 0, i32::MAX as i64).is_ok() {
            let _ = std::fs::remove_file(part);
            std::fs::rename(&tidy, to)
        } else {
            let _ = std::fs::remove_file(&tidy);
            std::fs::rename(part, to)
        }
        .map_err(|e| format!("Couldn't save it: {e}"))?;
        let id = clips::id_of(to);
        self.ledger.lock().unwrap().stats.insert(id.clone());
        self.remember(&id, &id, 0);
        Ok(id)
    }

    /// A new video with only this piece; the old one stays. Answers its id and where it really starts.
    pub fn cut(&self, c: &Clip, from_ms: i64, to_ms: i64) -> Result<(String, i64, i64), String> {
        let _one = self.busy.lock().unwrap();
        let whole = c.dur_ms.ok_or("Only MP4 and MOV videos can be cut.")?;
        let (from, to) = (from_ms.max(0), to_ms.min(whole + 1_000));
        if to - from < 200 {
            return Err("Choose a longer piece.".into());
        }
        let (stem, ext) = parts(&c.path);
        let to_file = free_path(c.path.parent().ok_or("That folder is gone.")?, &format!("{stem} cut"), &ext);
        let part = to_file.with_extension(format!("{ext}.part"));
        let r = crate::mp4cut::cut(&c.path, &part, from, to).and_then(|r| std::fs::rename(&part, &to_file).map(|_| r).map_err(|e| format!("Couldn't save it: {e}")));
        let (start, long) = r.inspect_err(|_| { let _ = std::fs::remove_file(&part); })?;
        date(&to_file, c.end_ms - (whole - start - long).max(0));
        let id = clips::id_of(&to_file);
        // Not something to gather again by itself.
        self.remember(&id, &id, 0);
        Ok((id, start, long))
    }
}

/// Free bytes on the drive of a folder, also of one that isn't made yet.
#[cfg(windows)]
pub fn free(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let there = folder.ancestors().find(|p| p.is_dir())?;
    let w: Vec<u16> = there.as_os_str().encode_wide().chain([0]).collect();
    let mut n = 0u64;
    unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(windows::core::PCWSTR(w.as_ptr()), Some(&mut n), None, None) }.ok().map(|_| n)
}

#[cfg(not(windows))]
pub fn free(_: &Path) -> Option<u64> {
    None
}

/// Puts a file in the recycle bin.
#[cfg(windows)]
pub fn recycle(p: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        core::PCWSTR,
        Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW},
    };
    // A list of names, ended by an empty one.
    let from: Vec<u16> = p.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING).0 as u16, ..Default::default() };
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 || op.fAnyOperationsAborted.as_bool() || p.exists() { Err("Couldn't delete it: another program may be using it.".into()) } else { Ok(()) }
}

#[cfg(not(windows))]
pub fn recycle(p: &Path) -> Result<(), String> {
    let mut c = std::process::Command::new("gio");
    c.arg("trash").arg(p);
    crate::system_libraries(&mut c);
    if c.status().is_ok_and(|s| s.success()) { Ok(()) } else { Err("Couldn't put it in the trash. Delete it in your file manager.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(file_name("  My: best/kill?  ").as_deref(), Ok("My best kill"));
        assert_eq!(file_name("..\\..\\x").as_deref(), Ok("x"));
        for bad in ["", " . ", "???", "con", "COM1", "nul.mp4"] {
            assert!(file_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn gathers_once_and_keeps_the_time() {
        let root = std::env::temp_dir().join(format!("scdash-footage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (rec, lib, data) = (root.join("AMD/Star Citizen"), root.join("Mine"), root.join("data"));
        for d in [&rec, &data] {
            std::fs::create_dir_all(d).unwrap();
        }
        let film = include_bytes!("../testdata/small.mp4");
        let put = |name: &str, end_s: u64| {
            std::fs::write(rec.join(name), film).unwrap();
            date(&rec.join(name), end_s as i64 * 1000);
        };
        put("Star Citizen_replay_2026.12.30-23.10.mp4", 2_000);
        put("Star Citizen_replay_2026.12.30-20.00.mp4", 1_000);
        put("Star Citizen_replay_new.part.mp4", 2_001);
        std::fs::write(rec.join("Star Citizen_replay_new.part.mp4"), &film[..500]).unwrap(); // not finished
        let f = Footage::new(&data);
        let places = Places { amd: Some(root.join("AMD")), ..Default::default() };
        let mut s = Settings { recorder: "amd".into(), library: lib.display().to_string(), collect: "copy".into(), collect_since: 1_500_000, ..Default::default() };
        let got = f.gather_in(&s, &places);
        assert_eq!(got.len(), 1);
        assert!(f.gather_in(&s, &places).is_empty() && Footage::new(&data).gather_in(&s, &places).is_empty(), "once, also after a restart");
        let all = f.all_in(&s, &places);
        assert_eq!(all.len(), 3, "the copied one shows once");
        let c = all.iter().find(|c| c.own).unwrap().measured();
        assert_eq!((c.id.as_str(), c.end_ms, c.from_recorder()), (got[0].1.as_str(), 2_000_000, true));
        // Renamed: still the same video, found by time, and not gathered again.
        assert!(f.rename(&c, "a/b").is_ok_and(|id| id != c.id));
        assert!(f.gather_in(&s, &places).is_empty());
        assert!(f.find(&got[0].0, &f.all_in(&s, &places)).is_some_and(|c| c.name == "a b.mp4"), "found by its first name's id");
        let c = f.all_in(&s, &places).into_iter().find(|c| c.own).unwrap().measured();
        assert_eq!((c.name.as_str(), clips::best(std::slice::from_ref(&c), 1_999_000, false).map(|c| c.end_ms)), ("a b.mp4", Some(2_000_000)));
        // Cut: a new video that ends where the piece ends.
        let (id, start, long) = f.cut(&c, 500, 1_500).unwrap();
        let cut = f.all_in(&s, &places).into_iter().find(|c| c.id == id).unwrap().measured();
        assert_eq!(cut.name, "a b cut.mp4");
        assert!((cut.dur_ms.unwrap() - long).abs() < 50 && (cut.end_ms - (c.end_ms - c.dur_ms.unwrap() + start + long)).abs() < 50);
        assert!(f.cut(&c, 1_000, 1_000).is_err());
        // With the stats on it: listed, but never a replay's own video, also under another name.
        let to = f.stats_path(&c, &s, "mp4").unwrap();
        std::fs::write(to.with_extension("part"), include_bytes!("../testdata/pieces.mp4")).unwrap();
        let id = f.finish(&to.with_extension("part"), &to).unwrap();
        let get = |id: &str| f.all_in(&s, &places).into_iter().find(|c| c.id == id).unwrap().measured();
        let made = get(&id);
        assert_eq!((made.name.as_str(), made.stats, made.dur_ms.is_some()), ("a b with stats.mp4", true, true));
        assert!(clips::best(std::slice::from_ref(&made), made.end_ms, true).is_none());
        let id = f.rename(&made, "Shown").unwrap();
        assert!(get(&id).stats && !get(&c.id).stats);
        // Moved: gone from the recorder's folder.
        s.collect = "move".into();
        s.collect_since = 0;
        assert_eq!(f.gather_in(&s, &places).len(), 1);
        assert!(!rec.join("Star Citizen_replay_2026.12.30-20.00.mp4").exists() && lib.join("Star Citizen_replay_2026.12.30-20.00.mp4").exists());
        // The recorder uses the free name again: that is a new video.
        put("Star Citizen_replay_2026.12.30-20.00.mp4", 1_010);
        assert_eq!(f.gather_in(&s, &places).len(), 1);
        assert!(lib.join("Star Citizen_replay_2026.12.30-20.00 2.mp4").exists());
        // A folder that can't be made is told, and nothing is lost.
        std::fs::write(root.join("file"), "x").unwrap();
        put("Star Citizen_replay_2026.12.30-23.30.mp4", 3_000);
        s.library = root.join("file/x").display().to_string();
        assert!(f.gather_in(&s, &places).is_empty() && f.trouble.lock().unwrap().is_some() && rec.join("Star Citizen_replay_2026.12.30-23.30.mp4").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
