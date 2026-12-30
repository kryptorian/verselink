//! Local neural text to speech for the copilot.
//!
//! Kokoro-82M (Apache-2.0) runs on ONNX Runtime (MIT), which is loaded at run
//! time from `onnxruntime.dll` next to the app. Text becomes phonemes with
//! misaki-rs (MIT) using its built-in US/UK dictionaries only (no espeak-ng),
//! plus a small dictionary of Star Citizen names and simple spelling rules for
//! words neither knows. Everything runs on the player's PC; ONNX Runtime's own
//! telemetry is switched off.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

use misaki_rs::fallback::FallbackError;
use misaki_rs::{Fallback, Language, G2P};
use ort::session::Session;
use ort::value::Tensor;

pub mod nemo;
pub mod stt;

pub const SAMPLE_RATE: u32 = 24_000;
/// Kokoro takes at most 510 phoneme tokens per call.
const MAX_TOKENS: usize = 500;

/// English voices shipped in voices-v1.0.bin: (id, label).
pub const VOICES: &[(&str, &str)] = &[
    ("af_heart", "Heart (US, female)"),
    ("af_bella", "Bella (US, female)"),
    ("af_nicole", "Nicole (US, female, soft)"),
    ("af_sarah", "Sarah (US, female)"),
    ("af_sky", "Sky (US, female)"),
    ("af_nova", "Nova (US, female)"),
    ("af_aoede", "Aoede (US, female)"),
    ("af_kore", "Kore (US, female)"),
    ("af_alloy", "Alloy (US, female)"),
    ("af_jessica", "Jessica (US, female)"),
    ("af_river", "River (US, female)"),
    ("am_michael", "Michael (US, male)"),
    ("am_fenrir", "Fenrir (US, male)"),
    ("am_puck", "Puck (US, male)"),
    ("am_adam", "Adam (US, male)"),
    ("am_echo", "Echo (US, male)"),
    ("am_eric", "Eric (US, male)"),
    ("am_liam", "Liam (US, male)"),
    ("am_onyx", "Onyx (US, male)"),
    ("am_santa", "Santa (US, male)"),
    ("bf_emma", "Emma (UK, female)"),
    ("bf_isabella", "Isabella (UK, female)"),
    ("bf_alice", "Alice (UK, female)"),
    ("bf_lily", "Lily (UK, female)"),
    ("bm_george", "George (UK, male)"),
    ("bm_fable", "Fable (UK, male)"),
    ("bm_lewis", "Lewis (UK, male)"),
    ("bm_daniel", "Daniel (UK, male)"),
];

pub fn is_voice(id: &str) -> bool {
    VOICES.iter().any(|(v, _)| *v == id)
}

static RUNTIME: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();

/// Load ONNX Runtime from `dll` once per process, with its telemetry off.
pub fn init_runtime(dll: &Path) -> Result<ort::environment::Environment, String> {
    RUNTIME
        .get_or_init(|| {
            let builder = ort::init_from(dll).map_err(|e| format!("could not load ONNX Runtime from {}: {e}", dll.display()))?;
            builder
                .with_name("scdash-tts")
                .with_telemetry(false)
                .build()
                .map_err(|e| format!("ONNX Runtime start failed: {e}"))
        })
        .clone()
}

fn vocab() -> HashMap<char, i64> {
    let map: HashMap<String, i64> = serde_json::from_str(include_str!("vocab.json")).expect("vocab.json");
    map.into_iter().filter_map(|(k, v)| k.chars().next().map(|c| (c, v))).collect()
}

pub struct Kokoro {
    session: Session,
    voices: HashMap<String, Vec<f32>>,
    vocab: HashMap<char, i64>,
    us: Option<G2P>,
    gb: Option<G2P>,
}

