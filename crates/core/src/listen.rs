//! Built-in voice command recognition on this PC: Moonshine tiny (MIT), or if the player chooses,
//! one of NVIDIA's larger models, Parakeet TDT 0.6B v2 or Nemotron Speech Streaming 0.6B.
//!
//! It checks which phrase from the copilot's fixed list fits the recording best, and gives up
//! unless one phrase clearly wins. What was said is also written down, to compare it with the list,
//! to show it to the player, and for the local AI if the player lets it answer questions. It is
//! never sent anywhere, and no sound is kept. The player can read the commands out loud once; how
//! the recogniser writes them down in their voice is then remembered (my-voice.json). The models are
//! downloaded on request from fixed GitHub addresses and checked against fixed SHA-256 sums.

use crate::hostcost::{self, Job};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub use scdash_tts::stt::{to_16k, RATE};

/// A recogniser the player can choose. Each is one archive from a fixed GitHub address.
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    /// Its folder under listen/. Moonshine, the first one, lies in listen/ itself.
    folder: &'static str,
    url: &'static str,
    size: u64,
    sha256: &'static str,
    /// Files kept from the archive.
    files: &'static [&'static str],
    /// Memory while it is loaded, and room on the disk, in MB (measured).
    pub memory_mb: u32,
    pub disk_mb: u32,
}

pub const MODELS: &[Model] = &[
    Model {
        id: "moonshine",
        name: "Moonshine",
        folder: "",
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-moonshine-tiny-en-int8.tar.bz2",
        size: 107_600_538,
        sha256: "d5fe6ec4334fef36255b2a4010412cad4c007e33103fec62fb5d17cad88086f2",
        files: &["preprocess.onnx", "encode.int8.onnx", "uncached_decode.int8.onnx", "tokens.txt", "LICENSE"],
        memory_mb: 190,
        disk_mb: 80,
    },
    Model {
        id: "parakeet",
        name: "Parakeet",
        folder: "parakeet",
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8.tar.bz2",
        size: 482_423_982,
        sha256: "32138e576b4f074155bb3c51f3a7c242c741948b5fce2c6e670cfbf43ccd4775",
        files: scdash_tts::nemo::PARAKEET_FILES,
        memory_mb: 940,
        disk_mb: 660,
    },
    Model {
        id: "nemotron",
        name: "Nemotron",
        folder: "nemotron",
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemotron-speech-streaming-en-0.6b-1120ms-int8-2026-04-25.tar.bz2",
        size: 463_945_058,
        sha256: "840c48deed02d4a5975716e7b12dc0a8b1ba620776c6366f7e5677d8907edd73",
        files: scdash_tts::nemo::NEMOTRON_FILES,
        memory_mb: 760,
        disk_mb: 660,
    },
];

