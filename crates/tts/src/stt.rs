//! Built-in speech recognition for voice commands: Moonshine tiny (MIT, Useful Sensors) on ONNX
//! Runtime. It only picks one phrase from the copilot's fixed list: every phrase is scored against
//! the audio, and nothing is taken unless one phrase clearly wins. No dictation, nothing online.

use std::collections::HashMap;
use std::path::Path;

use ort::session::Session;
use ort::value::Tensor;

pub const RATE: u32 = 16_000;
const BOS: i32 = 1;
const EOS: i32 = 2;

/// Files used from the model folder.
pub const FILES: &[&str] = &["preprocess.onnx", "encode.int8.onnx", "uncached_decode.int8.onnx", "tokens.txt"];

/// One phrase and the ways it may be written (the model writes "S. C. M. mode", "VTOL", ...).
#[derive(Debug, Clone)]
pub struct Phrase {
    pub phrase: String,
    pub forms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub phrase: String,
    /// Mean log-probability per token of the best form (0 is certain; below about -3.4 is a guess).
    pub score: f32,
    pub runner_up: f32,
}

pub struct Moonshine {
    pre: Session,
    enc: Session,
    dec: Session,
    pieces: HashMap<String, i32>,
    names: Vec<String>,
    longest: usize,
}

impl Moonshine {
    pub fn load(dll: &Path, dir: &Path) -> Result<Self, String> {
        let env = crate::init_runtime(dll)?;
        let open = |name: &str| -> Result<Session, String> {
            Session::builder(&env)
                .map_err(|e| e.to_string())?
                .with_intra_threads(2)
                .map_err(|e| e.to_string())?
                .commit_from_file(dir.join(name))
                .map_err(|e| format!("could not open speech model {name}: {e}"))
        };
        let tokens = std::fs::read_to_string(dir.join("tokens.txt")).map_err(|e| format!("could not read tokens.txt: {e}"))?;
        let mut names = Vec::new();
        let mut pieces = HashMap::new();
        for line in tokens.lines() {
            let (piece, id) = line.rsplit_once(['\t', ' ']).ok_or("tokens.txt is damaged")?;
            let id: i32 = id.trim().parse().map_err(|_| "tokens.txt is damaged")?;
            if names.len() <= id as usize {
                names.resize(id as usize + 1, String::new());
            }
            names[id as usize] = piece.to_string();
            // Some pieces are listed twice; the later id is the one the model writes.
            pieces.insert(piece.to_string(), id);
        }
        let longest = names.iter().map(|n| n.chars().count()).max().unwrap_or(1);
        Ok(Self { pre: open(FILES[0])?, enc: open(FILES[1])?, dec: open(FILES[2])?, pieces, names, longest })
    }

    /// Greedy longest-match pieces for `text` (sentencepiece style, ▁ marks a word start).
    pub fn tokenize(&self, text: &str) -> Vec<i32> {
        let s: Vec<char> = format!("▁{}", text.replace(' ', "▁")).chars().collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < s.len() {
            let mut hit = None;
            for len in (1..=self.longest.min(s.len() - i)).rev() {
                let piece: String = s[i..i + len].iter().collect();
                if let Some(&id) = self.pieces.get(&piece) {
                    hit = Some((id, len));
                    break;
                }
            }
            match hit {
                Some((id, len)) => {
                    out.push(id);
                    i += len;
                }
                None => {
                    let mut b = [0u8; 4];
                    for byte in s[i].encode_utf8(&mut b).bytes() {
                        if let Some(&id) = self.pieces.get(&format!("<0x{byte:02X}>")) {
                            out.push(id);
                        }
                    }
                    i += 1;
                }
            }
        }
        out
    }

    fn encode(&mut self, audio: &[f32]) -> Result<(Vec<f32>, usize, usize), String> {
        let audio = &padded(audio);
        let e = |e: ort::Error| e.to_string();
        let feats = {
            let out = self.pre.run(ort::inputs![Tensor::from_array(([1usize, audio.len()], audio.to_vec())).map_err(e)?]).map_err(e)?;
            let (shape, data) = out[0].try_extract_tensor::<f32>().map_err(e)?;
            (data.to_vec(), shape[1] as usize, shape[2] as usize)
        };
        let out = self
            .enc
            .run(ort::inputs![Tensor::from_array(([1usize, feats.1, feats.2], feats.0)).map_err(e)?, Tensor::from_array(([1usize], vec![feats.1 as i32])).map_err(e)?])
            .map_err(e)?;
        let (shape, data) = out[0].try_extract_tensor::<f32>().map_err(e)?;
        Ok((data.to_vec(), shape[1] as usize, shape[2] as usize))
    }

