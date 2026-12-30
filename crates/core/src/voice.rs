//! The copilot's neural voice (Kokoro-82M, Apache-2.0) on this PC.
//!
//! The model files aren't in the app zip (they are 115 MB); the player downloads them once with
//! a button. They come from a fixed address and are checked against fixed SHA-256 sums. ONNX
//! Runtime (onnxruntime.dll) ships next to the app. Speech is made on this PC; no text or
//! telemetry leaves it. When the voice isn't ready the desktop app uses the Windows voices.

use crate::hostcost::{self, Job};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub use scdash_tts::{is_voice, VOICES};

pub struct ModelFile {
    pub name: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

pub const FILES: &[ModelFile] = &[
    ModelFile {
        name: "kokoro-v1.0.int8.onnx",
        url: "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/kokoro-v1.0.int8.onnx",
        size: 92_361_271,
        sha256: "6e742170d309016e5891a994e1ce1559c702a2ccd0075e67ef7157974f6406cb",
    },
    ModelFile {
        name: "voices-v1.0.bin",
        url: "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/voices-v1.0.bin",
        size: 28_214_398,
        sha256: "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d",
    },
];

pub const MAX_TEXT: usize = 600;
const CACHE: usize = 40;

#[derive(Default)]
struct State {
    downloading: bool,
    done_bytes: u64,
    error: Option<String>,
}

pub struct Voice {
    dir: PathBuf,
    state: Mutex<State>,
    engine: Mutex<Option<Result<scdash_tts::Kokoro, String>>>,
    cache: Mutex<VecDeque<(String, Arc<Vec<u8>>)>>,
}

/// Where ONNX Runtime is: next to the app, or SCDASH_ORT for developers.
pub fn runtime_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SCDASH_ORT").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    let name = if cfg!(windows) { "onnxruntime.dll" } else if cfg!(target_os = "macos") { "libonnxruntime.dylib" } else { "libonnxruntime.so" };
    crate::update::program_dir().map(|d| d.join(name)).filter(|p| p.is_file())
}

impl Voice {
    pub fn new(dir: PathBuf) -> Arc<Self> {
        Arc::new(Self { dir, state: Mutex::default(), engine: Mutex::new(None), cache: Mutex::default() })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Both model files are there with the right sizes.
    pub fn installed(&self) -> bool {
        FILES.iter().all(|f| std::fs::metadata(self.dir.join(f.name)).map(|m| m.len() == f.size).unwrap_or(false))
    }

    /// Ready to speak: model files and ONNX Runtime found, and the model didn't fail to load.
    pub fn ready(&self) -> bool {
        self.installed() && runtime_path().is_some() && !matches!(&*self.engine.lock().unwrap(), Some(Err(_)))
    }

    pub fn status(&self) -> Value {
        let st = self.state.lock().unwrap();
        let total: u64 = FILES.iter().map(|f| f.size).sum();
        let load_error = match &*self.engine.lock().unwrap() {
            Some(Err(e)) => Some(e.clone()),
            _ => None,
        };
        json!({
            "installed": self.installed(),
            "runtime": runtime_path().is_some(),
            "ready": self.installed() && runtime_path().is_some() && load_error.is_none(),
            "downloading": st.downloading,
            "progress": if total > 0 { st.done_bytes as f64 / total as f64 } else { 0.0 },
            "sizeMb": (total as f64 / 1_000_000.0).round(),
            "error": st.error.clone().or(load_error),
            "folder": self.dir.display().to_string(),
            "voices": VOICES.iter().map(|(id, label)| json!({ "id": id, "label": label })).collect::<Vec<_>>(),
        })
    }

    /// Starts the one-time model download (in the background). False if one is already running.
    pub fn start_download(self: &Arc<Self>) -> bool {
        {
            let mut st = self.state.lock().unwrap();
            if st.downloading {
                return false;
            }
            *st = State { downloading: true, done_bytes: 0, error: None };
        }
        let me = self.clone();
        tokio::spawn(async move {
            let r = me.download().await;
            let mut st = me.state.lock().unwrap();
            st.downloading = false;
            st.error = r.err();
            // Let the next speech load the new files.
            *me.engine.lock().unwrap() = None;
            hostcost::unloaded(Job::Speak);
        });
        true
    }

    async fn download(&self) -> Result<(), String> {
        tokio::fs::create_dir_all(&self.dir).await.map_err(|e| format!("Couldn't create the voice folder: {e}"))?;
        let client = download_client()?;
        let mut before = 0u64;
        for f in FILES {
            let dest = self.dir.join(f.name);
            if std::fs::metadata(&dest).map(|m| m.len() == f.size).unwrap_or(false) {
                before += f.size;
                self.state.lock().unwrap().done_bytes = before;
                continue;
            }
            let part = self.dir.join(format!("{}.part", f.name));
            let mut resp = client.get(f.url).send().await.map_err(|e| format!("Download failed: {}", chain(&e)))?;
            if !resp.status().is_success() {
                return Err(format!("Download failed: {}", resp.status()));
            }
            let mut file = tokio::fs::File::create(&part).await.map_err(|e| e.to_string())?;
            let mut hash = Sha256::new();
            let mut got = 0u64;
            use tokio::io::AsyncWriteExt;
            while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Download failed: {e}"))? {
                got += chunk.len() as u64;
                if got > f.size {
                    break;
                }
                hash.update(&chunk);
                file.write_all(&chunk).await.map_err(|e| e.to_string())?;
                self.state.lock().unwrap().done_bytes = before + got;
            }
            file.flush().await.map_err(|e| e.to_string())?;
            drop(file);
            if got != f.size || crate::update::hex(&hash.finalize()) != f.sha256 {
                let _ = tokio::fs::remove_file(&part).await;
                return Err("The voice download didn't match its checksum, so it wasn't kept. Try again.".into());
            }
            tokio::fs::rename(&part, &dest).await.map_err(|e| e.to_string())?;
            before += f.size;
        }
        Ok(())
    }