pub fn model(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

pub(crate) enum Engine {
    Moonshine(scdash_tts::stt::Moonshine),
    Nemo(scdash_tts::nemo::Nemo),
}

impl Engine {
    pub(crate) fn load(m: &Model, runtime: &Path, dir: &Path) -> Result<Self, String> {
        use scdash_tts::nemo::{Kind, Nemo};
        Ok(match m.id {
            "parakeet" => Self::Nemo(Nemo::load(runtime, dir, Kind::Parakeet)?),
            "nemotron" => Self::Nemo(Nemo::load(runtime, dir, Kind::Nemotron)?),
            _ => Self::Moonshine(scdash_tts::stt::Moonshine::load(runtime, dir)?),
        })
    }

    pub(crate) fn transcribe(&mut self, audio: &[f32]) -> Result<String, String> {
        match self {
            Self::Moonshine(m) => m.transcribe(audio),
            Self::Nemo(m) => m.transcribe(audio),
        }
    }

    /// How well each phrase fits: by its sound, or for the larger models by what they wrote down.
    fn score(&mut self, audio: &[f32], said: &str, phrases: &[scdash_tts::stt::Phrase]) -> Result<Vec<(String, f32)>, String> {
        match self {
            Self::Moonshine(m) => m.score(audio, phrases),
            Self::Nemo(_) => Ok(score_written(said, phrases)),
        }
    }
}

/// How far `said` is from each phrase, on the scale that `decide` and SUGGEST_FLOOR use: up to a
/// quarter of the letters may differ for a command, and up to about a third for "did you mean".
fn score_written(said: &str, phrases: &[scdash_tts::stt::Phrase]) -> Vec<(String, f32)> {
    let t = crate::copilot::normalize(said);
    if t.is_empty() {
        return Vec::new();
    }
    let per = scdash_tts::stt::ACCEPT / 0.25;
    phrases.iter().map(|p| (p.phrase.clone(), p.forms.iter().map(|f| apart(&t, &crate::copilot::normalize(f))).fold(1.0, f32::min) * per)).collect()
}

/// How the model writes some phrases (letters said one by one, hyphens).
const ALIASES: &[(&str, &[&str])] = &[
    ("scm mode", &["S. C. M. mode", "SCM mode"]),
    ("vtol", &["VTOL", "V-TOL", "Vee tol", "V. T. O. L."]),
    ("g safe", &["G safe", "G-safe", "Gsafe"]),
    ("reset g meter", &["Reset G meter", "Reset G-meter"]),
    ("eta", &["ETA", "E. T. A.", "Ada"]),
    ("how am i", &["How am I?", "How am I"]),
    ("ping", &["Send a ping", "Send ping", "Ping radar", "Ping the radar"]),
    ("gimbals", &["Gimbal"]),
    ("fill with water", &["Fill it with water", "Fill this with water", "Fill in with water", "Fill the ground with water", "Feel with water"]),
    ("no water below", &["There is no water below", "There's no water below", "No water below me", "There is no water below me", "There's no water below me"]),
    ("no water here", &["There is no water here", "There's no water here", "There is no water", "There's no water"]),
    ("this is not water", &["This isn't water", "That's not water", "It's not water"]),
    ("island below", &["Island below me", "There is an island below", "There's an island below", "Islands below", "An island below"]),
    ("this is a beach", &["Beach here", "This is the beach", "I am on the beach", "I'm on the beach"]),
    ("report card", &["Report cards", "Report car", "Report card please"]),
    ("support card", &["Support cards", "Support car"]),
    ("order card", &["Order cards", "Order car", "Ordercard"]),
    ("another line", &["Another lie", "An other line", "Another line please"]),
    ("close card", &["Close the card", "Close cards", "Close car"]),
    ("map terrain", &["Map terrains", "Map train", "Mark terrain", "Mark the terrain"]),
    ("undo mark", &["Undo the mark", "Undo the last mark", "Undo Mark"]),
    ("find the marker", &["Find the marker please", "Find the markers"]),
    ("base is here", &["The base is here", "My base is here", "This is the base", "This is the main base", "Main base is here"]),
    ("move base here", &["Move the base here", "Move my base here", "Put the base here"]),
    ("stop filling", &["Stop the water", "Stop filling water"]),
    ("save the last minute", &["Save clip", "Save the clip", "Save that clip", "Clip that"]),
    ("where am i", &["Where am I?", "Where am I"]),
];

#[derive(Default)]
struct State {
    downloading: Option<&'static str>,
    done_bytes: u64,
    unpacking: bool,
    error: Option<String>,
}

pub struct Listen {
    dir: PathBuf,
    state: Mutex<State>,
    chosen: Mutex<&'static Model>,
    engine: Mutex<Option<(&'static str, Result<Engine, String>)>>,
    learned: Mutex<Learned>,
}

/// Command phrase to the ways the recogniser wrote it down when the player said it.
pub type Learned = std::collections::BTreeMap<String, Vec<String>>;
const LEARNED: &str = "my-voice.json";
const PER_PHRASE: usize = 6;

/// What came of reading one phrase out loud.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Taught {
    pub phrase: String,
    pub said: String,
    /// "knew" (understood already), "learned" or "refused".
    pub result: &'static str,
    pub why: String,
}

/// The commands, plus the answers to "did you mean" when `choosing`, with every way to write them.
fn phrase_list(choosing: bool, learned: &Learned) -> Vec<scdash_tts::stt::Phrase> {
    let mut v: Vec<scdash_tts::stt::Phrase> = crate::copilot::PHRASES
        .iter()
        .map(|(p, _)| {
            let mut also: Vec<&str> = ALIASES.iter().find(|(a, _)| a == p).map(|(_, v)| v.to_vec()).unwrap_or_default();
            also.extend(learned.get(*p).into_iter().flatten().map(String::as_str));
            scdash_tts::stt::Phrase { phrase: (*p).to_owned(), forms: scdash_tts::stt::forms(p, &also) }
        })
        .collect();
    if choosing {
        v.extend(CHOICES.iter().map(|(p, a)| scdash_tts::stt::Phrase { phrase: (*p).to_owned(), forms: scdash_tts::stt::forms(p, a) }));
    }
    v
}

/// The phrase that `said` is, word for word. Saying it several times in a row is still one command.
pub fn match_said(said: &str, choosing: bool, learned: &Learned) -> Option<String> {
    use crate::copilot::normalize;
    let t = normalize(said);
    if t.is_empty() {
        return None;
    }
    let is = |form: &str| {
        let f = normalize(form);
        !f.is_empty() && (t == f || (t.len() > f.len() && t.split(' ').count() % f.split(' ').count() == 0 && t.split(' ').zip(f.split(' ').cycle()).all(|(a, b)| a == b)))
    };
    // The list's own words first, so that nothing learned can take their place.
    let own = crate::copilot::PHRASES.iter().find(|(p, _)| is(p)).map(|(p, _)| *p);
    let known = || ALIASES.iter().find(|(_, v)| v.iter().any(|f| is(f))).map(|(p, _)| *p);
    let choice = || CHOICES.iter().find(|(p, v)| choosing && (is(p) || v.iter().any(|f| is(f)))).map(|(p, _)| *p);
    let mine = || learned.iter().find(|(p, v)| crate::meaning::resolve(p).is_some() && v.iter().any(|f| is(f))).map(|(p, _)| p.as_str());
    own.or_else(known).or_else(choice).or_else(mine).map(str::to_owned)
}

/// The phrase that clearly wins. Two phrases for the same thing ("ping", "radar ping") don't
/// compete with each other.
fn pick(scores: &[(String, f32)]) -> Option<String> {
    let command = |p: &str| crate::copilot::PHRASES.iter().find(|(x, _)| *x == p).map(|(_, c)| *c);
    let best = command(&scores.first()?.0);
    let rivals: Vec<(String, f32)> = scores.iter().enumerate().filter(|(i, (p, _))| *i == 0 || best.is_none() || command(p) != best).map(|(_, x)| x.clone()).collect();
    scdash_tts::stt::decide(&rivals).map(|h| h.phrase)
}

/// How different two texts are, from 0 (the same letters) to 1.
pub(crate) fn apart(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().filter(|c| *c != ' ').collect(), b.chars().filter(|c| *c != ' ').collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let here = (diagonal + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = here;
        }
    }
    row[b.len()] as f32 / a.len().max(b.len()).max(1) as f32
}