impl Kokoro {
    /// `dll` = onnxruntime.dll (or .so), `model` = kokoro-v1.0.int8.onnx, `voices` = voices-v1.0.bin.
    pub fn load(dll: &Path, model: &Path, voices: &Path) -> Result<Self, String> {
        let env = init_runtime(dll)?;
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 4);
        let session = Session::builder(&env)
            .map_err(|e| e.to_string())?
            .with_intra_threads(threads)
            .map_err(|e| e.to_string())?
            .commit_from_file(model)
            .map_err(|e| format!("could not open voice model: {e}"))?;
        let voices = load_voices(voices)?;
        Ok(Self { session, voices, vocab: vocab(), us: None, gb: None })
    }

    pub fn has_voice(&self, id: &str) -> bool {
        self.voices.contains_key(id)
    }

    fn g2p(&mut self, british: bool) -> &G2P {
        let slot = if british { &mut self.gb } else { &mut self.us };
        slot.get_or_insert_with(|| make_g2p(british))
    }

    /// Speak `text` with `voice` at `speed` (0.5..2.0). Returns 24 kHz mono samples.
    pub fn synth(&mut self, text: &str, voice: &str, speed: f32) -> Result<Vec<f32>, String> {
        let style_all = self.voices.get(voice).ok_or_else(|| format!("unknown voice {voice}"))?.clone();
        let british = voice.starts_with('b');
        let phonemes = phonemize_with(self.g2p(british), text);
        let mut out = Vec::new();
        for chunk in chunk_phonemes(&phonemes, MAX_TOKENS) {
            let ids: Vec<i64> = chunk.chars().filter_map(|c| self.vocab.get(&c).copied()).collect();
            if ids.is_empty() {
                continue;
            }
            let row = ids.len().min(509);
            let style = style_all[row * 256..row * 256 + 256].to_vec();
            let mut tokens = Vec::with_capacity(ids.len() + 2);
            tokens.push(0);
            tokens.extend(ids);
            tokens.push(0);
            let n = tokens.len();
            let speed = speed.clamp(0.5, 2.0);
            let inputs = ort::inputs![
                "tokens" => Tensor::from_array(([1usize, n], tokens)).map_err(|e| e.to_string())?,
                "style" => Tensor::from_array(([1usize, 256], style)).map_err(|e| e.to_string())?,
                "speed" => Tensor::from_array(([1usize], vec![speed])).map_err(|e| e.to_string())?,
            ];
            let outputs = self.session.run(inputs).map_err(|e| format!("voice model failed: {e}"))?;
            let (_, audio) = outputs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
            out.extend_from_slice(audio);
        }
        Ok(out)
    }
}

fn make_g2p(british: bool) -> G2P {
    let lang = if british { Language::EnglishGB } else { Language::EnglishUS };
    G2P::with_fallback(lang, Some(Box::new(NameFallback)))
}

/// Phonemes for `text` (US or UK English). Unknown symbols are dropped.
pub fn phonemize(text: &str, british: bool) -> String {
    phonemize_with(&make_g2p(british), text)
}

fn phonemize_with(g2p: &G2P, text: &str) -> String {
    let clean = normalise(text);
    let mut all = String::new();
    for sentence in split_sentences(&clean) {
        if let Ok((ps, _)) = g2p.g2p(&sentence) {
            let ps = ps.replace('❓', "").trim().to_string();
            if !ps.is_empty() {
                if !all.is_empty() {
                    all.push(' ');
                }
                all.push_str(&ps);
            }
        }
    }
    all
}

/// Expand units and symbols the copilot uses so they are read out naturally.
fn normalise(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        match c {
            '%' => s.push_str(" percent"),
            '&' => s.push_str(" and "),
            '\n' | '\r' | '\t' => s.push(' '),
            c if c.is_control() => {}
            c => s.push(c),
        }
    }
    let mut out = Vec::new();
    for w in s.split_whitespace() {
        let lower = w.trim_end_matches(['.', ',', '!', '?', ';', ':']);
        let tail = &w[lower.len()..];
        let rep = match lower {
            "km" => Some("kilometres"),
            "Gm" => Some("gigametres"),
            "Mm" => Some("megametres"),
            "m/s" => Some("metres per second"),
            "aUEC" | "UEC" => Some("credits"),
            "QT" => Some("quantum"),
            "HP" => Some("hit points"),
            _ => None,
        };
        match rep {
            Some(r) => out.push(format!("{r}{tail}")),
            None => out.push(w.to_string()),
        }
    }
    out.join(" ")
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        cur.push(c);
        if matches!(c, '.' | '!' | '?' | ';') {
            let t = cur.trim();
            if !t.is_empty() {
                v.push(t.to_string());
            }
            cur.clear();
        }
    }
    let t = cur.trim();
    if !t.is_empty() {
        v.push(t.to_string());
    }
    v
}

