//! The built-in local AI: a small language model run by llama.cpp (MIT) on this PC.
//!
//! Nothing of it is in the app zip. When the player presses Download, the app fetches the official
//! llama.cpp build from GitHub and the model from Docker Hub's "ai" library; both have fixed
//! SHA-256 sums. The engine then runs as its own hidden program that only answers this app
//! (127.0.0.1, a random key) and can't reach the internet. Questions and telemetry never leave
//! the PC, and an answer is only spoken and shown: it is never read as a command.
//!
//! While it writes, the app measures what it uses (memory, video memory, processor, graphics
//! card, words per second) and sends that to the pages as the "ai" event.

use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{ai_usage::{Meter, Usage}, copilot::CopilotSettings, source::Hub};

pub struct Engine {
    pub version: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub program: &'static str,
}

/// The Vulkan build runs on NVIDIA, AMD and Intel cards, and on the processor alone.
#[cfg(windows)]
pub const ENGINE: Engine = Engine {
    version: "b13644",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b13644/llama-b13644-bin-win-vulkan-x64.zip",
    size: 31_158_048,
    sha256: "b11d217d97d09ababc9d4bdb38e3cb38b8cfd71680deb4918c99f227faad51ce",
    program: "llama-server.exe",
};
#[cfg(not(windows))]
pub const ENGINE: Engine = Engine {
    version: "b13644",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b13644/llama-b13644-bin-ubuntu-vulkan-x64.tar.gz",
    size: 29_497_213,
    sha256: "afbfc0feba4e031396c57c1c4e899d7673b03ec488dea093826fe9b3cd1a0320",
    program: "llama-server",
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub maker: &'static str,
    pub license: &'static str,
    pub about: &'static str,
    pub page: &'static str,
    pub size: u64,
    /// Also its address at the library, so the file there can't change.
    pub sha256: &'static str,
    #[serde(skip)]
    pub repo: &'static str,
}

pub const MODELS: &[Model] = &[
    Model {
        id: "qwen3.5-0.8b",
        name: "Qwen3.5 0.8B",
        maker: "Alibaba (Qwen)",
        license: "Apache 2.0",
        about: "Small and quick. Needs about 1.3 GB of memory. Fine for short questions, but it mixes things up now and then.",
        page: "https://hub.docker.com/r/ai/qwen3.5",
        size: 532_517_120,
        sha256: "bd258782e35f7f458f8aced1adc053e6e92e89bc735ba3be89d38a06121dc517",
        repo: "ai/qwen3.5",
    },
    Model {
        id: "gemma4-e2b",
        name: "Gemma 4 E2B",
        maker: "Google",
        license: "Apache 2.0",
        about: "Clearer answers. Needs about 4 GB of memory, so only with 32 GB or a card with memory to spare while you play.",
        page: "https://hub.docker.com/r/ai/gemma4",
        size: 2_620_370_976,
        sha256: "e531007218dfab990486a5de7676a6932d6ea8dea233d1f698d7c21cf8a16889",
        repo: "ai/gemma4",
    },
];

/// The part of Gemma that sees pictures: an extra file for llama.cpp, from the same place as the model. Only
/// loaded while it looks at one.
pub struct Eyes {
    pub model: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}
pub const EYES: Eyes = Eyes { model: "gemma4-e2b", size: 985_654_080, sha256: "140be8d7849741f88c50757d529b84373ee8e27052cc2236855b537f4a8215fa" };
const EYES_ID: &str = "eyes";