    /// Removes the model files (to free 115 MB).
    pub fn remove(&self) -> Result<(), String> {
        if self.state.lock().unwrap().downloading {
            return Err("Wait for the download to finish.".into());
        }
        *self.engine.lock().unwrap() = None;
        hostcost::unloaded(Job::Speak);
        self.cache.lock().unwrap().clear();
        for f in FILES {
            let p = self.dir.join(f.name);
            if p.exists() {
                std::fs::remove_file(&p).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    /// Speaks `text` as a WAV file. Slow (CPU work): call it from a blocking thread.
    pub fn render(&self, text: &str, voice: &str, speed: f64) -> Result<Arc<Vec<u8>>, String> {
        let text: String = text.chars().take(MAX_TEXT).collect();
        let voice = if is_voice(voice) { voice } else { "af_heart" };
        let key = format!("{voice}|{speed:.2}|{text}");
        if let Some((_, w)) = self.cache.lock().unwrap().iter().find(|(k, _)| *k == key) {
            return Ok(w.clone());
        }
        if !self.installed() {
            return Err("The neural voice isn't downloaded yet.".into());
        }
        let mut engine = self.engine.lock().unwrap();
        if engine.is_none() {
            let rt = runtime_path().ok_or("ONNX Runtime (onnxruntime.dll) is missing next to the app.")?;
            *engine = Some(hostcost::loading(Job::Speak, || scdash_tts::Kokoro::load(&rt, &self.dir.join(FILES[0].name), &self.dir.join(FILES[1].name))));
        }
        let k = match engine.as_mut().unwrap() {
            Ok(k) => k,
            Err(e) => return Err(e.clone()),
        };
        let samples = k.synth(&text, voice, speed as f32)?;
        drop(engine);
        let wav = Arc::new(scdash_tts::wav(&samples, scdash_tts::SAMPLE_RATE));
        let mut cache = self.cache.lock().unwrap();
        cache.push_back((key, wav.clone()));
        while cache.len() > CACHE {
            cache.pop_front();
        }
        Ok(wav)
    }
}

pub fn chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut src = e.source();
    while let Some(c) = src {
        s.push_str(": ");
        s.push_str(&c.to_string());
        src = c.source();
    }
    s
}

/// HTTPS client for the fixed model downloads (https redirects only).
pub fn download_client() -> Result<reqwest::Client, String> {
        let mut builder = reqwest::Client::builder();
        // Extra trusted certificates from SSL_CERT_FILE (for networks with their own HTTPS proxy).
        if let Some(pem) = std::env::var_os("SSL_CERT_FILE").and_then(|p| std::fs::read(p).ok()) {
            for c in reqwest::Certificate::from_pem_bundle(&pem).unwrap_or_default() {
                builder = builder.add_root_certificate(c);
            }
        }
        builder
            .redirect(reqwest::redirect::Policy::custom(|a| if a.url().scheme() == "https" && a.previous().len() < 6 { a.follow() } else { a.stop() }))
            .user_agent(concat!("VerseLink/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| e.to_string())
}

/// Splits a line into sentences so the first one can play while the next is made.
pub fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        let end = matches!(c, '.' | '!' | '?') && chars.get(i + 1).is_none_or(|n| n.is_whitespace());
        if end && cur.trim().chars().count() > 12 {
            out.push(cur.trim().to_owned());
            cur.clear();
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_owned());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_sentences() {
        assert_eq!(sentences("Shields down. Hull at 40 percent! OK."), vec!["Shields down.", "Hull at 40 percent!", "OK."]);
        assert_eq!(sentences("Arriving at 3.5 km."), vec!["Arriving at 3.5 km."]);
    }

    #[test]
    fn status_without_model() {
        let dir = std::env::temp_dir().join(format!("scdash-voice-{}", std::process::id()));
        let v = Voice::new(dir);
        assert!(!v.installed());
        let s = v.status();
        assert_eq!(s["installed"], false);
        assert_eq!(s["voices"].as_array().unwrap().len(), VOICES.len());
        assert!(v.render("hello", "af_heart", 1.0).is_err());
    }
}

/// Length (ms) and loudness every 40 ms (0..1, scaled to the loudest part) of a 16-bit PCM WAV,
/// so the copilot's face can follow the real sound.
pub fn wav_levels(wav: &[u8]) -> (u32, Vec<f32>) {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" {
        return (0, Vec::new());
    }
    let rate = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]).max(1);
    let samples: Vec<f32> = wav[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    let ms = (samples.len() as u64 * 1000 / rate as u64) as u32;
    let win = (rate as usize * 40 / 1000).max(1);
    let rms: Vec<f32> = samples.chunks(win).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let peak = rms.iter().cloned().fold(0.05f32, f32::max);
    (ms, rms.iter().map(|r| (r / peak).clamp(0.0, 1.0)).collect())
}

#[cfg(test)]
mod level_tests {
    #[test]
    fn levels_follow_the_sound() {
        let rate = 24_000;
        let mut s = vec![0.0f32; rate / 10];
        s.extend((0..rate / 10).map(|i| (i as f32 * 0.3).sin() * 0.5));
        let (ms, l) = super::wav_levels(&scdash_tts::wav(&s, rate as u32));
        assert_eq!(ms, 200);
        assert_eq!(l.len(), 5);
        assert!(l[0] < 0.01 && l[4] > 0.9);
    }
}