    /// Picks the phrase that was said, or None if no phrase clearly fits.
    /// `audio` is 16 kHz mono.
    pub fn pick(&mut self, audio: &[f32], phrases: &[Phrase]) -> Result<Option<Heard>, String> {
        let scores = self.score(audio, phrases)?;
        Ok(decide(&scores))
    }

    /// Score per phrase (best form), highest first.
    pub fn score(&mut self, audio: &[f32], phrases: &[Phrase]) -> Result<Vec<(String, f32)>, String> {
        if audio.len() < RATE as usize / 5 {
            return Ok(Vec::new());
        }
        let (hidden, frames, dim) = self.encode(audio)?;
        let mut seqs: Vec<(usize, Vec<i32>)> = Vec::new();
        for (i, p) in phrases.iter().enumerate() {
            for f in &p.forms {
                let mut s = vec![BOS];
                s.extend(self.tokenize(f));
                seqs.push((i, s));
            }
        }
        let mut best = vec![f32::NEG_INFINITY; phrases.len()];
        // Score in batches: every form is one row, padded with EOS (the decoder is causal, so
        // padding after a form doesn't change its scores).
        for batch in seqs.chunks(48) {
            let len = batch.iter().map(|(_, s)| s.len()).max().unwrap_or(1);
            let n = batch.len();
            let mut tokens = Vec::with_capacity(n * len);
            for (_, s) in batch {
                tokens.extend(s);
                tokens.extend(std::iter::repeat_n(EOS, len - s.len()));
            }
            let mut rep = Vec::with_capacity(n * hidden.len());
            for _ in 0..n {
                rep.extend_from_slice(&hidden);
            }
            let e = |e: ort::Error| e.to_string();
            let out = self
                .dec
                .run(ort::inputs![
                    Tensor::from_array(([n, len], tokens)).map_err(e)?,
                    Tensor::from_array(([n, frames, dim], rep)).map_err(e)?,
                    Tensor::from_array(([1usize], vec![len as i32])).map_err(e)?,
                ])
                .map_err(e)?;
            let (shape, logits) = out[0].try_extract_tensor::<f32>().map_err(e)?;
            let vocab = shape[2] as usize;
            for (row, (pi, s)) in batch.iter().enumerate() {
                let mut targets: Vec<i32> = s[1..].to_vec();
                targets.push(EOS);
                let mut total = 0.0f32;
                for (k, &t) in targets.iter().enumerate() {
                    let l = &logits[(row * len + k) * vocab..(row * len + k + 1) * vocab];
                    total += log_softmax_at(l, t as usize);
                }
                let mean = total / targets.len() as f32;
                if mean > best[*pi] {
                    best[*pi] = mean;
                }
            }
        }
        let mut v: Vec<(String, f32)> = phrases.iter().zip(best).map(|(p, s)| (p.phrase.clone(), s)).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(v)
    }

    /// Free transcription (greedy), for checking the model works.
    pub fn transcribe(&mut self, audio: &[f32]) -> Result<String, String> {
        let (hidden, frames, dim) = self.encode(audio)?;
        let mut ids = vec![BOS];
        let max = (audio.len() as f32 / RATE as f32 * 6.0) as usize + 10;
        let e = |e: ort::Error| e.to_string();
        for _ in 0..max {
            let n = ids.len();
            let out = self
                .dec
                .run(ort::inputs![
                    Tensor::from_array(([1usize, n], ids.clone())).map_err(e)?,
                    Tensor::from_array(([1usize, frames, dim], hidden.clone())).map_err(e)?,
                    Tensor::from_array(([1usize], vec![n as i32])).map_err(e)?,
                ])
                .map_err(e)?;
            let (shape, logits) = out[0].try_extract_tensor::<f32>().map_err(e)?;
            let vocab = shape[2] as usize;
            let last = &logits[(n - 1) * vocab..n * vocab];
            let next = last.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i as i32).unwrap_or(EOS);
            if next == EOS {
                break;
            }
            ids.push(next);
        }
        let text: String = ids[1..].iter().map(|&i| self.names.get(i as usize).map(String::as_str).unwrap_or("")).collect();
        Ok(text.replace('▁', " ").trim().to_string())
    }
}

fn log_softmax_at(l: &[f32], i: usize) -> f32 {
    let m = l.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let sum: f32 = l.iter().map(|x| (x - m).exp()).sum();
    l[i] - m - sum.ln()
}

/// Minimum mean log-probability to accept, and how far ahead of the next phrase it must be.
pub const ACCEPT: f32 = -3.4;
pub const MARGIN: f32 = 0.9;

pub fn decide(scores: &[(String, f32)]) -> Option<Heard> {
    let (phrase, score) = scores.first()?.clone();
    let runner_up = scores.get(1).map(|s| s.1).unwrap_or(f32::NEG_INFINITY);
    (score >= ACCEPT && score - runner_up >= MARGIN).then_some(Heard { phrase, score, runner_up })
}