/// Split a phoneme string into pieces of at most `max` characters, at sentence
/// ends where possible, then at spaces.
pub fn chunk_phonemes(ps: &str, max: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut cur = String::new();
    let mut cur_len = 0usize;
    for word in ps.split(' ') {
        let wl = word.chars().count();
        if cur_len > 0 && cur_len + 1 + wl > max {
            // Prefer to cut after the last sentence end in the current chunk.
            let cut = cur.rfind(['.', '!', '?', ';']).filter(|&i| cur[..i].chars().count() > max / 3);
            match cut {
                Some(i) if i + 1 < cur.len() => {
                    let rest = cur[i + 1..].trim().to_string();
                    chunks.push(cur[..=i].to_string());
                    cur = rest;
                }
                _ => {
                    chunks.push(std::mem::take(&mut cur));
                }
            }
            cur_len = cur.chars().count();
        }
        let word: String = if wl > max { word.chars().take(max).collect() } else { word.to_string() };
        if cur_len > 0 {
            cur.push(' ');
            cur_len += 1;
        }
        cur_len += word.chars().count();
        cur.push_str(&word);
    }
    if !cur.trim().is_empty() {
        chunks.push(cur);
    }
    chunks
}

/// Voices file: a numpy .npz (zip of .npy), each float32 shape (510, 1, 256).
pub fn load_voices(path: &Path) -> Result<HashMap<String, Vec<f32>>, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("could not open voices: {e}"))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("voices file is damaged: {e}"))?;
    let mut map = HashMap::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().trim_end_matches(".npy").to_string();
        if !is_voice(&name) {
            continue;
        }
        let mut buf = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        let data = parse_npy_f32(&buf).ok_or_else(|| format!("voice {name} is damaged"))?;
        if data.len() != 510 * 256 {
            return Err(format!("voice {name} has an unexpected size"));
        }
        map.insert(name, data);
    }
    if map.is_empty() {
        return Err("no English voices in the voices file".into());
    }
    Ok(map)
}

fn parse_npy_f32(b: &[u8]) -> Option<Vec<f32>> {
    if b.len() < 10 || &b[..6] != b"\x93NUMPY" {
        return None;
    }
    let (hlen, start) = match b[6] {
        1 => (u16::from_le_bytes([b[8], b[9]]) as usize, 10),
        2 | 3 => (u32::from_le_bytes([b[8], b[9], b[10], b[11]]) as usize, 12),
        _ => return None,
    };
    let header = std::str::from_utf8(b.get(start..start + hlen)?).ok()?;
    if !header.contains("'<f4'") || header.contains("'fortran_order': True") {
        return None;
    }
    let data = b.get(start + hlen..)?;
    Some(data.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
}

/// 16-bit PCM mono WAV.
pub fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let x = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        v.extend_from_slice(&x.to_le_bytes());
    }
    v
}

/// Star Citizen names the dictionaries don't know, in misaki phonemes.
const NAMES: &[(&str, &str)] = &[
    ("hurston", "hˈɜɹstən"),
    ("arccorp", "ˈɑɹkkˌɔɹp"),
    ("microtech", "mˈIkɹOtˌɛk"),
    ("lorville", "lˈɔɹvɪl"),
    ("orison", "ˈɔɹɪsən"),
    ("babbage", "bˈæbɪʤ"),
    ("stanton", "stˈæntən"),
    ("pyro", "pˈIɹO"),
    ("nyx", "nˈɪks"),
    ("terra", "tˈɛɹə"),
    ("aegis", "ˈiʤɪs"),
    ("daymar", "dˈAmɑɹ"),
    ("yela", "jˈɛlə"),
    ("cellin", "sˈɛlɪn"),
    ("magda", "mˈæɡdə"),
    ("ita", "ˈitə"),
    ("calliope", "kəlˈIəpi"),
    ("clio", "klˈiO"),
    ("euterpe", "jutˈɜɹpi"),
    ("grim", "ɡɹˈɪm"),
    ("levski", "lˈɛvski"),
    ("klescher", "klˈɛʃəɹ"),
    ("delamar", "dˈɛləmɑɹ"),
    ("misc", "mˈɪsk"),
    ("vanduul", "vændˈul"),
    ("banu", "bˈɑnu"),
    ("tumbril", "tˈʌmbɹɪl"),
    ("gatac", "ɡˈætæk"),
    ("esperia", "ɛspˈɛɹiə"),
    ("tevarin", "tˈɛvəɹɪn"),
    ("idris", "ˈɪdɹɪs"),
    ("seraphim", "sˈɛɹəfɪm"),
    ("everus", "ˈɛvəɹəs"),
    ("baijini", "bIʤˈini"),
    ("tressler", "tɹˈɛsləɹ"),
    ("olisar", "ˈOlɪsɑɹ"),
    ("quantanium", "kwɑntˈAniəm"),
    ("laranite", "lˈæɹənIt"),
    ("agricium", "əɡɹˈɪsiəm"),
    ("hadanite", "hˈædənIt"),
    ("aphorite", "ˈæfəɹIt"),
    ("dolivine", "dˈɑlɪvin"),
    ("kareah", "kəɹˈAə"),
    ("crusader", "kɹusˈAdəɹ"),
    ("rsi", "ˌɑɹˌɛsˈI"),
    ("uee", "jˌuˌiˈi"),
    ("qt", "kjˈuti"),
];

