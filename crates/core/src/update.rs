//! Version and updates. The player sets where new versions are posted (an address of a small
//! `latest.json`); the app checks it, says when a newer version exists, and installs it only when
//! the player presses Update. Nothing from the game is sent: the check is a plain download.
//! A plain GitHub repository link works too: then its releases are read, with GitHub's own checksum.
//!
//! latest.json:
//! ```json
//! { "version": "0.4.1", "notes": "What changed", "url": "https://…/VerseLink-0.4.1-windows-portable.zip",
//!   "sha256": "64 hex characters of the zip" }
//! ```
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The version of this build.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

const MAX_MANIFEST: usize = 64 * 1024;
const MAX_PACKAGE: usize = 300 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    pub url: String,
    pub sha256: String,
}

/// "0.4.1" > "0.4.0"; a leading "v" and any "-suffix" are ignored.
pub fn newer(candidate: &str, current: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        v.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next().unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect()
    }
    let (a, b) = (parts(candidate), parts(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

fn valid_version(v: &str) -> bool {
    let core = v.trim_start_matches(['v', 'V']).split(['-', '+']).next().unwrap_or("");
    !core.is_empty() && v.len() <= 32 && core.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// The update address: https anywhere, or http only on this PC or your own network.
pub async fn check_url(url: &str) -> Result<reqwest::Url, String> {
    let u = reqwest::Url::parse(url.trim()).map_err(|_| "That address doesn't look right. Example: https://github.com/kryptorian/verselink".to_owned())?;
    match u.scheme() {
        "https" => Ok(u),
        "http" => crate::copilot::check_ai_url(u.as_str()).await.map_err(|_| "Use an https:// address (plain http:// only works for this PC or your own network).".to_owned()),
        _ => Err("The address must start with https://".into()),
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        // A package can be over 100 MB: a slow line may take long, as long as data keeps coming.
        .timeout(Duration::from_secs(3600))
        .read_timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(10))
        // GitHub release links redirect; only ever to https.
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() >= 5 || a.url().scheme() != "https" {
                a.stop()
            } else {
                a.follow()
            }
        }))
        .user_agent(concat!("VerseLink/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

async fn get_limited(url: reqwest::Url, max: usize) -> Result<Vec<u8>, String> {
    let mut resp = client()?.get(url).send().await.map_err(|e| format!("Couldn't reach the update address ({}).", short(&e)))?;
    if !resp.status().is_success() {
        return Err(format!("The update address answered {}.", resp.status()));
    }
    read_limited(&mut resp, max).await
}

async fn read_limited(resp: &mut reqwest::Response, max: usize) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Download stopped ({}).", short(&e)))? {
        body.extend_from_slice(&chunk);
        if body.len() > max {
            return Err("The download is bigger than expected.".into());
        }
    }
    Ok(body)
}

fn short(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "timed out".into()
    } else if e.is_connect() {
        "no connection".into()
    } else {
        "network error".into()
    }
}

const GITHUB_API: &str = "https://api.github.com";
/// The list carries every release's notes and files, so it is much bigger than a latest.json.
const MAX_RELEASES: usize = 4 * 1024 * 1024;

/// "owner/repo" of a GitHub repository link: with or without https://, .git or a page inside it.
/// `None` for anything else, also for a file such as …/releases/latest/download/latest.json.
fn github_repo(link: &str) -> Option<String> {
    let link = link.trim().split(['?', '#']).next()?;
    let lower = link.to_ascii_lowercase();
    let at = ["https://github.com/", "https://www.github.com/", "http://github.com/", "http://www.github.com/", "github.com/", "www.github.com/"].iter().find(|p| lower.starts_with(**p))?.len();
    let mut parts = link[at..].split('/').filter(|p| !p.is_empty());
    let (owner, repo) = (parts.next()?, parts.next()?);
    let rest: Vec<&str> = parts.collect();
    if rest.last().is_some_and(|f| f.to_ascii_lowercase().ends_with(".json")) || rest.contains(&"download") {
        return None;
    }
    let repo = if repo.to_ascii_lowercase().ends_with(".git") { &repo[..repo.len() - 4] } else { repo };
    let fine = |s: &str| !s.is_empty() && s.len() <= 100 && s != "." && s != ".." && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    (fine(owner) && fine(repo)).then(|| format!("{owner}/{repo}"))
}