/// Whether what was heard is worth remembering for `phrase` (false: understood already), or why not.
fn teachable(phrase: &str, h: &Hearing, learned: &Learned) -> Result<bool, String> {
    // Short everyday words, and what the model tends to write for noise.
    const EVERYDAY: &[&str] = &["the", "a", "i", "you", "it", "and", "oh", "uh", "um", "ah", "hm", "yes", "yeah", "yep", "no", "nope", "ok", "okay", "hi", "hey", "hello", "bye", "so", "well", "thanks", "thank you", "what", "go", "on", "off", "up", "down", "one", "two", "three", "to", "too", "stop", "help", "wait"];
    let command = |p: &str| crate::copilot::PHRASES.iter().find(|(x, _)| *x == p).map(|(_, c)| *c);
    let said = h.said.as_deref().unwrap_or("");
    let t = crate::copilot::normalize(said);
    if t.is_empty() && h.heard.as_deref().is_some_and(|p| command(p) == command(phrase)) {
        return Ok(false);
    }
    if t.is_empty() {
        return Err("I didn't make out any words. Try again, a little louder or slower.".into());
    }
    if let Some(p) = match_said(said, true, learned) {
        return if p == phrase || (command(&p).is_some() && command(&p) == command(phrase)) { Ok(false) } else { Err(format!("That sounded like \u{201c}{p}\u{201d}, which is another command.")) };
    }
    if let Some(p) = h.heard.as_deref().filter(|p| command(p) != command(phrase)) {
        return Err(format!("That sounded more like \u{201c}{p}\u{201d}, which is another command."));
    }
    if EVERYDAY.contains(&t.as_str()) || t.chars().count() < 3 {
        return Err(format!("I heard \u{201c}{t}\u{201d}. That's too common a word to remember for a command."));
    }
    // Read the wrong line, or a different word altogether: it must look most like the phrase asked for.
    let (mut own, mut other) = (f32::MAX, (f32::MAX, ""));
    for (p, c) in crate::copilot::PHRASES {
        let aliases = ALIASES.iter().find(|(a, _)| a == p).map(|(_, v)| *v).unwrap_or(&[]);
        let d = std::iter::once(p).chain(aliases).map(|f| apart(&t, &crate::copilot::normalize(f))).fold(f32::MAX, f32::min);
        if Some(*c) == command(phrase) {
            own = own.min(d);
        } else if d < other.0 {
            other = (d, p);
        }
    }
    // A tie goes by the sound.
    let sounds_right = h.top.first().is_some_and(|(p, _)| command(p) == command(phrase));
    let closer = other.0 < own || (other.0 == own && !sounds_right);
    if own > 0.8 || closer {
        return Err(if closer && other.0 < 0.7 { format!("I heard \u{201c}{t}\u{201d}, which is closer to \u{201c}{}\u{201d}.", other.1) } else { format!("I heard \u{201c}{t}\u{201d}, which is too different to remember.") });
    }
    if t.split(' ').count() > phrase.split(' ').count() + 2 || crate::copilot::is_question(said, Some(phrase)) {
        return Err(format!("I heard \u{201c}{}\u{201d}. Say only the command.", said.trim()));
    }
    Ok(true)
}

/// Closest phrases scoring below this are not offered as "did you mean".
pub const SUGGEST_FLOOR: f32 = scdash_tts::stt::ACCEPT - 1.6;

/// Words that answer a "did you mean" question (said after a new push-to-talk press).
pub const CHOICES: &[(&str, &[&str])] = &[("one", &["1", "Number one", "Option one"]), ("two", &["2", "Number two", "Option two", "To", "Too"]), ("three", &["3", "Number three", "Option three"]), ("four", &["4", "Number four", "Option four", "For"]), ("five", &["5", "Number five", "Option five"]), ("six", &["6", "Number six", "Option six"]), ("seven", &["7", "Number seven", "Option seven"]), ("eight", &["8", "Number eight", "Option eight", "Ate"]), ("nine", &["9", "Number nine", "Option nine"]), ("cancel", &["No", "Never mind", "None", "None of them"]), ("yes", &["Yeah", "Yep", "Yes please", "Correct", "Confirm"])];

/// What one recording sounded like: the phrase if one clearly won, and the closest phrases with
/// their scores either way (shown in the voice log, and offered as "did you mean").
#[derive(Debug, Clone, Default)]
pub struct Hearing {
    pub heard: Option<String>,
    pub top: Vec<(String, f32)>,
    pub had_speech: bool,
    /// What was said, word for word.
    pub said: Option<String>,
}

impl Listen {
    pub fn new(dir: PathBuf) -> Arc<Self> {
        let learned = std::fs::read(dir.join(LEARNED)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Arc::new(Self { dir, state: Mutex::default(), chosen: Mutex::new(&MODELS[0]), engine: Mutex::new(None), learned: Mutex::new(learned) })
    }

    fn folder(&self, m: &Model) -> PathBuf {
        if m.folder.is_empty() { self.dir.clone() } else { self.dir.join(m.folder) }
    }

    fn has(&self, m: &Model) -> bool {
        let dir = self.folder(m);
        m.files.iter().all(|f| dir.join(f).is_file())
    }

    /// The player's choice. The one in use before leaves the memory.
    pub fn choose(&self, id: &str) {
        let Some(m) = model(id) else { return };
        *self.chosen.lock().unwrap() = m;
        self.let_go();
    }

    /// Frees the loaded recogniser if it is no longer the one in use. Not while it is busy: then
    /// the next recording does it.
    fn let_go(&self) {
        let now = self.active().map(|m| m.id);
        if let Ok(mut e) = self.engine.try_lock() {
            if e.as_ref().is_some_and(|(id, _)| Some(*id) != now) {
                *e = None;
                scdash_tts::nemo::give_back_memory();
                hostcost::unloaded(Job::Listen);
            }
        }
    }

    /// The recogniser in use: the chosen one, or until that is downloaded, one that is.
    pub fn active(&self) -> Option<&'static Model> {
        let chosen = *self.chosen.lock().unwrap();
        std::iter::once(chosen).chain(MODELS).find(|m| self.has(m))
    }