struct NameFallback;

impl Fallback for NameFallback {
    fn phonemize(&self, word: &str) -> Result<String, FallbackError> {
        let lower = word.to_lowercase();
        if let Some((_, p)) = NAMES.iter().find(|(w, _)| *w == lower) {
            return Ok((*p).to_string());
        }
        let ps = spell_rules(&lower);
        if ps.is_empty() {
            Err(FallbackError::NoPhonemes { word: word.to_string() })
        } else {
            Ok(ps)
        }
    }
}

/// Very simple English spelling-to-sound rules for unknown words.
fn spell_rules(word: &str) -> String {
    let w: Vec<char> = word.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    if w.is_empty() {
        return String::new();
    }
    const DIGRAPHS: &[(&str, &str)] = &[
        ("tch", "ʧ"), ("sch", "sk"), ("igh", "I"),
        ("sh", "ʃ"), ("ch", "ʧ"), ("th", "θ"), ("ph", "f"), ("ng", "ŋ"), ("ck", "k"), ("qu", "kw"),
        ("wh", "w"), ("ee", "i"), ("ea", "i"), ("oo", "u"), ("ai", "A"), ("ay", "A"), ("oa", "O"),
        ("ou", "W"), ("ow", "O"), ("oi", "Y"), ("oy", "Y"), ("au", "ɔ"), ("aw", "ɔ"), ("ie", "i"),
        ("ar", "ɑɹ"), ("or", "ɔɹ"), ("er", "əɹ"), ("ir", "ɜɹ"), ("ur", "ɜɹ"), ("ll", "l"), ("ss", "s"),
        ("tt", "t"), ("pp", "p"), ("nn", "n"), ("mm", "m"), ("rr", "ɹ"), ("ff", "f"), ("dd", "d"), ("bb", "b"),
    ];
    let vowels = |c: char| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
    let n = w.len();
    // Silent final e after a consonant ("-ine", "-ate").
    let end = if n > 3 && w[n - 1] == 'e' && !vowels(w[n - 2]) { n - 1 } else { n };
    let mut out = String::new();
    let mut stressed = false;
    let mut i = 0;
    while i < end {
        let rest: String = w[i..end].iter().collect();
        let mut matched = None;
        for (g, p) in DIGRAPHS {
            if rest.starts_with(g) {
                matched = Some((g.len(), *p));
                break;
            }
        }
        let (len, p): (usize, String) = match matched {
            Some((l, p)) => (l, p.to_string()),
            None => {
                let c = w[i];
                let next = w.get(i + 1).copied();
                let p = match c {
                    'a' => "æ",
                    'e' => if i + 1 == end { "i" } else { "ɛ" },
                    'i' => "ɪ",
                    'o' => if i + 1 == end { "O" } else { "ɑ" },
                    'u' => "ʌ",
                    'y' => if i == 0 { "j" } else if i + 1 == end { "i" } else { "ɪ" },
                    'c' => if matches!(next, Some('e' | 'i' | 'y')) { "s" } else { "k" },
                    'g' => if matches!(next, Some('e' | 'i')) && i > 0 { "ʤ" } else { "ɡ" },
                    'j' => "ʤ",
                    'r' => "ɹ",
                    'x' => if i == 0 { "z" } else { "ks" },
                    'q' => "k",
                    'b' | 'd' | 'f' | 'h' | 'k' | 'l' | 'm' | 'n' | 'p' | 's' | 't' | 'v' | 'w' | 'z' => {
                        return_char(c)
                    }
                    _ => "",
                };
                (1, p.to_string())
            }
        };
        let is_vowel_sound = p.chars().next().map(|c| "æɛɪɑʌiuAOWYɔəɜI".contains(c)).unwrap_or(false);
        if is_vowel_sound && !stressed {
            out.push('ˈ');
            stressed = true;
        }
        out.push_str(&p);
        i += len;
    }
    out
}

