//! Gallery: the player's own Star Citizen screenshots (read from the game's ScreenShots folder,
//! never changed) and the images they save from the editor (in the app's data folder). Also the
//! Dashboard background picked from them. Everything stays on this PC.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const EXTS: [&str; 5] = ["jpg", "jpeg", "png", "webp", "bmp"];
pub const THUMB_W: u32 = 420;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub src: &'static str,
    pub name: String,
    pub size: u64,
    pub modified_ms: i64,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Background {
    pub src: String,
    pub name: String,
    /// 0 = image at full brightness, 0.9 = almost black.
    pub dim: f64,
    /// Darken a bright picture further by itself (web/bgdim.js). On until the player sets the dim.
    #[serde(default = "on")]
    pub auto_dim: bool,
    /// Blur in pixels, 0 to 20.
    pub blur: f64,
}

fn on() -> bool {
    true
}

/// A plain image file name: no folders, a known image extension.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.contains(['/', '\\', ':', '\0'])
        && !name.starts_with('.')
        && Path::new(name).extension().and_then(|e| e.to_str()).is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

pub fn content_type(name: &str) -> &'static str {
    match Path::new(name).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        _ => "image/jpeg",
    }
}

/// Images in a folder (not its subfolders), newest first.
pub fn list(dir: &Path, src: &'static str) -> Vec<Item> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !valid_name(&name) {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let modified_ms = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
        out.push(Item { src, name, size: meta.len(), modified_ms });
    }
    out.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms).then_with(|| a.name.cmp(&b.name)));
    out
}

/// Where Star Citizen usually keeps screenshots (LIVE, PTU…), on any drive. Existing ones only.
pub fn detect_screenshot_folders() -> Vec<PathBuf> {
    detect_game_folders().into_iter().map(|p| p.join("ScreenShots")).filter(|p| p.is_dir()).collect()
}

/// The game's version folders (…\StarCitizen\LIVE, PTU…) in the usual places, on any drive.
pub fn detect_game_folders() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        for d in 'C'..='H' {
            for base in ["Program Files\\Roberts Space Industries\\StarCitizen", "Roberts Space Industries\\StarCitizen", "StarCitizen", "Games\\Roberts Space Industries\\StarCitizen"] {
                roots.push(PathBuf::from(format!("{d}:\\{base}")));
            }
        }
    }
    if cfg!(target_os = "linux") {
        roots = linux_game_folders();
    }
    let mut found = vec![];
    for r in roots {
        for ch in ["LIVE", "PTU", "EPTU", "TECH-PREVIEW", "HOTFIX"] {
            let p = r.join(ch);
            if p.is_dir() {
                found.push(p);
            }
        }
    }
    found
}

/// Game folders inside the usual Wine prefixes: the Linux community's helper script, Lutris,
/// Bottles, plain Wine and Steam's Proton.
fn linux_game_folders() -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else { return vec![] };
    let mut prefixes: Vec<PathBuf> = std::env::var_os("WINEPREFIX").map(PathBuf::from).into_iter().collect();
    prefixes.extend([home.join("Games/star-citizen"), home.join(".wine")]);
    let steam = home.join(".local/share/Steam/steamapps/compatdata");
    for many in [home.join("Games"), home.join(".local/share/bottles/bottles"), home.join(".var/app/com.usebottles.bottles/data/bottles/bottles"), steam.clone()] {
        for e in std::fs::read_dir(&many).into_iter().flatten().flatten() {
            prefixes.push(if many == steam { e.path().join("pfx") } else { e.path() });
        }
    }
    let mut out: Vec<PathBuf> = vec![];
    for p in prefixes {
        let g = p.join("drive_c/Program Files/Roberts Space Industries/StarCitizen");
        if g.is_dir() && !out.contains(&g) {
            out.push(g);
        }
    }
    out
}

/// A small JPEG of an image, cached in `cache` by name, size and date.
pub fn thumbnail(file: &Path, cache: &Path, key: &str) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(file).map_err(|e| e.to_string())?;
    let stamp = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let id = format!("{:016x}", fnv(&format!("{key}|{}|{stamp}", meta.len())));
    let cached = cache.join(format!("{id}.jpg"));
    if let Ok(b) = std::fs::read(&cached) {
        return Ok(b);
    }
    let img = image::open(file).map_err(|e| format!("Can't read this image ({e})"))?;
    let bytes = jpeg(&img.thumbnail(THUMB_W, THUMB_W * 3 / 4), 78)?;
    let _ = std::fs::create_dir_all(cache);
    let _ = std::fs::write(&cached, &bytes);
    Ok(bytes)
}

fn jpeg(img: &image::DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&img.to_rgb8()).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Width of a cut picture on the map and in a file for friends.
pub const PIN_W: u32 = 640;