    pub fn installed(&self) -> bool {
        self.active().is_some()
    }

    fn load_error(&self) -> Option<String> {
        let now = self.active()?.id;
        match &*self.engine.lock().unwrap() {
            Some((id, Err(e))) if *id == now => Some(e.clone()),
            _ => None,
        }
    }

    pub fn ready(&self) -> bool {
        self.installed() && crate::voice::runtime_path().is_some() && self.load_error().is_none()
    }

    pub fn status(&self) -> Value {
        let load_error = self.load_error();
        let active = self.active();
        let chosen = *self.chosen.lock().unwrap();
        let st = self.state.lock().unwrap();
        json!({
            "model": chosen.id,
            "name": chosen.name,
            "active": active.map(|m| m.id),
            "activeName": active.map(|m| m.name),
            "models": MODELS.iter().map(|m| json!({ "id": m.id, "name": m.name, "installed": self.has(m), "sizeMb": (m.size as f64 / 1_000_000.0).round(), "memoryMb": m.memory_mb, "diskMb": m.disk_mb })).collect::<Vec<_>>(),
            "installed": self.has(chosen),
            "runtime": crate::voice::runtime_path().is_some(),
            "ready": active.is_some() && crate::voice::runtime_path().is_some() && load_error.is_none(),
            "downloading": st.downloading.is_some(),
            "downloadingName": st.downloading.and_then(model).map(|m| m.name),
            "unpacking": st.unpacking,
            "progress": st.downloading.and_then(model).map_or(0.0, |m| st.done_bytes as f64 / m.size as f64),
            "sizeMb": (st.downloading.and_then(model).unwrap_or(chosen).size as f64 / 1_000_000.0).round(),
            "memoryMb": chosen.memory_mb,
            "error": st.error.clone().or(load_error),
            "folder": self.folder(chosen).display().to_string(),
            "learned": *self.learned.lock().unwrap(),
        })
    }

    /// Downloads the chosen recogniser.
    pub fn start_download(self: &Arc<Self>) -> bool {
        let m = *self.chosen.lock().unwrap();
        {
            let mut st = self.state.lock().unwrap();
            if st.downloading.is_some() {
                return false;
            }
            *st = State { downloading: Some(m.id), ..Default::default() };
        }
        let me = self.clone();
        tokio::spawn(async move {
            let part = me.dir.join(format!("{}.download", m.id));
            let r = me.download(m, &part).await;
            let _ = std::fs::remove_file(&part);
            {
                let mut st = me.state.lock().unwrap();
                *st = State { error: r.err(), ..Default::default() };
            }
            // Load it afresh, off this thread: a recording may be using the engine.
            let _ = tokio::task::spawn_blocking(move || { *me.engine.lock().unwrap() = None; hostcost::unloaded(Job::Listen) }).await;
        });
        true
    }

