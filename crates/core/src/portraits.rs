//! Players' own pictures for the squad radio: made small, kept on this PC, and those of squadmates
//! that came through a squad session. A picture's name is a checksum of what is in it.

use std::{path::{Path, PathBuf}, sync::Mutex};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Pixels across and down.
pub const SIZE: u32 = 384;
/// The most that a squadmate's picture may weigh on its way.
pub const MAX: usize = 160 * 1024;
/// Squadmates remembered; the longest unseen goes first.
const MATES: usize = 200;

/// A picture's name, so nothing that could be a path.
pub fn is_name(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn name_of(jpeg: &[u8]) -> String {
    Sha256::digest(jpeg)[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Any JPEG, PNG or WebP as a small square JPEG. Drawn anew, so nothing hidden in the file
/// (place, camera, or worse) comes along.
pub fn small(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let bad = |_| "That isn't a picture VerseLink can read. Use a JPEG, PNG or WebP file.".to_owned();
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(4096), Some(4096), Some(96 << 20));
    r.limits(limits);
    let img = r.decode().map_err(bad)?;
    if img.width() < 16 || img.height() < 16 {
        return Err("That picture is too small.".into());
    }
    let img = if (img.width(), img.height()) == (SIZE, SIZE) { img } else { img.resize_to_fill(SIZE, SIZE, image::imageops::FilterType::Triangle) };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&img.to_rgb8()).map_err(|e| e.to_string())?;
    if out.len() > MAX { Err("That picture is too detailed. Try another one.".into()) } else { Ok(out) }
}

/// A squadmate whose own picture is, or was, on this PC.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Mate {
    pub handle: String,
    /// Empty while they are blocked: then it isn't kept.
    pub image: String,
    pub blocked: bool,
    pub seen_ms: i64,
}