/// The model often writes nothing for a word or two on their own: it was made for sentences. A
/// stretch of near silence after them cures most of that.
fn padded(audio: &[f32]) -> Vec<f32> {
    let mut out = audio.to_vec();
    let mut x = 1u32;
    out.extend((0..RATE as usize * 3 / 2).map(|_| {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (x >> 16) as f32 / 65_536.0 * 0.0012 - 0.0006
    }));
    out
}

/// Ways a phrase may be written: as said, capitalised, with a full stop, plus spelled-out
/// letters for short acronyms the model writes with dots.
pub fn forms(phrase: &str, aliases: &[&str]) -> Vec<String> {
    let mut base: Vec<String> = vec![phrase.to_string()];
    base.extend(aliases.iter().map(|a| a.to_string()));
    let mut out = Vec::new();
    for b in base {
        let mut c = b.chars();
        let cap = match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            None => continue,
        };
        for f in [b.clone(), cap.clone(), format!("{cap}.")] {
            if !out.contains(&f) {
                out.push(f);
            }
        }
    }
    out
}

/// Voice activity: trims the recording to the spoken part. Returns None if nobody spoke.
pub fn trim_speech(audio: &[f32]) -> Option<&[f32]> {
    let win = (RATE / 50) as usize; // 20 ms
    if audio.len() < win * 5 {
        return None;
    }
    let energies: Vec<f32> = audio.chunks(win).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let mut sorted = energies.clone();
    sorted.sort_by(f32::total_cmp);
    let floor = sorted[sorted.len() / 10].max(0.002);
    let thresh = (floor * 3.0).max(0.01);
    let first = energies.iter().position(|&e| e > thresh)?;
    let last = energies.iter().rposition(|&e| e > thresh)?;
    let loud = energies[first..=last].iter().filter(|&&e| e > thresh).count();
    if loud < 4 {
        return None; // under 80 ms of sound: a click, not a phrase
    }
    let pad = 10; // 200 ms either side
    let a = first.saturating_sub(pad) * win;
    let b = ((last + 1 + pad) * win).min(audio.len());
    Some(&audio[a..b])
}

/// Simple resampler (linear) to 16 kHz mono.
pub fn to_16k(samples: &[f32], rate: u32, channels: u16) -> Vec<f32> {
    let ch = channels.max(1) as usize;
    let mono: Vec<f32> = samples.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect();
    if rate == RATE {
        return mono;
    }
    let step = rate as f64 / RATE as f64;
    let n = (mono.len() as f64 / step) as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * step;
            let j = x as usize;
            let f = (x - j as f64) as f32;
            let a = mono[j];
            let b = *mono.get(j + 1).unwrap_or(&a);
            a + (b - a) * f
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrase_forms() {
        let f = forms("scm mode", &["S. C. M. mode"]);
        assert!(f.contains(&"Scm mode.".to_string()));
        assert!(f.contains(&"S. C. M. mode.".to_string()));
    }

    #[test]
    fn decide_needs_clear_winner() {
        let s = |a: f32, b: f32| vec![("gear down".to_string(), a), ("gear up".to_string(), b)];
        assert!(decide(&s(-0.5, -3.0)).is_some());
        assert!(decide(&s(-0.5, -0.9)).is_none());
        assert!(decide(&s(-4.0, -6.0)).is_none());
    }

    #[test]
    fn trims_silence() {
        let mut a = vec![0.0f32; 16000];
        for (i, s) in a.iter_mut().enumerate().skip(6000).take(4000) {
            *s = (i as f32 * 0.05).sin() * 0.3;
        }
        let t = trim_speech(&a).unwrap();
        assert!(t.len() > 4000 && t.len() < 12000);
        assert!(trim_speech(&[0.0; 16000]).is_none());
        assert_eq!(to_16k(&[0.0; 960], 48000, 2).len(), 160);
    }

    /// SCDASH_ORT=... SCDASH_MOONSHINE=dir cargo test -p scdash-tts --release -- --ignored stt
    #[test]
    #[ignore]
    fn stt_real_model() {
        let ort = std::env::var("SCDASH_ORT").unwrap();
        let dir = std::path::PathBuf::from(std::env::var("SCDASH_MOONSHINE").unwrap());
        let mut m = Moonshine::load(Path::new(&ort), &dir).unwrap();
        let wav = std::fs::read(dir.join("test_wavs/0.wav")).unwrap();
        let pcm: Vec<f32> = wav[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
        let text = m.transcribe(&pcm).unwrap();
        assert!(text.to_lowercase().contains("yellow lamps"), "{text}");
    }
}