/// The part `cut` of an image as a 16:9 JPEG at most `width` wide.
pub fn cut_picture(file: &Path, cut: crate::nav::Cut, width: u32) -> Result<Vec<u8>, String> {
    let img = image::open(file).map_err(|e| format!("Can't read this image ({e})"))?;
    let (x, y, w, h) = cut.pixels(img.width(), img.height());
    let part = img.crop_imm(x, y, w, h);
    jpeg(&if w > width { part.resize_exact(width, (width * 9 / 16).max(1), image::imageops::FilterType::Triangle) } else { part }, 82)
}

/// The same for the map, kept in `cache`: only until the picture or its cut changes.
pub fn pin_picture(file: &Path, cache: &Path, key: &str, cut: crate::nav::Cut) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(file).map_err(|e| e.to_string())?;
    let cached = cache.join(format!("pin-{:016x}.jpg", fnv(&format!("{key}|{}|{:?}|{cut:?}", meta.len(), meta.modified().ok()))));
    if let Ok(b) = std::fs::read(&cached) {
        return Ok(b);
    }
    let bytes = cut_picture(file, cut, PIN_W)?;
    let _ = std::fs::create_dir_all(cache);
    let _ = std::fs::write(&cached, &bytes);
    Ok(bytes)
}

/// A picture that came from outside (a friend's file, the page), made anew at most `width` wide: only its
/// pixels are kept, nothing hidden in the file.
pub fn clean_jpeg(b64: &str, width: u32) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let bad = || "The picture is damaged.".to_owned();
    let data = b64.strip_prefix("data:image/jpeg;base64,").unwrap_or(b64);
    if data.len() > 6_000_000 {
        return Err("The picture is too big.".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|_| bad())?;
    let mut r = image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(4000), Some(4000), Some(64 << 20));
    r.limits(limits);
    let img = r.decode().map_err(|_| bad())?;
    jpeg(&if img.width() > width { img.thumbnail(width, 4000) } else { img }, 85)
}

/// Saves a friend's picture in the app's gallery folder; its name there.
pub fn save_friend(dir: &Path, jpeg: &[u8]) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = format!("friend-{:016x}.jpg", jpeg.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)));
    std::fs::write(dir.join(&name), jpeg).map_err(|e| format!("Couldn't save the picture: {e}"))?;
    Ok(name)
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Saves an edited image (a PNG or JPEG data URL from the editor) into the app's gallery folder.
/// Returns the new file name.
pub fn save_data_url(dir: &Path, data_url: &str, base_name: &str) -> Result<String, String> {
    use base64::Engine;
    let (ext, b64) = if let Some(rest) = data_url.strip_prefix("data:image/png;base64,") {
        ("png", rest)
    } else if let Some(rest) = data_url.strip_prefix("data:image/jpeg;base64,") {
        ("jpg", rest)
    } else {
        return Err("Only PNG or JPEG images can be saved.".into());
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|_| "The image data is damaged.".to_owned())?;
    // Must really be an image of that kind.
    let ok = match ext {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        _ => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
    };
    if !ok {
        return Err("The image data is damaged.".into());
    }
    let stem: String = Path::new(base_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .take(60)
        .collect();
    let stem = if stem.trim_matches('-').is_empty() { "image".to_owned() } else { stem };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let name = format!("{stem}-edit-{now}.{ext}");
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(&name), bytes).map_err(|e| format!("Couldn't save the image: {e}"))?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_listing_thumbs_and_saving() {
        assert!(valid_name("ScreenShot-2026-12-20_12-00-01-1A2B.jpg"));
        assert!(valid_name("shot.PNG"));
        for bad in ["../x.jpg", "a\\b.jpg", "C:x.jpg", ".hidden.jpg", "notes.txt", "", "x.exe"] {
            assert!(!valid_name(bad), "{bad}");
        }
        let dir = std::env::temp_dir().join(format!("scdash-gal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let img = image::RgbImage::from_fn(1600, 900, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 128]));
        img.save(dir.join("shot.jpg")).unwrap();
        std::fs::write(dir.join("readme.txt"), b"x").unwrap();
        let items = list(&dir, "shots");
        assert_eq!(items.len(), 1);
        let t = thumbnail(&dir.join("shot.jpg"), &dir.join("thumbs"), "shots/shot.jpg").unwrap();
        let ti = image::load_from_memory(&t).unwrap();
        assert!(ti.width() <= THUMB_W && ti.width() > 100);
        assert_eq!(std::fs::read_dir(dir.join("thumbs")).unwrap().count(), 1);
        // Saving: real PNG data only.
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(4, 4).write_to(&mut png, image::ImageFormat::Png).unwrap();
        use base64::Engine;
        let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.into_inner()));
        let name = save_data_url(&dir.join("saved"), &url, "shot.jpg").unwrap();
        assert!(name.starts_with("shot-edit-") && name.ends_with(".png"), "{name}");
        assert!(save_data_url(&dir.join("saved"), "data:image/png;base64,aGVsbG8=", "x").is_err());
        assert!(save_data_url(&dir.join("saved"), "data:text/html;base64,aGVsbG8=", "x").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
