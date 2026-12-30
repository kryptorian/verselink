//! NVIDIA's larger speech recognisers (Parakeet TDT and Nemotron Speech Streaming) on ONNX Runtime,
//! as exported by sherpa-onnx: an encoder, a small network that remembers the text so far, and one
//! that joins the two. They only write down what was said. English, on the processor.

use std::path::Path;

use ort::session::{Session, SessionInputValue};
use ort::value::Tensor;

use crate::stt::RATE;

const MELS: usize = 128;
const FFT: usize = 512;
const WINDOW: usize = 400;
const HOP: usize = 160;
const STATE: usize = 640;
/// Most pieces written for one moment of sound, so that a confused model can't go on forever.
const PER_FRAME: usize = 10;

/// Nemotron reads fixed stretches, each with the end of the one before.
const PIECE: usize = 121;
const STEP: usize = 112;
/// The part of each stretch it has seen already. Before the first one there is none.
const SEEN: usize = PIECE - STEP;
const LAYERS: usize = 24;
const PAST: usize = 70;
const WIDTH: usize = 1024;
const CONV: usize = 8;

/// Files of a model in its folder. Parakeet keeps the encoder's numbers in a file of their own.
pub const PARAKEET_FILES: &[&str] = &["encoder.int8.onnx", "encoder.int8.weights", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"];
pub const NEMOTRON_FILES: &[&str] = &["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Hears the whole recording at once, and says how long each piece of text lasts.
    Parakeet,
    /// Goes through the recording in stretches of 1.12 seconds.
    Nemotron,
}

pub struct Nemo {
    kind: Kind,
    enc: Session,
    dec: Session,
    join: Session,
    names: Vec<String>,
    mel: Mel,
}

/// Linux keeps the memory of a recogniser that was dropped (700 MB for Nemotron) until it is asked
/// to give it back. Windows returns it by itself.
pub fn give_back_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: a glibc function that takes a number and is safe to call from any thread.
        unsafe { malloc_trim(0) };
    }
}

fn e(e: ort::Error) -> String {
    e.to_string()
}

impl Nemo {
    pub fn load(dll: &Path, dir: &Path, kind: Kind) -> Result<Self, String> {
        let env = crate::init_runtime(dll)?;
        let open = |name: &str| -> Result<Session, String> {
            Session::builder(&env)
                .map_err(e)?
                .with_intra_threads(2)
                .map_err(|e| e.to_string())?
                // Without this, a second, rearranged copy of the model is kept in memory.
                .with_config_entry("session.disable_prepacking", "1")
                .map_err(|e| e.to_string())?
                .commit_from_file(dir.join(name))
                .map_err(|e| format!("could not open speech model {name}: {e}"))
        };
        let tokens = std::fs::read_to_string(dir.join("tokens.txt")).map_err(|e| format!("could not read tokens.txt: {e}"))?;
        let mut names = Vec::new();
        for line in tokens.lines() {
            let (piece, id) = line.rsplit_once(' ').ok_or("tokens.txt is damaged")?;
            if id.trim().parse() != Ok(names.len()) {
                return Err("tokens.txt is damaged".into());
            }
            names.push(piece.to_string());
        }
        if names.last().map(String::as_str) != Some("<blk>") {
            return Err("tokens.txt is damaged".into());
        }
        Ok(Self { kind, enc: open("encoder.int8.onnx")?, dec: open("decoder.int8.onnx")?, join: open("joiner.int8.onnx")?, names, mel: Mel::new() })
    }