    async fn download(&self, m: &'static Model, part: &Path) -> Result<(), String> {
        use tokio::io::AsyncWriteExt;
        let disk = |e: std::io::Error| format!("Couldn't save the download: {e}");
        tokio::fs::create_dir_all(&self.dir).await.map_err(|e| format!("Couldn't create the speech folder: {e}"))?;
        let client = crate::voice::download_client()?;
        let mut resp = client.get(m.url).send().await.map_err(|e| format!("Download failed: {}", crate::voice::chain(&e)))?;
        if !resp.status().is_success() {
            return Err(format!("Download failed: {}", resp.status()));
        }
        let mut file = tokio::fs::File::create(part).await.map_err(disk)?;
        let (mut hash, mut got) = (Sha256::new(), 0u64);
        while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Download failed: {e}"))? {
            got += chunk.len() as u64;
            if got > m.size {
                return Err("The download is bigger than expected, so it wasn't kept.".into());
            }
            hash.update(&chunk);
            file.write_all(&chunk).await.map_err(disk)?;
            self.state.lock().unwrap().done_bytes = got;
        }
        file.flush().await.map_err(disk)?;
        drop(file);
        if crate::update::hex(&hash.finalize()) != m.sha256 {
            return Err("The download didn't match its checksum, so it wasn't kept. Try again.".into());
        }
        self.state.lock().unwrap().unpacking = true;
        let (part, dir) = (part.to_owned(), self.folder(m));
        tokio::task::spawn_blocking(move || extract(std::io::BufReader::new(std::fs::File::open(&part).map_err(|e| e.to_string())?), &dir, m.files)).await.map_err(|e| e.to_string())?
    }

    /// Deletes the chosen recogniser's files.
    pub fn remove(&self) -> Result<(), String> {
        if self.state.lock().unwrap().downloading.is_some() {
            return Err("Wait for the download to finish.".into());
        }
        let m = *self.chosen.lock().unwrap();
        if self.engine.lock().unwrap().take().is_some() {
            scdash_tts::nemo::give_back_memory();
        }
        let dir = self.folder(m);
        for f in m.files {
            let p = dir.join(f);
            if p.exists() {
                std::fs::remove_file(&p).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    fn with_engine<T>(&self, f: impl FnOnce(&mut Engine) -> Result<T, String>) -> Result<T, String> {
        let mut engine = self.engine.lock().unwrap();
        let m = self.active().ok_or("The speech model isn't downloaded yet.")?;
        if engine.as_ref().is_none_or(|(id, _)| *id != m.id) {
            let rt = crate::voice::runtime_path().ok_or("ONNX Runtime (onnxruntime.dll) is missing next to the app.")?;
            // The one before goes first, so that both are never in memory together.
            if engine.take().is_some() {
                scdash_tts::nemo::give_back_memory();
                hostcost::unloaded(Job::Listen);
            }
            *engine = Some((m.id, hostcost::loading(Job::Listen, || Engine::load(m, &rt, &self.folder(m)))));
        }
        match &mut engine.as_mut().unwrap().1 {
            Ok(m) => f(m),
            Err(e) => Err(e.clone()),
        }
    }

    /// Loads the recogniser if it isn't yet: the larger ones take a second or two, which passes
    /// while the player speaks. Call from a thread of its own.
    pub fn warm(&self) {
        let _ = self.with_engine(|_| Ok(()));
    }

    /// What a 16 kHz mono recording says, and which phrase that is, if one clearly fits. With
    /// `choosing`, the answers to a "did you mean" question count too. With `long`, it may be a
    /// whole question. CPU work: call from a blocking thread.
    pub fn hear_detail(&self, audio_16k: &[f32], choosing: bool, long: bool) -> Result<Hearing, String> {
        let learned = self.learned.lock().unwrap().clone();
        self.hear_with(audio_16k, choosing, long, &learned)
    }

    fn hear_with(&self, audio_16k: &[f32], choosing: bool, long: bool, learned: &Learned) -> Result<Hearing, String> {
        let Some(speech) = scdash_tts::stt::trim_speech(audio_16k) else { return Ok(Hearing::default()) };
        let speech: Vec<f32> = speech.iter().take(RATE as usize * if long { 14 } else { 8 }).copied().collect();
        self.with_engine(|m| self.understand(m, &speech, choosing, learned))
    }

    fn understand(&self, m: &mut Engine, speech: &[f32], choosing: bool, learned: &Learned) -> Result<Hearing, String> {
        let said = m.transcribe(speech)?;
        // Written down word for word: no need to look further.
        if let Some(p) = match_said(&said, choosing, learned) {
            return Ok(Hearing { heard: Some(p.clone()), top: vec![(p, 0.0)], had_speech: true, said: Some(said) });
        }
        // In other words, but clear ("enable my lights").
        if let Some(p) = crate::meaning::understand(&said) {
            return Ok(Hearing { heard: Some(p.clone()), top: vec![(p, 0.0)], had_speech: true, said: Some(said) });
        }
        // "Don't ..." is never a command, however much it sounds like one.
        if crate::meaning::negated(&said) {
            return Ok(Hearing { had_speech: true, said: Some(said), ..Default::default() });
        }
        // Nobody takes this long to say a command.
        if speech.len() > RATE as usize * 8 {
            return Ok(Hearing { had_speech: true, said: Some(said), ..Default::default() });
        }
        let mut scores = m.score(speech, &said, &phrase_list(choosing, learned))?;
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        let heard = pick(&scores);
        scores.truncate(3);
        Ok(Hearing { heard, top: scores, had_speech: true, said: Some(said) })
    }

    /// Only the words of a 16 kHz mono recording, without looking for a command. None: nobody spoke.
    pub fn words(&self, audio_16k: &[f32]) -> Result<Option<String>, String> {
        self.words_of(audio_16k, 8)
    }

    /// The same for a longer message.
    pub fn words_of(&self, audio_16k: &[f32], seconds: usize) -> Result<Option<String>, String> {
        let Some(speech) = scdash_tts::stt::trim_speech(audio_16k) else { return Ok(None) };
        let speech: Vec<f32> = speech.iter().take(RATE as usize * seconds).copied().collect();
        self.with_engine(|m| m.transcribe(&speech)).map(|s| Some(s).filter(|s| !s.trim().is_empty()))
    }

    // ---------------------------------------------------------------- the player's own voice

    /// How the recogniser writes down each phrase when this player says it.
    pub fn learned(&self) -> Learned {
        self.learned.lock().unwrap().clone()
    }

    /// The player read `phrase` out loud: remember how it was written down, unless that could be
    /// mistaken for something else. Never runs a command.
    pub fn teach(&self, phrase: &str, audio_16k: &[f32]) -> Result<Taught, String> {
        let before = self.learned();
        let h = self.hear_with(audio_16k, false, false, &before)?;
        let said = h.said.clone().unwrap_or_default();
        let (result, why) = match teachable(phrase, &h, &before) {
            Ok(false) => ("knew", String::new()),
            Ok(true) => {
                let mut all = self.learned.lock().unwrap();
                let list = all.entry(phrase.to_owned()).or_default();
                list.push(said.trim_end_matches(['.', ',', '!', ' ']).to_owned());
                if list.len() > PER_PHRASE {
                    list.remove(0);
                }
                self.save(&all)?;
                ("learned", String::new())
            }
            Err(why) => ("refused", why),
        };
        Ok(Taught { phrase: phrase.to_owned(), said, result, why })
    }

    /// The player confirmed what they meant by these words: next time it is clear at once.
    pub fn remember(&self, phrase: &str, said: &str) {
        let mut all = self.learned.lock().unwrap();
        let t = crate::copilot::normalize(said);
        if t.split(' ').count() < 2 || t.len() > 80 || crate::meaning::negated(said) || crate::meaning::resolve(phrase).is_none() || match_said(said, true, &all).is_some() {
            return;
        }
        let list = all.entry(phrase.to_owned()).or_default();
        list.push(said.trim().trim_end_matches(['.', ',', '!']).to_owned());
        if list.len() > PER_PHRASE {
            list.remove(0);
        }
        let _ = self.save(&all);
    }

    /// Forgets what was learned for one phrase, or for all.
    pub fn forget(&self, phrase: Option<&str>) -> Result<(), String> {
        let mut all = self.learned.lock().unwrap();
        match phrase {
            Some(p) => drop(all.remove(p)),
            None => all.clear(),
        }
        self.save(&all)
    }

    fn save(&self, all: &Learned) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(self.dir.join(LEARNED), serde_json::to_vec_pretty(all).unwrap_or_default())).map_err(|e| format!("Couldn't save it: {e}"))
    }
}