pub fn model(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

/// Unloads itself after this long without a question, to give the memory back.
const IDLE: Duration = Duration::from_secs(5 * 60);
const LOAD_LIMIT: Duration = Duration::from_secs(120);

/// The llama.cpp program with a model loaded. Dropping it ends the program.
struct Running {
    child: Arc<Mutex<Child>>,
    port: u16,
    key: String,
    model: &'static str,
    /// Can see pictures too.
    eyes: bool,
    device: String,
    /// The card it runs on, or empty for the processor.
    card: String,
    #[cfg(windows)]
    _job: Option<crate::ai_usage::Job>,
}

impl Running {
    fn ended(&self) -> Option<std::process::ExitStatus> {
        self.child.lock().unwrap().try_wait().ok().flatten()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let mut c = self.child.lock().unwrap();
        let _ = c.kill();
        let _ = c.wait();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    /// off, loading, ready or writing
    pub phase: String,
    pub model: String,
    /// "cpu" or "gpu"
    pub device: String,
    pub card: String,
    /// Tokens written so far, and per second.
    pub tokens: u64,
    pub per_second: f64,
    /// Milliseconds until the first word, and for the whole answer.
    pub first_ms: u64,
    pub total_ms: u64,
    pub load_ms: u64,
    /// The highest of each during the last answer.
    pub peak: Usage,
    #[serde(flatten)]
    pub usage: Usage,
}

#[derive(Default)]
struct State {
    getting: Option<&'static str>,
    done: u64,
    total: u64,
    error: Option<String>,
    live: Live,
}

pub struct Ai {
    dir: PathBuf,
    hub: Arc<Hub>,
    state: Mutex<State>,
    cancel: AtomicBool,
    /// One question at a time.
    run: tokio::sync::Mutex<Option<Running>>,
    /// The same program, to end it when the app closes in the middle of an answer.
    child: Mutex<Option<Arc<Mutex<Child>>>>,
    used: Mutex<Instant>,
}

pub struct Prompt {
    pub system: String,
    pub user: String,
    pub max_tokens: u32,
    /// The answer must have this form (JSON schema).
    pub schema: Option<Value>,
    /// More daring with words, for a line to play rather than an answer to trust.
    pub loose: bool,
}

impl Ai {
    pub fn new(dir: PathBuf, hub: Arc<Hub>) -> Arc<Self> {
        let state = State { live: Live { phase: "off".into(), ..Default::default() }, ..Default::default() };
        Arc::new(Self { dir, hub, state: Mutex::new(state), cancel: AtomicBool::new(false), run: tokio::sync::Mutex::new(None), child: Mutex::new(None), used: Mutex::new(Instant::now()) })
    }

    fn engine_dir(&self) -> PathBuf {
        self.dir.join(format!("llama-{}", ENGINE.version))
    }
    fn program(&self) -> PathBuf {
        self.engine_dir().join(ENGINE.program)
    }
    fn model_path(&self, m: &Model) -> PathBuf {
        self.dir.join(format!("{}.gguf", m.id))
    }
    fn has(&self, m: &Model) -> bool {
        fs::metadata(self.model_path(m)).is_ok_and(|x| x.len() == m.size)
    }
    fn eyes_path(&self) -> PathBuf {
        self.dir.join("gemma4-e2b-eyes.gguf")
    }
    /// Everything to look at pictures is here.
    pub fn sees(&self) -> bool {
        self.installed(EYES.model) && fs::metadata(self.eyes_path()).is_ok_and(|x| x.len() == EYES.size)
    }
    pub fn installed(&self, id: &str) -> bool {
        self.program().is_file() && model(id).is_some_and(|m| self.has(m))
    }

    pub fn status(&self) -> Value {
        let st = self.state.lock().unwrap();
        let models: Vec<Value> = MODELS
            .iter()
            .map(|m| {
                let mut v = serde_json::to_value(m).unwrap();
                v["installed"] = json!(self.installed(m.id));
                v
            })
            .collect();
        json!({
            "engine": { "name": "llama.cpp", "version": ENGINE.version, "size": ENGINE.size, "installed": self.program().is_file() },
            "eyes": { "id": EYES_ID, "model": EYES.model, "installed": self.sees(), "size": self.missing(self.eyes_model(), true) },
            "models": models, "folder": self.dir.display().to_string(),
            "getting": st.getting, "progress": if st.total > 0 { st.done as f64 / st.total as f64 } else { 0.0 }, "error": st.error,
            "live": st.live,
        })
    }

    fn live(&self, change: impl FnOnce(&mut Live)) {
        let v = {
            let mut st = self.state.lock().unwrap();
            change(&mut st.live);
            serde_json::to_value(&st.live).unwrap()
        };
        self.hub.send("ai", &v);
    }

    /// The app is closing: end the engine, whatever it is doing.
    pub fn stop(&self) {
        self.cancel();
        if let Some(c) = self.child.lock().unwrap().take() {
            let _ = c.lock().unwrap().kill();
        }
    }

    // ---------------------------------------------------------------- files

    fn eyes_model(&self) -> &'static Model {
        model(EYES.model).expect("the model with eyes is in the list")
    }
    /// How much is still to download.
    fn missing(&self, m: &Model, eyes: bool) -> u64 {
        let need = |have: bool, size: u64| if have { 0 } else { size };
        need(self.program().is_file(), ENGINE.size) + need(self.has(m), m.size) + need(!eyes || fs::metadata(self.eyes_path()).is_ok_and(|x| x.len() == EYES.size), EYES.size)
    }

    /// Downloads what is needed to look at pictures.
    pub fn get_eyes(self: &Arc<Self>) -> bool {
        self.get_all(self.eyes_model(), true)
    }
    /// Downloads a model, and the engine if it isn't there yet. False if a download is running.
    pub fn get(self: &Arc<Self>, m: &'static Model) -> bool {
        self.get_all(m, false)
    }
    fn get_all(self: &Arc<Self>, m: &'static Model, eyes: bool) -> bool {
        {
            let mut st = self.state.lock().unwrap();
            if st.getting.is_some() {
                return false;
            }
            st.getting = Some(if eyes { EYES_ID } else { m.id });
            st.error = None;
            st.done = 0;
            st.total = self.missing(m, eyes);
        }
        self.cancel.store(false, Ordering::SeqCst);
        let me = self.clone();
        tokio::spawn(async move {
            let r = me.download(m, eyes).await;
            let mut st = me.state.lock().unwrap();
            st.getting = None;
            st.error = r.err().filter(|e| !e.is_empty());
        });
        true
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    async fn download(&self, m: &'static Model, eyes: bool) -> Result<(), String> {
        tokio::fs::create_dir_all(&self.dir).await.map_err(|e| format!("Couldn't create the AI folder: {e}"))?;
        let client = crate::voice::download_client()?;
        if !self.program().is_file() {
            let file = self.dir.join("engine.part");
            self.fetch(client.get(ENGINE.url), &file, ENGINE.size, ENGINE.sha256).await?;
            let (dir, from) = (self.engine_dir(), file.clone());
            let r = tokio::task::spawn_blocking(move || unpack(&from, &dir)).await.map_err(|e| e.to_string())?;
            let _ = tokio::fs::remove_file(&file).await;
            r?;
        }
        if !self.has(m) {
            self.blob(&client, m.repo, m.sha256, m.size, &self.model_path(m)).await?;
        }
        if eyes && !self.sees() {
            self.blob(&client, m.repo, EYES.sha256, EYES.size, &self.eyes_path()).await?;
        }
        Ok(())
    }

    /// One file from Docker Hub, which hands out a token to anyone who asks; files are addressed by their SHA-256.
    async fn blob(&self, client: &reqwest::Client, repo: &str, sha256: &str, size: u64, to: &Path) -> Result<(), String> {
        let ask = format!("https://auth.docker.io/token?service=registry.docker.io&scope=repository:{repo}:pull");
        let token: Value = client.get(ask).send().await.map_err(|e| format!("Download failed: {}", crate::voice::chain(&e)))?.json().await.map_err(|e| format!("Download failed: {e}"))?;
        let url = format!("https://registry-1.docker.io/v2/{repo}/blobs/sha256:{sha256}");
        let part = to.with_extension("part");
        self.fetch(client.get(url).bearer_auth(token["token"].as_str().unwrap_or("")), &part, size, sha256).await?;
        tokio::fs::rename(&part, to).await.map_err(|e| e.to_string())
    }

    /// Downloads one file, going on where a stopped download left off. Kept only if the checksum fits.
    async fn fetch(&self, req: reqwest::RequestBuilder, part: &Path, size: u64, sha256: &str) -> Result<(), String> {
        let before = self.state.lock().unwrap().done;
        let p = part.to_owned();
        let (mut hash, mut got) = tokio::task::spawn_blocking(move || {
            let mut h = Sha256::new();
            let mut n = 0u64;
            if let Ok(mut f) = fs::File::open(&p) {
                let mut buf = vec![0u8; 1 << 20];
                while let Ok(k @ 1..) = f.read(&mut buf) {
                    h.update(&buf[..k]);
                    n += k as u64;
                }
            }
            (h, n)
        })
        .await
        .map_err(|e| e.to_string())?;
        if got > size {
            (hash, got) = (Sha256::new(), 0);
        }
        if got < size {
            let mut resp = req.header("range", format!("bytes={got}-")).send().await.map_err(|e| format!("Download failed: {}", crate::voice::chain(&e)))?;
            if !resp.status().is_success() {
                return Err(format!("Download failed: {}", resp.status()));
            }
            if resp.status().as_u16() != 206 {
                (hash, got) = (Sha256::new(), 0);
            }
            let mut file = fs::OpenOptions::new().create(true).write(true).append(got > 0).truncate(got == 0).open(part).map_err(|e| format!("Couldn't write the file: {e}"))?;
            while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Download stopped: {}. Press Download to go on where it stopped.", crate::voice::chain(&e)))? {
                if self.cancel.load(Ordering::SeqCst) {
                    return Err(String::new());
                }
                got += chunk.len() as u64;
                if got > size {
                    break;
                }
                hash.update(&chunk);
                file.write_all(&chunk).map_err(|e| format!("Couldn't write the file (is the disk full?): {e}"))?;
                self.state.lock().unwrap().done = before + got;
            }
        }
        if got < size {
            return Err("Download stopped early. Press Download to go on where it stopped.".into());
        }
        if got != size || crate::update::hex(&hash.finalize()) != sha256 {
            let _ = fs::remove_file(part);
            return Err("The download didn't match its checksum, so it wasn't kept. Try again.".into());
        }
        self.state.lock().unwrap().done = before + size;
        Ok(())
    }

    /// Deletes a model, and the engine with the last one.
    pub async fn remove(&self, m: &'static Model) -> Result<(), String> {
        if self.state.lock().unwrap().getting.is_some() {
            return Err("Wait for the download to finish, or cancel it.".into());
        }
        self.unload().await;
        let mut files = vec![self.model_path(m)];
        if m.id == EYES.model {
            files.push(self.eyes_path());
        }
        for p in files.iter().flat_map(|p| [p.clone(), p.with_extension("part")]) {
            if p.exists() {
                fs::remove_file(p).map_err(|e| e.to_string())?;
            }
        }
        if !MODELS.iter().any(|m| self.has(m)) && self.engine_dir().is_dir() {
            fs::remove_dir_all(self.engine_dir()).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Deletes only the file for pictures.
    pub async fn remove_eyes(&self) -> Result<(), String> {
        if self.state.lock().unwrap().getting.is_some() {
            return Err("Wait for the download to finish, or cancel it.".into());
        }
        self.unload().await;
        let p = self.eyes_path();
        for p in [p.with_extension("part"), p] {
            if p.exists() {
                fs::remove_file(p).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    // ---------------------------------------------------------------- running

    pub async fn unload(&self) {
        let mut run = self.run.lock().await;
        if run.take().is_some() {
            self.live(|l| *l = Live { phase: "off".into(), ..Default::default() });
        }
    }

    /// Loads the chosen model now, so the first answer comes quicker.
    pub async fn load(self: &Arc<Self>, s: &CopilotSettings) -> Result<(), String> {
        let mut run = self.run.lock().await;
        let m = self.chosen(s)?;
        self.ready(&mut run, m, false, &s.ai_device).await?;
        *self.used.lock().unwrap() = Instant::now();
        Ok(())
    }

    fn chosen(&self, s: &CopilotSettings) -> Result<&'static Model, String> {
        model(&s.ai_local).filter(|m| self.installed(m.id)).ok_or_else(|| "Download a model first (Copilot page, Local AI).".into())
    }

    async fn ready(self: &Arc<Self>, run: &mut Option<Running>, m: &'static Model, eyes: bool, device: &str) -> Result<(), String> {
        if let Some(r) = run.as_ref() {
            if r.model == m.id && r.device == device && (r.eyes || !eyes) && r.ended().is_none() {
                return Ok(());
            }
            *run = None;
        }
        self.live(|l| *l = Live { phase: "loading".into(), model: m.name.into(), device: device.to_owned(), ..Default::default() });
        let t = Instant::now();
        let started = self.start(m, eyes, device).await;
        match started {
            Ok(r) => {
                let (card, on, pid) = (r.card.clone(), if r.card.is_empty() { "cpu" } else { "gpu" }, r.child.lock().unwrap().id());
                *run = Some(r);
                self.live(|l| {
                    l.phase = "ready".into();
                    l.device = on.into();
                    l.card = card;
                    l.load_ms = t.elapsed().as_millis() as u64;
                });
                self.watch(pid);
                Ok(())
            }
            Err(e) => {
                self.live(|l| *l = Live { phase: "off".into(), ..Default::default() });
                Err(e)
            }
        }
    }

    async fn start(&self, m: &'static Model, eyes: bool, device: &str) -> Result<Running, String> {
        let (program, log, path, seeing) = (self.program(), self.dir.join("engine.log"), self.model_path(m), eyes.then(|| self.eyes_path()));
        let gpu = device == "gpu";
        let (run, port, key) = tokio::task::spawn_blocking(move || -> Result<_, String> {
            let card = if gpu { pick_card(&program) } else { None };
            let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
            let key: String = (0..32).map(|_| char::from(rand::random_range(b'a'..=b'z'))).collect();
            let out = fs::File::create(&log).map_err(|e| e.to_string())?;
            let mut c = hidden(&program);
            c.arg("-m").arg(&path).args(["--host", "127.0.0.1", "--port", &port.to_string(), "-c", "6144", "-np", "2"]);
            // Two places: one keeps the questions' long start, one the list of commands.
            // Leaves the game most of the processor.
            c.args(["-t", &threads().to_string(), "--prio", "-1", "--poll", "0"]);
            c.args(["--offline", "--no-ui", "--no-slots", "--cache-ram", "0", "--reasoning", "off"]);
            match &card {
                Some((dev, _)) => c.args(["--device", dev, "-ngl", "99"]),
                None => c.args(["--device", "none", "-ngl", "0"]),
            };
            if let Some(e) = &seeing {
                c.arg("--mmproj").arg(e);
                if card.is_none() {
                    c.arg("--no-mmproj-offload");
                }
            }
            // Not on the command line, where other programs could read it.
            c.env("LLAMA_API_KEY", &key);
            let child = c.stdin(Stdio::null()).stdout(Stdio::from(out.try_clone().map_err(|e| e.to_string())?)).stderr(Stdio::from(out)).spawn().map_err(|e| format!("Couldn't start llama.cpp: {e}"))?;
            Ok((
                Running {
                    #[cfg(windows)]
                    _job: crate::ai_usage::Job::hold(&child),
                    child: Arc::new(Mutex::new(child)),
                    port,
                    key: key.clone(),
                    model: m.id,
                    eyes,
                    device: if gpu { "gpu" } else { "cpu" }.into(),
                    card: card.map(|c| c.1).unwrap_or_default(),
                },
                port,
                key,
            ))
        })
        .await
        .map_err(|e| e.to_string())??;
        *self.child.lock().unwrap() = Some(run.child.clone());
        let client = local_client(60)?;
        let t = Instant::now();
        loop {
            if let Some(code) = run.ended() {
                return Err(format!("llama.cpp stopped while loading ({code}). If this keeps happening, install Microsoft's Visual C++ Redistributable (x64), or pick Processor instead of Graphics card. Details: {}", self.dir.join("engine.log").display()));
            }
            if client.get(format!("http://127.0.0.1:{port}/health")).bearer_auth(&key).send().await.is_ok_and(|r| r.status().is_success()) {
                return Ok(run);
            }
            if t.elapsed() > LOAD_LIMIT {
                return Err("The model took too long to load.".into());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Measures the engine while it is loaded, and unloads it when nobody asks anything.
    fn watch(self: &Arc<Self>, pid: u32) {
        let me = self.clone();
        std::thread::spawn(move || {
            let mut meter = Meter::new(pid);
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let Some(u) = meter.read() else {
                    // Ended by itself: say so, unless a new one is already running.
                    if let Ok(mut run) = me.run.try_lock() {
                        if run.as_ref().is_some_and(|r| r.ended().is_some()) {
                            *run = None;
                            me.live(|l| *l = Live { phase: "off".into(), ..Default::default() });
                        }
                    }
                    break;
                };
                let st = me.state.lock().unwrap().live.clone();
                if st.phase == "off" {
                    break;
                }
                let writing = st.phase == "writing";
                // Between answers only when something moved, so the pages aren't kept busy.
                if writing || st.usage.differs(&u) {
                    me.live(|l| {
                        l.usage = u;
                        if writing {
                            l.peak = l.peak.max(&u);
                        }
                    });
                }
                let idle = !writing && me.used.lock().unwrap().elapsed() > IDLE;
                if idle {
                    if let Ok(mut run) = me.run.try_lock() {
                        *run = None;
                        me.live(|l| *l = Live { phase: "off".into(), ..Default::default() });
                        break;
                    }
                }
            }
        });
    }

    /// Answers one question. `on_text` gets the answer as it grows.
    pub async fn ask(self: &Arc<Self>, s: &CopilotSettings, p: &Prompt, on_text: impl Fn(&str) + Send + Sync) -> Result<String, String> {
        let mut run = self.run.lock().await;
        let m = self.chosen(s)?;
        self.ready(&mut run, m, false, &s.ai_device).await?;
        let r = run.as_ref().unwrap();
        let t = Instant::now();
        self.live(|l| {
            l.phase = "writing".into();
            (l.tokens, l.per_second, l.first_ms, l.total_ms) = (0, 0.0, 0, 0);
            l.peak = Usage::default();
        });
        let res = self.write(r, p, t, on_text).await;
        *self.used.lock().unwrap() = Instant::now();
        self.live(|l| {
            l.phase = "ready".into();
            l.total_ms = t.elapsed().as_millis() as u64;
        });
        if res.is_err() {
            // Whatever went wrong, the next question starts fresh.
            *run = None;
            self.live(|l| *l = Live { phase: "off".into(), ..Default::default() });
        }
        res
    }

    async fn write(&self, r: &Running, p: &Prompt, t: Instant, on_text: impl Fn(&str) + Send + Sync) -> Result<String, String> {
        let fail = |e: reqwest::Error| format!("The local AI stopped answering: {}", crate::voice::chain(&e));
        let mut messages = vec![json!({ "role": "user", "content": p.user })];
        if !p.system.is_empty() {
            messages.insert(0, json!({ "role": "system", "content": p.system }));
        }
        let mut body = json!({ "messages": messages, "max_tokens": p.max_tokens, "temperature": if p.loose { 0.8 } else if p.schema.is_some() { 0.0 } else { 0.3 }, "stream": true });
        if let Some(s) = &p.schema {
            body["json_schema"] = s.clone();
        }
        body["id_slot"] = json!(p.schema.is_some() as u8);
        let mut resp = local_client(60)?
            .post(format!("http://127.0.0.1:{}/v1/chat/completions", r.port))
            .bearer_auth(&r.key)
            .json(&body)
            .send()
            .await
            .map_err(fail)?;
        if !resp.status().is_success() {
            return Err(format!("The local AI answered {}.", resp.status()));
        }
        let (mut buf, mut text, mut first) = (Vec::<u8>::new(), String::new(), None::<Instant>);
        let mut n = 0u64;
        while let Some(chunk) = resp.chunk().await.map_err(fail)? {
            buf.extend_from_slice(&chunk);
            while let Some(end) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buf.drain(..=end).collect();
                let Some(v) = std::str::from_utf8(&line).ok().and_then(|l| l.trim().strip_prefix("data:")).and_then(|l| serde_json::from_str::<Value>(l.trim()).ok()) else { continue };
                if let Some(d) = v.pointer("/choices/0/delta/content").and_then(Value::as_str).filter(|d| !d.is_empty()) {
                    text.push_str(d);
                    n += 1;
                    let f = *first.get_or_insert_with(Instant::now);
                    let secs = f.elapsed().as_secs_f64();
                    {
                        // Sent with the next measurement.
                        let l = &mut self.state.lock().unwrap().live;
                        l.tokens = n;
                        l.first_ms = (f - t).as_millis() as u64;
                        l.per_second = if n > 1 && secs > 0.0 { (n - 1) as f64 / secs } else { 0.0 };
                    }
                    on_text(&text);
                }
                // The engine's own count at the end is the exact one.
                if let Some(tm) = v.get("timings").filter(|t| t.is_object()) {
                    self.live(|l| {
                        l.tokens = tm["predicted_n"].as_u64().unwrap_or(l.tokens);
                        l.per_second = tm["predicted_per_second"].as_f64().filter(|x| x.is_finite() && *x < 1e5).unwrap_or(l.per_second);
                    });
                }
            }
        }
        let text = plain(&text);
        if text.is_empty() { Err("The local AI had nothing to say.".into()) } else { Ok(text) }
    }
}

/// What the AI saw in a picture: how likely each question's answer is yes (0 to 1), and a description.
pub struct Seen {
    pub yes: Vec<f64>,
    pub about: String,
}

/// What to ask about a picture: each text starts with `intro`.
pub struct Look<'a> {
    pub intro: &'a str,
    pub questions: &'a [&'a str],
    pub describe: &'a str,
}

impl Ai {
    /// Looks at a picture (a JPEG): one small question after the other, because one big one gets many wrong.
    /// `step` is called before each. Everything stays on this PC, as with questions in words.
    pub async fn look(self: &Arc<Self>, device: &str, jpeg: &[u8], ask: &Look<'_>, step: impl Fn(usize) + Send + Sync) -> Result<Seen, String> {
        use base64::Engine as _;
        if !self.sees() {
            return Err("Gemma 4 can't see pictures yet: download that part first.".into());
        }
        let mut run = self.run.lock().await;
        self.ready(&mut run, self.eyes_model(), true, device).await?;
        let r = run.as_ref().unwrap();
        self.live(|l| {
            l.phase = "writing".into();
            (l.tokens, l.per_second, l.first_ms, l.total_ms) = (0, 0.0, 0, 0);
            l.peak = Usage::default();
        });
        let t = Instant::now();
        let picture = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpeg));
        let res = async {
            let mut yes = Vec::with_capacity(ask.questions.len());
            for (i, q) in ask.questions.iter().enumerate() {
                step(i);
                yes.push(likely_yes(&r.see(&picture, &format!("{} {q} Answer yes or no.", ask.intro), 1).await?));
            }
            step(ask.questions.len());
            let a = r.see(&picture, &format!("{} {}", ask.intro, ask.describe), 80).await?;
            Ok(Seen { yes, about: plain(whole_sentences(a.pointer("/message/content").and_then(Value::as_str).unwrap_or(""))) })
        }
        .await;
        *self.used.lock().unwrap() = Instant::now();
        self.live(|l| {
            l.phase = "ready".into();
            l.total_ms = t.elapsed().as_millis() as u64;
        });
        if res.is_err() {
            *run = None;
            self.live(|l| *l = Live { phase: "off".into(), ..Default::default() });
        }
        res
    }
}

impl Running {
    /// One question about a picture; the engine keeps the picture, so the next question about it is quick.
    async fn see(&self, picture: &str, text: &str, max_tokens: u32) -> Result<Value, String> {
        let fail = |e: reqwest::Error| format!("The local AI stopped answering: {}", crate::voice::chain(&e));
        let body = json!({
            "messages": [{ "role": "user", "content": [{ "type": "image_url", "image_url": { "url": picture } }, { "type": "text", "text": text }] }],
            "max_tokens": max_tokens, "temperature": 0, "cache_prompt": true, "logprobs": true, "top_logprobs": 8, "id_slot": 1,
        });
        // A slow processor takes its time over the first question.
        let ask = local_client(300)?.post(format!("http://127.0.0.1:{}/v1/chat/completions", self.port)).bearer_auth(&self.key).json(&body);
        let resp = ask.send().await.map_err(fail)?;
        if !resp.status().is_success() {
            return Err(format!("The local AI answered {}.", resp.status()));
        }
        Ok(resp.json::<Value>().await.map_err(fail)?["choices"][0].take())
    }
}

/// How likely the first word is a yes, against a no.
fn likely_yes(choice: &Value) -> f64 {
    let (mut yes, mut no) = (0.0, 1e-9);
    for c in choice.pointer("/logprobs/content/0/top_logprobs").and_then(Value::as_array).into_iter().flatten() {
        let p = c["logprob"].as_f64().unwrap_or(f64::NEG_INFINITY).exp();
        match c["token"].as_str().unwrap_or("").trim().to_lowercase().as_str() {
            "yes" => yes += p,
            "no" => no += p,
            _ => {}
        }
    }
    yes / (yes + no)
}

/// Without a last sentence that was cut off.
fn whole_sentences(t: &str) -> &str {
    let t = t.trim();
    t.rfind(['.', '!']).map_or(t, |i| &t[..=i])
}

/// Speech and the log want plain sentences: no markdown, no emoji.
pub fn plain(text: &str) -> String {
    let t: String = text
        .chars()
        .filter(|c| !matches!(c, '*' | '#' | '`' | '_') && !matches!(*c as u32, 0x2190..=0x2BFF | 0xFE00..=0xFE0F | 0x1F000..=0x1FAFF))
        .collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn threads() -> usize {
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    (n / 2).clamp(1, 6)
}

/// A client for the engine only: never through a proxy.
fn local_client(patience_s: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder().no_proxy().connect_timeout(Duration::from_secs(2)).read_timeout(Duration::from_secs(patience_s)).build().map_err(|e| e.to_string())
}

fn hidden(program: &Path) -> Command {
    let mut c = Command::new(program);
    if let Some(d) = program.parent() {
        c.current_dir(d);
    }
    crate::system_libraries(&mut c);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    c
}

/// The graphics card to use, as (engine's name, card name): the one the game should be on, never
/// split over the processor's own graphics.
fn pick_card(program: &Path) -> Option<(String, String)> {
    let out = hidden(program).args(["--list-devices", "--offline"]).stdin(Stdio::null()).output().ok()?;
    let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let main = crate::boostpc::detect(None).main_gpu().map(|g| g.name.clone());
    choose_card(&parse_cards(&text), main.as_deref())
}

/// "  Vulkan0: NVIDIA GeForce RTX 4070 (12282 MiB, 11000 MiB free)"
fn parse_cards(text: &str) -> Vec<(String, String, u64)> {
    text.lines()
        .filter_map(|l| {
            let (dev, rest) = l.trim().split_once(": ")?;
            let (name, mem) = rest.rsplit_once(" (")?;
            let mb = mem.split_whitespace().next()?.parse().ok()?;
            (mem.contains("MiB") && !dev.contains(' ')).then(|| (dev.to_owned(), name.trim().to_owned(), mb))
        })
        .collect()
}
fn choose_card(cards: &[(String, String, u64)], main: Option<&str>) -> Option<(String, String)> {
    let same = main.and_then(|m| cards.iter().find(|c| c.1.contains(m) || m.contains(&c.1)));
    same.or_else(|| cards.iter().max_by_key(|c| c.2)).map(|c| (c.0.clone(), c.1.clone()))
}

/// Unpacks only the server, its libraries and the licences, by file name.
fn unpack(archive: &Path, dir: &Path) -> Result<(), String> {
    let wanted = |n: &str| {
        let lib = n.ends_with(".dll") || n.contains(".so");
        n == ENGINE.program || n.starts_with("LICENSE") || (lib && !n.contains("-impl") && !n.contains("rpc")) || n.contains("llama-server-impl")
    };
    let tmp = dir.with_extension("new");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let e = |e: std::io::Error| format!("Couldn't unpack llama.cpp: {e}");
    let file = fs::File::open(archive).map_err(e)?;
    if cfg!(windows) {
        let mut z = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(|e| e.to_string())?;
            let Some(name) = f.enclosed_name().and_then(|p| p.file_name()?.to_str().map(str::to_owned)) else { continue };
            if f.is_file() && wanted(&name) {
                std::io::copy(&mut f, &mut fs::File::create(tmp.join(name)).map_err(e)?).map_err(e)?;
            }
        }
    } else {
        let mut t = tar::Archive::new(flate2::read::GzDecoder::new(file));
        for f in t.entries().map_err(e)? {
            let mut f = f.map_err(e)?;
            let Some(name) = f.path().ok().and_then(|p| p.file_name()?.to_str().map(str::to_owned)) else { continue };
            if !wanted(&name) {
                continue;
            }
            match f.header().entry_type() {
                tar::EntryType::Regular => {
                    f.unpack(tmp.join(&name)).map_err(e)?;
                }
                #[cfg(unix)]
                tar::EntryType::Symlink => {
                    if let Some(to) = f.link_name().ok().flatten().and_then(|p| p.file_name()?.to_str().map(str::to_owned)) {
                        std::os::unix::fs::symlink(to, tmp.join(&name)).map_err(e)?;
                    }
                }
                _ => {}
            }
        }
    }
    if !tmp.join(ENGINE.program).is_file() {
        return Err("The llama.cpp download has no server in it.".into());
    }
    let _ = fs::remove_dir_all(dir);
    fs::rename(&tmp, dir).map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_games_card() {
        let cards = parse_cards("Available devices:\n  Vulkan0: AMD Radeon(TM) Graphics (24000 MiB, 20000 MiB free)\n  Vulkan1: NVIDIA GeForce RTX 4070 (12282 MiB, 11000 MiB free)\n");
        assert_eq!(cards.len(), 2);
        assert_eq!(choose_card(&cards, Some("NVIDIA GeForce RTX 4070")).unwrap().0, "Vulkan1");
        assert_eq!(choose_card(&cards, None).unwrap().0, "Vulkan0");
        assert!(choose_card(&parse_cards("Available devices:\n  (none)\n"), Some("x")).is_none());
    }

    #[test]
    fn yes_against_no() {
        let c = |l: Value| json!({ "logprobs": { "content": [{ "top_logprobs": l }] } });
        let p = likely_yes(&c(json!([{ "token": "Yes", "logprob": -0.105 }, { "token": " no", "logprob": -2.3 }, { "token": "maybe", "logprob": -1.0 }])));
        assert!((p - 0.9).abs() < 0.01, "{p}");
        assert_eq!(likely_yes(&c(json!([]))), 0.0);
        assert_eq!(whole_sentences("A hill. It is green. The sky is"), "A hill. It is green.");
    }

    #[test]
    fn answers_become_plain_sentences() {
        assert_eq!(plain("**Hull** is at `48` percent.\n\n- Repair it 🚀"), "Hull is at 48 percent. - Repair it");
    }
}