    /// Writes down what was said. `audio` is 16 kHz mono.
    pub fn transcribe(&mut self, audio: &[f32]) -> Result<String, String> {
        if audio.len() < RATE as usize / 5 {
            return Ok(String::new());
        }
        let audio = level(audio);
        let mut text = Text::new(self.names.len() - 1);
        match self.kind {
            Kind::Parakeet => {
                // Half a second of silence at the end, or it may miss the last word.
                let mut sound = audio;
                sound.resize(sound.len() + RATE as usize / 2, 0.0);
                let mut feats = self.mel.features(&sound);
                even_out(&mut feats);
                let n = feats.len() / MELS;
                let out = self.enc.run(ort::inputs![Tensor::from_array(([1usize, MELS, n], by_band(&feats))).map_err(e)?, Tensor::from_array(([1usize], vec![n as i64])).map_err(e)?]).map_err(e)?;
                let (shape, data) = out[0].try_extract_tensor::<f32>().map_err(e)?;
                let (dim, frames) = (shape[1] as usize, shape[2] as usize);
                let mut t = 0;
                while t < frames {
                    t += text.step(&mut self.dec, &mut self.join, &column(data, dim, frames, t), true)?;
                }
            }
            Kind::Nemotron => {
                // Silence before the first stretch stands in for the part it takes as seen, and
                // silence at the end gives the last word its time.
                let mut sound = vec![0.0; SEEN * HOP];
                sound.extend(&audio);
                let need = sound.len() / HOP + 40;
                let pieces = need.saturating_sub(PIECE).div_ceil(STEP) + 1;
                sound.resize((PIECE + (pieces - 1) * STEP) * HOP, 0.0);
                let feats = self.mel.features(&sound);
                let (mut past, mut conv, mut len) = (vec![0.0f32; LAYERS * PAST * WIDTH], vec![0.0f32; LAYERS * WIDTH * CONV], vec![0i64]);
                for p in 0..pieces {
                    let from = p * STEP * MELS;
                    let out = self
                        .enc
                        .run(ort::inputs![
                            Tensor::from_array(([1usize, MELS, PIECE], by_band(&feats[from..from + PIECE * MELS]))).map_err(e)?,
                            Tensor::from_array(([1usize], vec![PIECE as i64])).map_err(e)?,
                            Tensor::from_array(([1usize, LAYERS, PAST, WIDTH], std::mem::take(&mut past))).map_err(e)?,
                            Tensor::from_array(([1usize, LAYERS, WIDTH, CONV], std::mem::take(&mut conv))).map_err(e)?,
                            Tensor::from_array(([1usize], std::mem::take(&mut len))).map_err(e)?,
                        ])
                        .map_err(e)?;
                    past = out[2].try_extract_tensor::<f32>().map_err(e)?.1.to_vec();
                    conv = out[3].try_extract_tensor::<f32>().map_err(e)?.1.to_vec();
                    len = out[4].try_extract_tensor::<i64>().map_err(e)?.1.to_vec();
                    let (shape, data) = out[0].try_extract_tensor::<f32>().map_err(e)?;
                    let (dim, frames) = (shape[1] as usize, shape[2] as usize);
                    for t in 0..frames {
                        text.step(&mut self.dec, &mut self.join, &column(data, dim, frames, t), false)?;
                    }
                }
            }
        }
        let said: String = text.ids.iter().filter_map(|&i| self.names.get(i)).map(String::as_str).collect();
        Ok(said.replace("<unk>", "").replace('▁', " ").trim().to_string())
    }
}

/// The text so far, and what the model remembers of it.
struct Text {
    ids: Vec<usize>,
    blank: usize,
    states: [Vec<f32>; 2],
    /// What the small network makes of the text so far, until another piece is added.
    seen: Option<(Vec<f32>, [Vec<f32>; 2])>,
    here: usize,
}

impl Text {
    fn new(blank: usize) -> Self {
        Self { ids: Vec::new(), blank, states: [vec![0.0; 2 * STATE], vec![0.0; 2 * STATE]], seen: None, here: 0 }
    }

    /// Writes what belongs to one moment of sound. With `timed`, returns how many to move on.
    fn step(&mut self, dec: &mut Session, join: &mut Session, sound: &[f32], timed: bool) -> Result<usize, String> {
        loop {
            if self.seen.is_none() {
                let last = self.ids.last().copied().unwrap_or(self.blank);
                let state = |i: usize| -> Result<SessionInputValue<'static>, String> { Ok(Tensor::from_array(([2usize, 1, STATE], self.states[i].clone())).map_err(e)?.into()) };
                let out = dec
                    .run([Tensor::from_array(([1usize, 1], vec![last as i32])).map_err(e)?.into(), Tensor::from_array(([1usize], vec![1i32])).map_err(e)?.into(), state(0)?, state(1)?].as_slice())
                    .map_err(e)?;
                let get = |i: usize| -> Result<Vec<f32>, String> { Ok(out[i].try_extract_tensor::<f32>().map_err(e)?.1.to_vec()) };
                self.seen = Some((get(0)?, [get(2)?, get(3)?]));
            }
            let text = &self.seen.as_ref().unwrap().0;
            let out = join.run(ort::inputs![Tensor::from_array(([1usize, sound.len(), 1], sound.to_vec())).map_err(e)?, Tensor::from_array(([1usize, text.len(), 1], text.clone())).map_err(e)?]).map_err(e)?;
            let (_, scores) = out[0].try_extract_tensor::<f32>().map_err(e)?;
            if scores.len() <= self.blank {
                return Err("The speech model gave an unexpected answer.".into());
            }
            let id = best(&scores[..=self.blank]);
            let skip = if timed { best(&scores[self.blank + 1..]) } else { 0 };
            if id != self.blank {
                self.ids.push(id);
                self.states = self.seen.take().unwrap().1;
                self.here += 1;
            }
            if id == self.blank || skip > 0 || self.here >= PER_FRAME {
                self.here = 0;
                return Ok(skip.max(1));
            }
        }
    }
}