/// Unpacks only the files we use, by their file names (paths in the archive are ignored).
fn extract(tar_bz2: impl std::io::Read, dir: &Path, keep: &[&str]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't create the speech folder: {e}"))?;
    let mut ar = tar::Archive::new(bzip2::read::BzDecoder::new(tar_bz2));
    let mut found = 0;
    for entry in ar.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().map_err(|e| e.to_string())?.into_owned();
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else { continue };
        let depth = path.components().filter(|c| matches!(c, std::path::Component::Normal(_))).count();
        if !keep.contains(&name.as_str()) || depth > 2 || !entry.header().entry_type().is_file() {
            continue;
        }
        let part = dir.join(format!("{name}.part"));
        let r = std::fs::File::create(&part).and_then(|mut f| std::io::copy(&mut entry, &mut f)).and_then(|_| std::fs::rename(&part, dir.join(&name)));
        if let Err(e) = r {
            let _ = std::fs::remove_file(&part);
            return Err(format!("Couldn't unpack the download: {e}"));
        }
        found += 1;
    }
    if found < keep.len() {
        return Err("The speech download is missing files.".into());
    }
    Ok(())
}

/// 16 kHz mono from a little-endian f32 body (the Copilot page's mic test).
pub fn f32_body(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).filter(|x| x.is_finite()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_phrase_has_forms() {
        let l = Listen::new(std::env::temp_dir().join("scdash-listen-none"));
        let list = phrase_list(false, &l.learned());
        assert_eq!(list.len(), crate::copilot::PHRASES.len());
        assert!(list.iter().all(|p| p.forms.len() >= 3));
        assert!(!l.installed());
        assert!(l.hear_detail(&vec![0.0; 16000], false, false).unwrap().heard.is_none());
    }

    fn heard(said: &str, heard: Option<&str>) -> Hearing {
        Hearing { heard: heard.map(str::to_owned), had_speech: true, said: Some(said.into()), ..Default::default() }
    }

    #[test]
    fn words_match_phrases() {
        let mut mine = Learned::new();
        mine.insert("gimbals".into(), vec!["Jimboza".into(), "Lights on".into()]);
        mine.insert("not a command".into(), vec!["Blah".into()]);
        let m = |s: &str| match_said(s, false, &mine);
        assert_eq!(m("Ping.").as_deref(), Some("ping"));
        assert_eq!(m("Ping, ping, ping!").as_deref(), Some("ping"), "one press however often it is said");
        assert_eq!(m("Send a ping.").as_deref(), Some("ping"));
        assert_eq!(m("Jimboza.").as_deref(), Some("gimbals"));
        assert_eq!(m("Lights on.").as_deref(), Some("lights on"), "learned words never take a command's place");
        for no in ["Blah", "One.", "", "Ping gear down", "Should I ping?", "Ping ten times"] {
            assert_eq!(m(no), None, "{no}");
        }
        assert_eq!(match_said("One.", true, &mine).as_deref(), Some("one"));
    }

    #[test]
    fn learns_only_what_cant_be_mistaken() {
        let l = Learned::new();
        assert_eq!(teachable("gimbals", &heard("Jimboza.", None), &l), Ok(true));
        assert_eq!(teachable("ping", &heard("Radar ping.", Some("radar ping")), &l), Ok(false));
        assert_eq!(teachable("gear up", &heard("Gear up", Some("gear up")), &l), Ok(false));
        for (p, said, h) in [("gear up", "Gear down.", Some("gear down")), ("gear up", "Gear done.", Some("gear down")), ("ping", "", None), ("ping", "You", None), ("ping", "One", None), ("vtol", "Jimbels", None), ("vtol", "Vital", None), ("ping", "Banana", None), ("ping", "Can you send a ping now please?", None)] {
            assert!(teachable(p, &heard(said, h), &l).is_err(), "{p}: {said}");
        }
        for (p, said) in [("scm mode", "Skimode"), ("g safe", "G. save."), ("unlock doors", "Unlocked doors."), ("ping", "Pinker"), ("gimbals", "Jim bulls.")] {
            assert_eq!(teachable(p, &heard(said, None), &l), Ok(true), "{p}: {said}");
        }
        let tie = |top: &str| Hearing { top: vec![(top.into(), -3.0)], ..heard("Sealed power.", None) };
        assert_eq!(teachable("shield power", &tie("shield power"), &l), Ok(true));
        assert!(teachable("shield power", &tie("weapon power"), &l).is_err());
        // Two commands can't share a learned word.
        let taken: Learned = [("gimbals".to_owned(), vec!["Jimboza".to_owned()])].into();
        assert!(teachable("vtol", &heard("Jimboza", None), &taken).is_err());
        assert_eq!(pick(&[("ping".into(), -2.0), ("radar ping".into(), -2.1), ("vtol".into(), -4.0)]).as_deref(), Some("ping"));
        assert_eq!(pick(&[("gear up".into(), -2.0), ("gear down".into(), -2.1)]), None);
    }

    #[test]
    fn written_words_find_the_command() {
        let list = phrase_list(false, &Learned::new());
        let find = |said: &str| { let mut s = score_written(said, &list); s.sort_by(|a, b| b.1.total_cmp(&a.1)); (pick(&s), s) };
        for (said, want) in [("Gear done.", "gear down"), ("Unlocked doors.", "unlock doors"), ("Gimbels", "gimbals"), ("Previous vapant", "previous waypoint"), ("Save Favorant", "save favorite")] {
            assert_eq!(find(said).0.as_deref(), Some(want), "{said}");
        }
        for no in ["Hello there my friend.", "What a lovely day it is", "Banana", "Gear", "Weapon", "Next weapon.", "Open the bay", "He is right behind me", "That was close.", "Let's go to the station", "Turn left", "Nice one", "Good morning", "Look at that", "Stop it", "My ship", "I'm hit", "Fire", "Land here", "Where is he"] {
            assert_eq!(find(no).0, None, "{no}: {:?}", &find(no).1[..2]);
        }
        assert!(score_written("...", &list).is_empty());
    }

    #[test]
    fn uses_the_chosen_model_or_one_that_is_there() {
        let dir = std::env::temp_dir().join(format!("scdash-choose-{}", std::process::id()));
        let l = Listen::new(dir.clone());
        let put = |m: &Model| { std::fs::create_dir_all(l.folder(m)).unwrap(); m.files.iter().for_each(|f| std::fs::write(l.folder(m).join(f), b"x").unwrap()) };
        l.choose("parakeet");
        assert!(l.active().is_none() && !l.ready());
        put(&MODELS[0]);
        assert_eq!(l.active().unwrap().id, "moonshine", "until Parakeet is downloaded");
        assert_eq!((l.status()["model"].as_str(), l.status()["installed"].as_bool()), (Some("parakeet"), Some(false)));
        put(&MODELS[1]);
        assert_eq!(l.active().unwrap().id, "parakeet");
        l.choose("no such model");
        l.remove().unwrap();
        assert_eq!(l.active().unwrap().id, "moonshine", "only the chosen one is removed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every command in made-up voices, quiet and noisy, and talk that is no command.
    /// SCDASH_ORT=… SCDASH_KOKORO=dir SCDASH_MOONSHINE=dir SCDASH_PARAKEET=dir SCDASH_NEMOTRON=dir
    /// cargo test --release -p scdash-core -- --ignored compares_the_models --nocapture
    #[test]
    #[ignore]
    fn compares_the_models() {
        let var = |k: &str| PathBuf::from(std::env::var(k).unwrap());
        let (ort, tts) = (var("SCDASH_ORT"), var("SCDASH_KOKORO"));
        const TALK: &[&str] = &["He is right behind me, break left.", "I need more ammo for this ship.", "Where is the next target?", "Can you help me with this one?", "Let's go to the station.", "The doors over there are closed.", "My gear is in the cargo bay.", "What a beautiful planet.", "Turn left at the hangar.", "I had fuel this morning."];
        let mut voice = scdash_tts::Kokoro::load(&ort, &tts.join("kokoro-v1.0.int8.onnx"), &tts.join("voices-v1.0.bin")).unwrap();
        let mut x = 7u32;
        let mut sounds: Vec<(Option<&str>, &str, &str, Vec<f32>)> = Vec::new();
        let (step, first) = (std::env::var("EVERY").ok().and_then(|n| n.parse().ok()).unwrap_or(1), std::env::var("FROM").ok().and_then(|n| n.parse().ok()).unwrap_or(0));
        for (i, (text, command)) in crate::copilot::PHRASES.iter().map(|(p, _)| (*p, true)).chain(TALK.iter().map(|t| (*t, false))).enumerate().skip(first).step_by(step) {
            for (v, noise) in [(["am_michael", "bm_george"][i % 2], 0.0f32), (["af_heart", "am_adam"][i % 2], 0.02)] {
                let speech = voice.synth(text, v, 1.05).unwrap();
                let gap = vec![0.0; 12_000];
                let mut low = 0.0f32;
                let sound: Vec<f32> = gap.iter().chain(&speech).chain(&gap).map(|s| { x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); low = low * 0.9 + ((x >> 16) as f32 / 32_768.0 - 1.0) * 0.3; s * 0.5 + low * noise }).collect();
                sounds.push((command.then_some(text), text, if noise > 0.0 { "noisy" } else { "quiet" }, to_16k(&sound, 24_000, 1)));
            }
        }
        drop(voice);
        let command = |p: &str| crate::copilot::PHRASES.iter().find(|(x, _)| *x == p).map(|(_, c)| *c);
        for (m, key) in MODELS.iter().zip(["SCDASH_MOONSHINE", "SCDASH_PARAKEET", "SCDASH_NEMOTRON"]) {
            let mut engine = Engine::load(m, &ort, &var(key)).unwrap();
            let l = Listen::new(std::env::temp_dir().join("scdash-listen-none"));
            let (mut right, mut wrong, mut offered, mut all, mut took, mut false_hits) = (0, 0, 0, 0, std::time::Duration::ZERO, 0);
            for (want, text, level, sound) in &sounds {
                let t = std::time::Instant::now();
                let h = l.understand(&mut engine, scdash_tts::stt::trim_speech(sound).unwrap(), false, &Learned::new()).unwrap();
                took += t.elapsed();
                let got = h.heard.as_deref();
                match want {
                    Some(w) => {
                        all += 1;
                        if got.and_then(command) == command(w) && got.is_some() {
                            right += 1;
                            continue;
                        }
                        wrong += usize::from(got.is_some());
                        offered += usize::from(got.is_none() && h.top.iter().any(|(p, s)| *s >= SUGGEST_FLOOR && command(p) == command(w)));
                    }
                    None if got.is_none() => continue,
                    None => false_hits += 1,
                }
                eprintln!("{} {level} {text:?}: said {:?}, heard {got:?}, top {:?}", m.id, h.said, h.top.first());
            }
            eprintln!("== {}: {right} of {all} right, {wrong} wrong, {offered} more offered, {false_hits} false from talk, {:?} each", m.name, took / sounds.len() as u32);
        }
    }

    /// Whole sentences, as in questions and your own words: how many words each model gets wrong.
    /// Same variables as compares_the_models.
    #[test]
    #[ignore]
    fn compares_whole_sentences() {
        let var = |k: &str| PathBuf::from(std::env::var(k).unwrap());
        let (ort, tts) = (var("SCDASH_ORT"), var("SCDASH_KOKORO"));
        const SAY: &[&str] = &["how much fuel do I have left for the next jump", "could you please turn off my landing lights", "what is the best way to get to the station from here", "are my shields strong enough for another fight", "tell me how long it takes until we arrive", "someone is shooting at us from behind", "I need repairs before we leave the hangar", "can I breathe on this moon without my helmet"];
        let mut voice = scdash_tts::Kokoro::load(&ort, &tts.join("kokoro-v1.0.int8.onnx"), &tts.join("voices-v1.0.bin")).unwrap();
        let mut x = 7u32;
        let mut sounds = Vec::new();
        for (i, text) in SAY.iter().enumerate() {
            let speech = voice.synth(text, ["am_michael", "bm_george", "af_heart", "am_adam"][i % 4], 1.1).unwrap();
            for noise in [0.0f32, 0.06] {
                let mut low = 0.0f32;
                let sound: Vec<f32> = speech.iter().map(|s| { x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); low = low * 0.9 + ((x >> 16) as f32 / 32_768.0 - 1.0) * 0.3; s * 0.5 + low * noise }).collect();
                sounds.push((*text, noise > 0.0, to_16k(&sound, 24_000, 1)));
            }
        }
        for (m, key) in MODELS.iter().zip(["SCDASH_MOONSHINE", "SCDASH_PARAKEET", "SCDASH_NEMOTRON"]) {
            let mut engine = Engine::load(m, &ort, &var(key)).unwrap();
            let (mut wrong, mut words, t) = ([0, 0], 0, std::time::Instant::now());
            for (text, noisy, sound) in &sounds {
                let said = engine.transcribe(sound).unwrap();
                let (a, b) = (crate::copilot::normalize(text), crate::copilot::normalize(&said));
                let (a, b): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
                let mut row: Vec<usize> = (0..=b.len()).collect();
                for (i, w) in a.iter().enumerate() {
                    let mut diagonal = std::mem::replace(&mut row[0], i + 1);
                    for (j, y) in b.iter().enumerate() {
                        let here = (diagonal + usize::from(w != y)).min(row[j] + 1).min(row[j + 1] + 1);
                        diagonal = std::mem::replace(&mut row[j + 1], here);
                    }
                }
                wrong[usize::from(*noisy)] += row[b.len()];
                words += if *noisy { 0 } else { a.len() };
                if row[b.len()] > 0 {
                    eprintln!("{} noisy={noisy}: {said}", m.id);
                }
            }
            eprintln!("== {}: {} of {words} words wrong, {} with noise, {:?} each", m.name, wrong[0], wrong[1], t.elapsed() / sounds.len() as u32);
        }
    }

    #[test]
    fn extracts_only_known_files() {
        let mut tar_data = Vec::new();
        {
            let mut b = tar::Builder::new(&mut tar_data);
            for name in MODELS[0].files.iter().chain(["../evil.onnx", "model/cached_decode.int8.onnx"].iter()) {
                let mut h = tar::Header::new_gnu();
                h.set_size(3);
                h.set_mode(0o644);
                h.set_cksum();
                let path = if name.contains('/') { name.to_string() } else { format!("./model/{name}") };
                b.append_data(&mut h, path, &b"abc"[..]).ok();
            }
            b.finish().unwrap();
        }
        let mut bz = Vec::new();
        {
            use std::io::Write;
            let mut w = bzip2::write::BzEncoder::new(&mut bz, bzip2::Compression::fast());
            w.write_all(&tar_data).unwrap();
            w.finish().unwrap();
        }
        let dir = std::env::temp_dir().join(format!("scdash-listen-{}", std::process::id()));
        extract(&bz[..], &dir, MODELS[0].files).unwrap();
        assert!(extract(&bz[..], &dir, MODELS[2].files).is_err());
        assert!(dir.join("tokens.txt").is_file());
        assert!(!dir.join("cached_decode.int8.onnx").exists());
        assert!(!dir.parent().unwrap().join("evil.onnx").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