pub struct Portraits {
    dir: PathBuf,
    mates: Mutex<Vec<Mate>>,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl Portraits {
    pub fn load(dir: &Path) -> Self {
        let dir = dir.join("portraits");
        let mates = std::fs::read(dir.join("squad.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { dir, mates: Mutex::new(mates) }
    }

    fn file(&self, whose: &str, image: &str) -> Option<PathBuf> {
        is_name(image).then(|| self.dir.join(whose).join(format!("{image}.jpg")))
    }

    fn write(&self, whose: &str, image: &str, jpeg: &[u8]) -> Result<(), String> {
        let f = self.file(whose, image).ok_or("Bad picture")?;
        std::fs::create_dir_all(f.parent().unwrap()).and_then(|_| std::fs::write(&f, jpeg)).map_err(|e| format!("Couldn't save the picture: {e}"))
    }

    fn save(&self, mates: &[Mate]) {
        let _ = std::fs::create_dir_all(&self.dir);
        if let Err(e) = std::fs::write(self.dir.join("squad.json"), serde_json::to_vec_pretty(mates).unwrap_or_default()) {
            println!("[portraits] couldn't save the list: {e}");
        }
    }

    /// The player's own picture. Its name comes back.
    pub fn add_own(&self, bytes: &[u8]) -> Result<String, String> {
        let jpeg = small(bytes)?;
        let name = name_of(&jpeg);
        self.write("own", &name, &jpeg)?;
        Ok(name)
    }

    /// Deletes own pictures but the one in use.
    pub fn tidy_own(&self, used: &str) {
        for f in std::fs::read_dir(self.dir.join("own")).into_iter().flatten().flatten() {
            let p = f.path();
            if p.file_stem().and_then(|s| s.to_str()).is_some_and(|n| is_name(n) && n != used) {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    pub fn own(&self, image: &str) -> Option<Vec<u8>> {
        std::fs::read(self.file("own", image)?).ok()
    }

    /// A picture that may be shown here: an own one, or one of a squadmate who isn't blocked.
    pub fn show(&self, image: &str) -> Option<Vec<u8>> {
        self.own(image).or_else(|| self.has(image).then(|| std::fs::read(self.file("squad", image)?).ok()).flatten())
    }

    /// A squadmate's picture is here.
    pub fn has(&self, image: &str) -> bool {
        !image.is_empty() && self.mates.lock().unwrap().iter().any(|m| !m.blocked && m.image == image) && self.file("squad", image).is_some_and(|f| f.exists())
    }

    pub fn blocked(&self, handle: &str) -> bool {
        self.mates.lock().unwrap().iter().any(|m| m.blocked && same(&m.handle, handle))
    }

    /// This squadmate uses this picture now. True if it still has to be fetched.
    pub fn seen(&self, handle: &str, image: &str, now: i64) -> bool {
        if !is_name(image) || self.blocked(handle) {
            return false;
        }
        if !self.file("squad", image).is_some_and(|f| f.exists()) {
            return true;
        }
        let mut m = self.mates.lock().unwrap();
        match m.iter_mut().find(|m| same(&m.handle, handle)) {
            // Written once a day at most, or with another picture.
            Some(x) if x.image == image && now - x.seen_ms < 86_400_000 => return false,
            Some(x) => (x.image, x.seen_ms) = (image.into(), now),
            None => m.push(Mate { handle: handle.trim().into(), image: image.into(), blocked: false, seen_ms: now }),
        }
        while m.len() > MATES {
            let old = (0..m.len()).filter(|i| !m[*i].blocked).min_by_key(|i| m[*i].seen_ms).unwrap_or(0);
            m.remove(old);
        }
        self.save(&m);
        self.sweep(&m);
        false
    }

    /// A squadmate's picture as it came. What isn't the picture that was announced is thrown away.
    pub fn keep(&self, handle: &str, image: &str, bytes: &[u8], now: i64) -> Result<(), String> {
        if bytes.len() > MAX || name_of(bytes) != image {
            return Err("That isn't the picture that was announced.".into());
        }
        if self.blocked(handle) {
            return Ok(());
        }
        self.write("squad", image, &small(bytes)?)?;
        self.seen(handle, image, now);
        Ok(())
    }

    pub fn block(&self, handle: &str, on: bool, now: i64) {
        let mut m = self.mates.lock().unwrap();
        m.retain(|x| !same(&x.handle, handle));
        if on {
            m.push(Mate { handle: handle.trim().into(), image: String::new(), blocked: true, seen_ms: now });
        }
        self.save(&m);
        self.sweep(&m);
    }

    pub fn forget(&self, handle: &str) {
        self.block(handle, false, 0);
    }

    pub fn mates(&self) -> Vec<Mate> {
        self.mates.lock().unwrap().clone()
    }

    /// Deletes squadmates' pictures that no one on the list uses.
    fn sweep(&self, mates: &[Mate]) {
        for f in std::fs::read_dir(self.dir.join("squad")).into_iter().flatten().flatten() {
            let p = f.path();
            let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            if is_name(name) && !mates.iter().any(|m| m.image == name) {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn picture(shade: u8) -> Vec<u8> {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_fn(300, 200, |x, _| image::Rgb([shade, (x % 256) as u8, 90])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        png.into_inner()
    }

    #[test]
    fn pictures_are_kept_blocked_and_forgotten() {
        let dir = std::env::temp_dir().join(format!("scdash-portraits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = Portraits::load(&dir);
        assert!(p.add_own(b"<html>").is_err());
        let own = p.add_own(&picture(10)).unwrap();
        let jpeg = p.own(&own).unwrap();
        assert_eq!((name_of(&jpeg), image::load_from_memory(&jpeg).unwrap().width()), (own.clone(), SIZE));
        for bad in ["", "..", "../own/x", &own.to_uppercase()] {
            assert!(p.show(bad).is_none(), "{bad}");
        }
        // One that a squadmate announced: fetched once, and only the very same one.
        let theirs = small(&picture(200)).unwrap();
        let name = name_of(&theirs);
        assert!(p.seen("Viper", &name, 1) && !p.has(&name));
        assert!(p.keep("Viper", &own, &theirs, 1).is_err());
        p.keep("Viper", &name, &theirs, 1).unwrap();
        assert!(!p.seen("viper", &name, 2) && p.has(&name) && p.show(&name).is_some());
        // Still there after a restart; gone when blocked, and not fetched again.
        let p = Portraits::load(&dir);
        assert!(p.has(&name));
        p.block("VIPER", true, 3);
        assert!(p.blocked("Viper") && p.show(&name).is_none() && !p.seen("Viper", &name, 4));
        assert!(std::fs::read_dir(dir.join("portraits/squad")).unwrap().next().is_none());
        p.block("Viper", false, 5);
        assert!(p.seen("Viper", &name, 6) && p.mates().is_empty());
        p.tidy_own(&own);
        assert!(p.own(&own).is_some());
        p.tidy_own("");
        assert!(p.own(&own).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