/// How an update address is kept: any link into a GitHub repository becomes the link to the repository.
pub fn tidy_url(url: &str) -> String {
    github_repo(url).map(|r| format!("https://github.com/{r}")).unwrap_or_else(|| url.trim().to_owned())
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// "sha256:…", worked out by GitHub when the file was uploaded.
    #[serde(default)]
    digest: Option<String>,
}

impl Asset {
    fn sha256(&self) -> Option<&str> {
        self.digest.as_deref()?.strip_prefix("sha256:").filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    }

    fn is_app(&self, appimage: bool) -> bool {
        let n = self.name.to_ascii_lowercase();
        n.starts_with("verselink") && if appimage {
            n.ends_with(".appimage")
        } else {
            // A second download is called "… (1).zip", which GitHub turns into "….1.zip".
            n.ends_with(".zip") && n.contains("-windows-portable")
        }
    }
}

/// The newest finished release that has this system's file. The Windows version and the AppImage
/// don't always come out together, so the newest release may be without it. The second value is the
/// version of a newer release that has no app file for any system: posted, but its file was forgotten.
fn pick_release(releases: Vec<Release>, appimage: bool) -> Result<(Manifest, Option<String>), String> {
    let mut best: Option<Manifest> = None;
    let mut empty: Option<String> = None;
    let mut unchecked = false;
    for r in releases.into_iter().filter(|r| !r.draft && !r.prerelease && valid_version(&r.tag_name)) {
        let Some(a) = r.assets.iter().find(|a| a.is_app(appimage)) else {
            if !r.assets.iter().any(|a| a.is_app(!appimage)) && empty.as_ref().is_none_or(|e| newer(&r.tag_name, e)) {
                empty = Some(r.tag_name.trim_start_matches(['v', 'V']).to_owned());
            }
            continue;
        };
        let Some(sum) = a.sha256() else {
            unchecked = true;
            continue;
        };
        if best.as_ref().is_none_or(|b| newer(&r.tag_name, &b.version)) {
            best = Some(Manifest {
                version: r.tag_name.trim_start_matches(['v', 'V']).to_owned(),
                notes: r.body.unwrap_or_default().chars().take(2000).collect(),
                url: a.browser_download_url.clone(),
                sha256: sum.to_owned(),
            });
        }
    }
    if let Some(b) = best {
        let empty = empty.filter(|e| newer(e, &b.version));
        return Ok((b, empty));
    }
    Err({
        if unchecked {
            "The release on GitHub has no checksum, so it can't be installed safely.".into()
        } else if let Some(v) = empty {
            no_file(&v)
        } else {
            format!("No version for {} is posted in that repository's releases yet.", if appimage { "Linux (a VerseLink….AppImage)" } else { "Windows (a VerseLink…-windows-portable.zip)" })
        }
    })
}

/// What to say about a release without the app's file.
pub fn no_file(version: &str) -> String {
    format!("Version {version} is posted on GitHub, but the VerseLink file isn't attached to it, so it can't be installed from here yet.")
}

async fn fetch_github(api: &str, repo: &str, appimage: bool) -> Result<(Manifest, Option<String>), String> {
    let url = check_url(&format!("{api}/repos/{repo}/releases?per_page=30")).await?;
    let mut resp = client()?.get(url).header("Accept", "application/vnd.github+json").send().await.map_err(|e| format!("Couldn't reach GitHub ({}).", short(&e)))?;
    match resp.status().as_u16() {
        200 => {}
        404 => return Err("GitHub doesn't show a repository at that link. Check the spelling. A private repository can't be used.".into()),
        403 | 429 => return Err("GitHub is asked too often from your network right now. The app tries again later.".into()),
        _ => return Err(format!("GitHub answered {}.", resp.status())),
    }
    let releases: Vec<Release> = serde_json::from_slice(&read_limited(&mut resp, MAX_RELEASES).await?).map_err(|_| "GitHub's answer couldn't be read.".to_owned())?;
    let (m, empty) = pick_release(releases, appimage)?;
    check_url(&m.url).await?;
    Ok((m, empty))
}