fn best(v: &[f32]) -> usize {
    v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(i, _)| i)
}

fn column(data: &[f32], dim: usize, frames: usize, t: usize) -> Vec<f32> {
    (0..dim).map(|d| data[d * frames + t]).collect()
}

/// Moment after moment, to band after band.
fn by_band(feats: &[f32]) -> Vec<f32> {
    let n = feats.len() / MELS;
    (0..MELS).flat_map(|m| (0..n).map(move |t| feats[t * MELS + m])).collect()
}

/// Brings a quiet microphone up: these models hear quiet speech badly.
fn level(audio: &[f32]) -> Vec<f32> {
    let peak = audio.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let gain = if peak > 1e-4 { (0.6 / peak).min(30.0) } else { 1.0 };
    audio.iter().map(|x| x * gain).collect()
}

/// Every band to an average of 0 and a spread of 1 over the recording, as Parakeet was trained.
fn even_out(feats: &mut [f32]) {
    let n = (feats.len() / MELS).max(2) as f32;
    for m in 0..MELS {
        let mean = feats.iter().skip(m).step_by(MELS).sum::<f32>() / n;
        let spread = (feats.iter().skip(m).step_by(MELS).map(|x| (x - mean).powi(2)).sum::<f32>() / (n - 1.0)).sqrt() + 1e-5;
        feats.iter_mut().skip(m).step_by(MELS).for_each(|x| *x = (*x - mean) / spread);
    }
}

/// Sound as 128 loudness bands every 10 ms, the way NVIDIA's NeMo toolkit makes them.
struct Mel {
    window: Vec<f32>,
    /// Per band: the first frequency step, and the weight of each from there.
    bands: Vec<(usize, Vec<f32>)>,
    turns: Vec<(f32, f32)>,
}

impl Mel {
    fn new() -> Self {
        use std::f64::consts::PI;
        // Slaney's scale: even steps up to 1000 Hz, then even ratios.
        let to_hz = |m: f64| if m < 15.0 { m * 200.0 / 3.0 } else { 1000.0 * ((m - 15.0) * 6.4f64.ln() / 27.0).exp() };
        let top = 15.0 + (RATE as f64 / 2.0 / 1000.0).ln() * 27.0 / 6.4f64.ln();
        let edge: Vec<f64> = (0..MELS + 2).map(|i| to_hz(top * i as f64 / (MELS + 1) as f64)).collect();
        let bands = (0..MELS)
            .map(|b| {
                let (lo, mid, hi) = (edge[b], edge[b + 1], edge[b + 2]);
                let weight = |k: usize| {
                    let f = k as f64 * RATE as f64 / FFT as f64;
                    ((f - lo) / (mid - lo)).min((hi - f) / (hi - mid)).max(0.0) * 2.0 / (hi - lo)
                };
                let used: Vec<usize> = (0..=FFT / 2).filter(|&k| weight(k) > 0.0).collect();
                let first = used.first().copied().unwrap_or(0);
                (first, used.iter().map(|&k| weight(k) as f32).collect())
            })
            .collect();
        Self {
            window: (0..WINDOW).map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / (WINDOW - 1) as f64).cos()) as f32).collect(),
            bands,
            turns: (0..FFT / 2).map(|k| { let a = -2.0 * PI * k as f64 / FFT as f64; (a.cos() as f32, a.sin() as f32) }).collect(),
        }
    }

    /// Moment after moment, 128 numbers each.
    fn features(&self, audio: &[f32]) -> Vec<f32> {
        let sharp: Vec<f32> = audio.iter().enumerate().map(|(i, x)| if i == 0 { *x } else { x - 0.97 * audio[i - 1] }).collect();
        let mut out = Vec::with_capacity(audio.len() / HOP * MELS);
        let mut buf = vec![(0.0f32, 0.0f32); FFT];
        for t in 0..audio.len() / HOP {
            buf.fill((0.0, 0.0));
            // The window's middle lies on the moment itself; past either end is silence.
            for (i, w) in self.window.iter().enumerate() {
                if let Some(x) = (t * HOP + i).checked_sub(WINDOW / 2).and_then(|k| sharp.get(k)) {
                    buf[i].0 = x * w;
                }
            }
            fft(&mut buf, &self.turns);
            out.extend(self.bands.iter().map(|(first, w)| (w.iter().zip(&buf[*first..]).map(|(w, (re, im))| w * (re * re + im * im)).sum::<f32>() + 2f32.powi(-24)).ln()));
        }
        out
    }
}