fn return_char(c: char) -> &'static str {
    match c {
        'b' => "b", 'd' => "d", 'f' => "f", 'h' => "h", 'k' => "k", 'l' => "l", 'm' => "m", 'n' => "n",
        'p' => "p", 's' => "s", 't' => "t", 'v' => "v", 'w' => "w", 'z' => "z",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phonemes_for_copilot_lines() {
        let p = phonemize("Shields down. Quantum travel to Hurston, 12 minutes.", false);
        assert!(p.contains("hˈɜɹstən"), "{p}");
        assert!(!p.contains('❓'));
        let v = vocab();
        let known = p.chars().filter(|c| v.contains_key(c)).count();
        assert!(known * 10 >= p.chars().count() * 9, "too many unknown symbols: {p}");
        let gb = phonemize("Fuel at 20%.", true);
        assert!(!gb.is_empty());
    }

    #[test]
    fn unknown_words_still_get_sounds() {
        assert_eq!(spell_rules("zorp"), "zˈɔɹp");
        assert!(!spell_rules("Kraxx").is_empty());
        let p = phonemize("Arriving at Glorbinax station", false);
        assert!(!p.contains('❓'), "{p}");
    }

    #[test]
    fn chunks_stay_under_limit() {
        let long = "ðə ʃˈɪp ɪz ɹˈɛdi. ".repeat(60);
        let chunks = chunk_phonemes(&long, 100);
        assert!(chunks.len() > 5);
        assert!(chunks.iter().all(|c| c.chars().count() <= 100));
        let joined: String = chunks.concat().chars().filter(|c| !c.is_whitespace()).collect();
        let orig: String = long.chars().filter(|c| !c.is_whitespace()).collect();
        assert_eq!(joined, orig);
    }

    #[test]
    fn wav_header() {
        let w = wav(&[0.0, 0.5, -0.5], SAMPLE_RATE);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(w.len(), 44 + 6);
    }

    #[test]
    fn npy_parse() {
        let header = "{'descr': '<f4', 'fortran_order': False, 'shape': (2,), }";
        let mut pad = header.to_string();
        while (10 + pad.len() + 1) % 64 != 0 {
            pad.push(' ');
        }
        pad.push('\n');
        let mut b = b"\x93NUMPY\x01\x00".to_vec();
        b.extend_from_slice(&(pad.len() as u16).to_le_bytes());
        b.extend_from_slice(pad.as_bytes());
        b.extend_from_slice(&1.5f32.to_le_bytes());
        b.extend_from_slice(&(-2.0f32).to_le_bytes());
        assert_eq!(parse_npy_f32(&b).unwrap(), vec![1.5, -2.0]);
    }

    /// Needs the model files; run with
    /// SCDASH_ORT=/path/libonnxruntime.so SCDASH_KOKORO=/dir cargo test -p scdash-tts -- --ignored
    #[test]
    #[ignore]
    fn speaks_with_real_model() {
        let ort = std::env::var("SCDASH_ORT").unwrap();
        let dir = std::path::PathBuf::from(std::env::var("SCDASH_KOKORO").unwrap());
        let mut k = Kokoro::load(Path::new(&ort), &dir.join("kokoro-v1.0.int8.onnx"), &dir.join("voices-v1.0.bin")).unwrap();
        let t = std::time::Instant::now();
        let a = k.synth("Shields are down to twenty percent. Quantum travel to Hurston in two minutes.", "af_heart", 1.0).unwrap();
        eprintln!("{} samples in {:?}", a.len(), t.elapsed());
        assert!(a.len() > SAMPLE_RATE as usize * 2);
        let b = k.synth("Welcome back, commander.", "bm_george", 1.1).unwrap();
        assert!(b.len() > SAMPLE_RATE as usize / 2);
        std::fs::write("/tmp/kokoro-test.wav", wav(&a, SAMPLE_RATE)).unwrap();
    }
}