/// The newest version at the update address: a GitHub repository, or a latest.json. With it, the
/// version of a newer GitHub release that has no file yet.
pub async fn fetch_manifest(url: &str, appimage: bool) -> Result<(Manifest, Option<String>), String> {
    if let Some(repo) = github_repo(url) {
        return fetch_github(GITHUB_API, &repo, appimage).await;
    }
    let u = check_url(url).await?;
    let body = get_limited(u, MAX_MANIFEST).await?;
    let m: Manifest = serde_json::from_slice(&body).map_err(|_| "That address is neither a GitHub repository nor a valid latest.json.".to_owned())?;
    if !valid_version(&m.version) {
        return Err("latest.json has no valid version.".into());
    }
    if m.sha256.len() != 64 || !m.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("latest.json has no valid sha256.".into());
    }
    check_url(&m.url).await.map_err(|e| format!("latest.json download link: {e}"))?;
    Ok((Manifest { notes: m.notes.chars().take(2000).collect(), ..m }, None))
}

/// Downloads the package and checks it against the sha256 in latest.json.
pub async fn download(m: &Manifest) -> Result<Vec<u8>, String> {
    let bytes = get_limited(check_url(&m.url).await?, MAX_PACKAGE).await?;
    let sum = hex(&Sha256::digest(&bytes));
    if !sum.eq_ignore_ascii_case(&m.sha256) {
        return Err("The download doesn't match its checksum, so it wasn't installed.".into());
    }
    Ok(bytes)
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Writes the package's files into `dir`. Files that exist are first renamed to `name.old`
/// (Windows allows renaming a running program), and put back if anything fails.
pub fn install(zip_bytes: &[u8], dir: &Path) -> Result<Vec<String>, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).map_err(|_| "The download isn't a zip file.".to_owned())?;
    // The portable zip has everything in one top folder; strip it.
    let mut entries: Vec<(PathBuf, Vec<u8>)> = vec![];
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let Some(p) = f.enclosed_name() else { return Err("The zip has an unsafe file path.".into()) };
        let mut data = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        entries.push((p, data));
    }
    let top = entries.first().and_then(|(p, _)| p.components().next()).map(|c| PathBuf::from(c.as_os_str()));
    let strip = top.as_ref().is_some_and(|t| entries.iter().all(|(p, _)| p.starts_with(t) && p != t));
    let files: Vec<(PathBuf, Vec<u8>)> = entries.into_iter().map(|(p, d)| (if strip { p.strip_prefix(top.as_ref().unwrap()).unwrap().to_path_buf() } else { p }, d)).collect();
    let has_program = files.iter().any(|(p, _)| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")));
    if files.is_empty() || !has_program {
        return Err("The zip doesn't contain the app.".into());
    }

    let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
    let mut written: Vec<PathBuf> = vec![];
    let result = (|| -> Result<(), String> {
        for (rel, data) in &files {
            let target = dir.join(rel);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| denied(dir, e))?;
            }
            if target.exists() {
                let old = old_name(&target);
                let _ = std::fs::remove_file(&old);
                std::fs::rename(&target, &old).map_err(|e| denied(dir, e))?;
                moved.push((target.clone(), old));
            }
            std::fs::write(&target, data).map_err(|e| denied(dir, e))?;
            written.push(target);
        }
        Ok(())
    })();
    if let Err(e) = result {
        for w in &written {
            let _ = std::fs::remove_file(w);
        }
        for (target, old) in moved.iter().rev() {
            let _ = std::fs::rename(old, target);
        }
        return Err(e);
    }
    Ok(files.iter().map(|(p, _)| p.to_string_lossy().into_owned()).collect())
}

// ---------------------------------------------------------------- AppImage (Linux)
//
// The whole app is one file. An update replaces that file under the same name, so shortcuts to it
// keep working. scripts/release-linux.sh ends the file with a line that says its version and the
// checksum of everything before it: "VERSELINK-APPIMAGE 0.4.116 <sha256>\n".