fn fft(a: &mut [(f32, f32)], turns: &[(f32, f32)]) {
    let n = a.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            a.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c, s) = turns[k * n / len];
                let (x, y) = (a[start + k], a[start + k + len / 2]);
                let z = (y.0 * c - y.1 * s, y.0 * s + y.1 * c);
                a[start + k] = (x.0 + z.0, x.1 + z.1);
                a[start + k + len / 2] = (x.0 - z.0, x.1 - z.1);
            }
        }
        len *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lands_in_its_band() {
        let mel = Mel::new();
        assert!(mel.bands.iter().all(|(_, w)| !w.is_empty()));
        let tone = |hz: f32| -> Vec<f32> { (0..16_000).map(|i| (i as f32 * hz * std::f32::consts::TAU / 16_000.0).sin() * 0.5).collect() };
        let peak = |hz: f32| { let f = mel.features(&tone(hz)); assert_eq!(f.len(), 100 * MELS); best(&f[50 * MELS..51 * MELS]) };
        let (low, mid, high) = (peak(300.0), peak(1_000.0), peak(6_000.0));
        assert!(low < mid && mid < high, "{low} {mid} {high}");
        let (first, w) = &mel.bands[mid];
        assert!((*first..first + w.len()).contains(&32), "1000 Hz is step 32 of 512");
    }

    #[test]
    fn quiet_and_loud_sound_the_same() {
        let loud: Vec<f32> = (0..800).map(|i| (i as f32 * 0.1).sin() * 0.5).collect();
        let quiet: Vec<f32> = loud.iter().map(|x| x * 0.05).collect();
        assert!(level(&loud).iter().zip(level(&quiet)).all(|(a, b)| (a - b).abs() < 1e-3));
        assert_eq!(level(&[0.0; 10]), vec![0.0; 10]);
        let mut f: Vec<f32> = (0..MELS * 5).map(|i| (i / MELS) as f32).collect();
        even_out(&mut f);
        assert!(f.iter().sum::<f32>().abs() < 1e-2);
    }

    /// SCDASH_ORT=... SCDASH_PARAKEET=dir SCDASH_NEMOTRON=dir cargo test -p scdash-tts --release -- --ignored nemo
    #[test]
    #[ignore]
    fn nemo_real_models() {
        let ort = std::env::var("SCDASH_ORT").unwrap();
        for (var, kind) in [("SCDASH_PARAKEET", Kind::Parakeet), ("SCDASH_NEMOTRON", Kind::Nemotron)] {
            let dir = std::path::PathBuf::from(std::env::var(var).unwrap());
            let t = std::time::Instant::now();
            let mut m = Nemo::load(Path::new(&ort), &dir, kind).unwrap();
            eprintln!("{kind:?} loaded in {:?}", t.elapsed());
            for f in std::env::var("SCDASH_WAVS").unwrap().split(',') {
                let wav = std::fs::read(f).unwrap();
                let pcm: Vec<f32> = wav[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
                let t = std::time::Instant::now();
                let text = m.transcribe(&pcm).unwrap();
                eprintln!("{kind:?} {:.1} s of sound in {:?}: {text}", pcm.len() as f32 / 16_000.0, t.elapsed());
                assert!(!text.is_empty());
            }
        }
    }
}