const SEAL: &str = "VERSELINK-APPIMAGE ";

/// The AppImage this app was started from; `None` when it runs from a package.
pub fn appimage() -> Option<PathBuf> {
    std::env::var_os("VERSELINK_APPIMAGE")?;
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_absolute() && p.is_file())
}

/// Version, checksum and where the last line starts, if `tail` is the end of one of our AppImages.
fn seal(tail: &[u8]) -> Option<(String, String, usize)> {
    let at = tail.len().checked_sub(1).filter(|&n| tail[n] == b'\n')?;
    let start = tail[..at].windows(SEAL.len()).rposition(|w| w == SEAL.as_bytes())?;
    let line = std::str::from_utf8(&tail[start + SEAL.len()..at]).ok()?;
    let (version, sum) = line.split_once(' ')?;
    (valid_version(version) && sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then(|| (version.to_owned(), sum.to_owned(), start))
}

/// The version of a complete, undamaged AppImage of this app.
pub fn check_appimage(bytes: &[u8]) -> Result<String, String> {
    if !(bytes.starts_with(b"\x7fELF") && bytes.get(8..11) == Some(b"AI\x02")) {
        return Err("The download isn't an AppImage.".into());
    }
    let tail = bytes.len().saturating_sub(256);
    let (version, sum, at) = seal(&bytes[tail..]).ok_or("That isn't a complete VerseLink AppImage.")?;
    if !hex(&Sha256::digest(&bytes[..tail + at])).eq_ignore_ascii_case(&sum) {
        return Err("The AppImage is damaged. Download it again.".into());
    }
    Ok(version)
}

/// Puts the new AppImage in place of `file`. The old one stays as `file.old` until the new one has
/// started, and comes back if anything fails. (Linux lets a running program's file be renamed.)
pub fn install_appimage(bytes: &[u8], version: &str, file: &Path) -> Result<Vec<String>, String> {
    let found = check_appimage(bytes)?;
    if found != version.trim_start_matches(['v', 'V']) {
        return Err(format!("The download is version {found}, not {version}, so it wasn't installed."));
    }
    let dir = file.parent().unwrap_or(Path::new("/"));
    let mut new = file.as_os_str().to_owned();
    new.push(".new");
    let (new, old) = (PathBuf::from(new), old_name(file));
    let result = (|| {
        let mut f = std::fs::File::create(&new)?;
        std::io::Write::write_all(&mut f, bytes)?;
        #[cfg(unix)]
        f.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(file, &old)?;
        std::fs::rename(&new, file).inspect_err(|_| {
            let _ = std::fs::rename(&old, file);
        })
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&new);
        return Err(denied(dir, e));
    }
    Ok(vec![file.file_name().unwrap_or_default().to_string_lossy().into_owned()])
}

/// Removes the old AppImage left by the last update. Only that one file.
pub fn cleanup_appimage(file: &Path) {
    let old = old_name(file);
    if file.is_file() && old.is_file() {
        let _ = std::fs::remove_file(old);
    }
}

/// Downloaded AppImages of this app in a folder (normally Downloads), newest version first.
pub fn local_appimages(dir: &Path) -> Vec<LocalPackage> {
    use std::io::{Seek, SeekFrom};
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        // metadata() of the path, not of the entry: a link to the file is fine too.
        let Ok(meta) = std::fs::metadata(e.path()) else { continue };
        if !lower.starts_with("verselink") || !lower.ends_with(".appimage") || !meta.is_file() || meta.len() < 256 || meta.len() as usize > MAX_PACKAGE {
            continue;
        }
        let mut tail = vec![];
        let read = std::fs::File::open(e.path()).and_then(|mut f| {
            f.seek(SeekFrom::End(-256))?;
            f.read_to_end(&mut tail)
        });
        let Some((version, ..)) = read.ok().and_then(|_| seal(&tail)) else { continue };
        out.push(LocalPackage { newer: newer(&version, CURRENT), name, version, size: meta.len(), modified_ms: modified_ms(&meta) });
    }
    sort_packages(&mut out);
    out
}

fn modified_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn sort_packages(out: &mut [LocalPackage]) {
    out.sort_by(|a, b| if newer(&a.version, &b.version) { std::cmp::Ordering::Less } else if newer(&b.version, &a.version) { std::cmp::Ordering::Greater } else { b.modified_ms.cmp(&a.modified_ms) });
}

/// Starts the new AppImage once this copy has ended: only then are its port and its saved page
/// settings free.
#[cfg(target_os = "linux")]
pub fn start_after_exit(file: &Path) -> std::io::Result<()> {
    const WAIT: &str = r#"p=$1; shift; i=0; while kill -0 "$p" 2>/dev/null && [ $i -lt 150 ]; do sleep 0.1; i=$((i+1)); done; exec "$@""#;
    let mut c = std::process::Command::new("/bin/sh");
    c.args(["-c", WAIT, "sh", &std::process::id().to_string()]).arg(file).args(std::env::args_os().skip(1));
    crate::system_libraries(&mut c);
    // Hand over nothing this copy has open. The AppImage's own handles keep its folder mounted for
    // as long as any program has them, so the old version would stay around with the new one.
    for e in std::fs::read_dir("/proc/self/fd")?.flatten() {
        if let Some(fd) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()).filter(|fd| *fd > 2) {
            unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
        }
    }
    // The folder this copy runs in goes away with it.
    c.current_dir(file.parent().unwrap_or(Path::new("/"))).spawn().map(|_| ())
}

fn denied(dir: &Path, e: std::io::Error) -> String {
    format!("Couldn't write to {} ({e}). Download the new version by hand, or move the app to a folder you can write to.", dir.display())
}

fn old_name(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".old");
    PathBuf::from(s)
}

/// Removes `X.old` left by the last update, only where `X` exists (so never anything else).
pub fn cleanup(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if let Some(name) = p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".old")) {
            if dir.join(name).exists() {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

/// The folder this program runs from, where updates are installed.
pub fn program_dir() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// The version a package says it is, from the `version.txt` inside it.
pub fn zip_version(zip_bytes: &[u8]) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).ok()?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).ok()?;
        if f.enclosed_name().and_then(|p| p.file_name().map(|n| n.eq_ignore_ascii_case("version.txt"))) == Some(true) && f.size() < 64 {
            let mut s = String::new();
            f.read_to_string(&mut s).ok()?;
            let v = s.trim().to_owned();
            return valid_version(&v).then_some(v);
        }
    }
    None
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalPackage {
    pub name: String,
    pub version: String,
    pub newer: bool,
    pub size: u64,
    pub modified_ms: i64,
}

/// How the app's zips are named: now, 0.4.87 to 0.4.110, and up to 0.4.86.
const PACKAGE_NAMES: &[&str] = &["verselink", "versedeck", "sc-telemetry-dashboard"];

/// App zips in a folder (normally Downloads): files named VerseLink*.zip (or by an old name) that
/// carry a version.txt. Newest version first.
pub fn local_packages(dir: &Path) -> Vec<LocalPackage> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if !(PACKAGE_NAMES.iter().any(|n| lower.starts_with(n)) && lower.ends_with(".zip")) {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        if !meta.is_file() || meta.len() as usize > MAX_PACKAGE {
            continue;
        }
        let Ok(bytes) = std::fs::read(e.path()) else { continue };
        let Some(version) = zip_version(&bytes) else { continue };
        out.push(LocalPackage { newer: newer(&version, CURRENT), name, version, size: meta.len(), modified_ms: modified_ms(&meta) });
    }
    sort_packages(&mut out);
    out
}

/// The Downloads folder.
pub fn downloads_dir() -> Option<PathBuf> {
    // Linux knows it only with xdg-user-dirs set up.
    dirs::download_dir().or_else(|| dirs::home_dir().map(|h| h.join("Downloads"))).filter(|d| d.is_dir())
}

/// A latest.json for a zip, for whoever publishes a new version.
pub fn make_manifest(zip_bytes: &[u8], version: &str, url: &str, notes: &str) -> Manifest {
    Manifest { version: version.to_owned(), notes: notes.to_owned(), url: url.to_owned(), sha256: hex(&Sha256::digest(zip_bytes)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            for (name, data) in files {
                z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(data).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn versions_compare() {
        assert!(newer("0.4.0", "0.3.0"));
        assert!(newer("v0.10.0", "0.9.9"));
        assert!(newer("1.0", "0.99.1"));
        assert!(!newer("0.3.0", "0.3.0"));
        assert!(!newer("0.3.0-beta", "0.3.0"));
        assert!(!newer("0.2.9", "0.3.0"));
        assert!(valid_version("0.4.1") && valid_version("v1.2") && !valid_version("abc") && !valid_version("1..2"));
    }

    #[test]
    fn installs_replaces_and_cleans_up() {
        let dir = std::env::temp_dir().join(format!("scdash-upd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("app.exe"), b"old").unwrap();
        std::fs::write(dir.join("mine.txt"), b"keep").unwrap();
        let z = zip_of(&[("SC-Telemetry-Dashboard/app.exe", b"new"), ("SC-Telemetry-Dashboard/README.txt", b"r")]);
        let files = install(&z, &dir).unwrap();
        assert_eq!(files, vec!["app.exe", "README.txt"]);
        assert_eq!(std::fs::read(dir.join("app.exe")).unwrap(), b"new");
        assert_eq!(std::fs::read(dir.join("app.exe.old")).unwrap(), b"old");
        cleanup(&dir);
        assert!(!dir.join("app.exe.old").exists());
        assert!(dir.join("mine.txt").exists());
        // Unsafe paths and zips without the app are refused.
        assert!(install(&zip_of(&[("../evil.exe", b"x")]), &dir).is_err());
        assert!(install(&zip_of(&[("notes.txt", b"x")]), &dir).is_err());
        assert!(install(b"not a zip", &dir).is_err());
        let m = make_manifest(&z, "0.4.0", "https://example.com/a.zip", "");
        // Local packages: only app zips with a version.txt are offered.
        let dl = dir.join("Downloads");
        std::fs::create_dir_all(&dl).unwrap();
        std::fs::write(dl.join("SC-Telemetry-Dashboard-windows-portable.zip"), zip_of(&[("SC-Telemetry-Dashboard/app.exe", b"n"), ("SC-Telemetry-Dashboard/version.txt", b"99.1.0\r\n")])).unwrap();
        std::fs::write(dl.join("SC-Telemetry-Dashboard (1).zip"), zip_of(&[("SC-Telemetry-Dashboard/app.exe", b"n")])).unwrap();
        std::fs::write(dl.join("holiday.zip"), zip_of(&[("x/version.txt", b"5.0.0")])).unwrap();
        let found = local_packages(&dl);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].version.as_str(), found[0].newer), ("99.1.0", true));
        assert_eq!(m.sha256.len(), 64);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn appimage_of(version: &str, body: &[u8]) -> Vec<u8> {
        let mut b = b"\x7fELF\x02\x01\x01\0AI\x02".to_vec();
        b.extend_from_slice(&[7u8; 400]);
        b.extend_from_slice(body);
        let line = format!("{SEAL}{version} {}\n", hex(&Sha256::digest(&b)));
        b.extend_from_slice(line.as_bytes());
        b
    }

    #[test]
    fn appimage_is_replaced_in_place() {
        let dir = std::env::temp_dir().join(format!("scdash-appimage-{}-{}", std::process::id(), rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        let app = dir.join("VerseLink-0.4.1-x86_64.AppImage");
        std::fs::write(&app, b"old").unwrap();
        std::fs::write(dir.join("mine"), b"keep").unwrap();
        std::fs::write(dir.join("mine.old"), b"keep").unwrap();
        let good = appimage_of("99.0.0", b"new");
        // Anything wrong: refused, and the old one stays.
        let mut damaged = good.clone();
        damaged[300] ^= 1;
        for (bytes, version) in [(&damaged[..], "99.0.0"), (&good[..good.len() - 9], "99.0.0"), (&good[..], "99.0.1"), (b"PK zip", "99.0.0")] {
            assert!(install_appimage(bytes, version, &app).is_err());
            assert_eq!(std::fs::read(&app).unwrap(), b"old");
        }
        install_appimage(&good, "v99.0.0", &app).unwrap();
        assert_eq!(std::fs::read(&app).unwrap(), good);
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&app).unwrap().permissions()) & 0o777, 0o755);
        assert_eq!(std::fs::read(old_name(&app)).unwrap(), b"old");
        cleanup_appimage(&app);
        let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["VerseLink-0.4.1-x86_64.AppImage", "mine", "mine.old"]);
        // In Downloads: only complete AppImages of this app.
        std::fs::write(dir.join("VerseLink-98.0.0-x86_64.AppImage"), appimage_of("98.0.0", b"x")).unwrap();
        std::fs::write(dir.join("VerseLink-half.AppImage"), &good[..good.len() - 30]).unwrap();
        std::fs::write(dir.join("Other.AppImage"), &good).unwrap();
        let found: Vec<_> = local_appimages(&dir).into_iter().map(|p| (p.version, p.newer)).collect();
        assert_eq!(found, [("99.0.0".to_owned(), true), ("98.0.0".to_owned(), true)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Up to 0.4.86 the app was "SC Telemetry Dashboard", up to 0.4.110 "VerseDeck"; each restarts into its own program name after an update.
    #[test]
    fn updates_from_the_old_name() {
        let dir = std::env::temp_dir().join(format!("scdash-oldname-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("SC Telemetry Dashboard.exe"), b"0.4.86").unwrap();
        std::fs::write(dir.join("VerseDeck.exe"), b"0.4.110").unwrap();
        let z = zip_of(&[("VerseLink/VerseLink.exe", b"app"), ("VerseLink/VerseDeck.exe", b"launcher"), ("VerseLink/SC Telemetry Dashboard.exe", b"launcher"), ("VerseLink/version.txt", b"99.0.0")]);
        install(&z, &dir).unwrap();
        assert_eq!(std::fs::read(dir.join("VerseLink.exe")).unwrap(), b"app");
        assert_eq!(std::fs::read(dir.join("SC Telemetry Dashboard.exe")).unwrap(), b"launcher");
        assert_eq!(std::fs::read(dir.join("VerseDeck.exe")).unwrap(), b"launcher");
        cleanup(&dir);
        assert!(!dir.join("VerseDeck.exe.old").exists());
        assert!(!dir.join("SC Telemetry Dashboard.exe.old").exists());
        // Zips with any of the names are offered.
        let dl = dir.join("Downloads");
        std::fs::create_dir_all(&dl).unwrap();
        for name in ["VerseLink-99.0.0-windows-portable.zip", "VerseDeck-to-VerseLink-99.0.0-windows-portable.zip", "SC-Telemetry-Dashboard-99.0.0-windows-portable.zip"] {
            std::fs::write(dl.join(name), &z).unwrap();
        }
        assert_eq!(local_packages(&dl).len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn addresses() {
        assert!(check_url("https://example.com/latest.json").await.is_ok());
        assert!(check_url("http://127.0.0.1:9000/latest.json").await.is_ok());
        assert!(check_url("http://8.8.8.8/latest.json").await.is_err());
        assert!(check_url("ftp://example.com/x").await.is_err());
    }

    #[test]
    fn github_links() {
        for l in ["https://github.com/kryptorian/verselink", " github.com/kryptorian/verselink/ ", "https://www.github.com/kryptorian/verselink.git", "HTTPS://GitHub.com/kryptorian/verselink/releases/tag/v0.4.206?x=1", "http://github.com/kryptorian/verselink#readme"] {
            assert_eq!(tidy_url(l), "https://github.com/kryptorian/verselink", "{l}");
        }
        // Files keep working as before, and look-alikes aren't GitHub.
        for l in ["https://github.com/you/repo/releases/latest/download/latest.json", "https://github.com/you/repo/raw/main/latest.json", "https://github.com/kryptorian", "https://github.com.evil.example/a/b", "https://evil.example/github.com/a/b", "https://github.com/../b"] {
            assert_eq!((github_repo(l), tidy_url(l)), (None, l.to_owned()));
        }
    }

    #[tokio::test]
    async fn github_releases() {
        use axum::{http::StatusCode, routing::get, Router};
        let sum = "ab".repeat(32);
        let asset = |name: &str, digest: Option<String>| serde_json::json!({ "name": name, "browser_download_url": format!("https://github.com/a/b/releases/download/x/{name}"), "digest": digest, "size": 5 });
        let ok = Some(format!("sha256:{sum}"));
        let list = serde_json::json!([
            { "tag_name": "v99.9.0", "draft": true, "assets": [asset("VerseLink-99.9.0-windows-portable.zip", ok.clone())] },
            { "tag_name": "v99.8.0", "prerelease": true, "assets": [asset("VerseLink-99.8.0-windows-portable.zip", ok.clone())] },
            { "tag_name": "v99.3.0", "body": null, "assets": [asset("VerseLink-99.3.0-x86_64.AppImage", ok.clone()), asset("latest-linux.json", ok.clone())] },
            { "tag_name": "v99.0.0", "body": "older", "assets": [asset("VerseLink-99.0.0-windows-portable.zip", ok.clone())] },
            { "tag_name": "v99.2.0", "body": "Faster ships", "assets": [asset("Source.zip", ok.clone()), asset("VerseDeck-to-VerseLink-99.2.0-windows-portable.zip", ok.clone()), asset("VerseLink-99.2.0-windows-portable.zip", ok.clone())] },
            { "tag_name": "test-build", "assets": [asset("VerseLink-1-windows-portable.zip", ok)] },
        ]);
        let bare = serde_json::json!([{ "tag_name": "v99.0.0", "assets": [asset("VerseLink-99.0.0-windows-portable.zip", None)] }]);
        let gap = serde_json::json!([
            { "tag_name": "v99.4.0", "assets": [] },
            { "tag_name": "v99.3.0", "assets": [asset("VerseLink-99.3.0-x86_64.AppImage", Some(format!("sha256:{sum}")))] },
            { "tag_name": "v99.1.0", "assets": [] },
            { "tag_name": "v99.2.0", "assets": [asset("VerseLink-99.2.0-windows-portable.1.zip", Some(format!("sha256:{sum}")))] },
        ]);
        let forgot = serde_json::json!([{ "tag_name": "v99.1.0", "assets": [] }, { "tag_name": "v99.4.0", "assets": [asset("notes.txt", None)] }]);
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}", l.local_addr().unwrap());
        let router = Router::new()
            .route("/repos/a/b/releases", get(move || async move { axum::Json(list) }))
            .route("/repos/a/bare/releases", get(move || async move { axum::Json(bare) }))
            .route("/repos/a/gap/releases", get(move || async move { axum::Json(gap) }))
            .route("/repos/a/forgot/releases", get(move || async move { axum::Json(forgot) }))
            .route("/repos/a/empty/releases", get(|| async { "[]" }))
            .route("/repos/a/odd/releases", get(|| async { "<html>" }))
            .route("/repos/a/busy/releases", get(|| async { StatusCode::FORBIDDEN }));
        tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
        let (m, none) = fetch_github(&api, "a/b", false).await.unwrap();
        assert_eq!(none, None, "a release with only the AppImage is not a forgotten file");
        assert_eq!((m.version.as_str(), m.notes.as_str(), m.sha256.as_str()), ("99.2.0", "Faster ships", sum.as_str()));
        assert!(m.url.ends_with("/VerseLink-99.2.0-windows-portable.zip"));
        assert_eq!(fetch_github(&api, "a/b", true).await.unwrap().0.version, "99.3.0");
        for (appimage, has) in [(false, "99.2.0"), (true, "99.3.0")] {
            let (m, empty) = fetch_github(&api, "a/gap", appimage).await.unwrap();
            assert_eq!((m.version.as_str(), empty.as_deref()), (has, Some("99.4.0")));
        }
        for (repo, says) in [("a/bare", "no checksum"), ("a/empty", "No version for Windows"), ("a/forgot", "Version 99.4.0 is posted on GitHub, but"), ("a/odd", "couldn't be read"), ("a/busy", "too often"), ("a/none", "private repository")] {
            let e = fetch_github(&api, repo, false).await.unwrap_err();
            assert!(e.contains(says), "{repo}: {e}");
        }
    }
}
