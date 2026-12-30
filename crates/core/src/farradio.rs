//! What the rest of the squad hears while two pilots talk with each other: radio chatter from far away.
//! Now and then a few words get through, the rest is noise in the rhythm of speech. It is made on the PC
//! that passes the call on, and only this leaves it for the others: what doesn't get through is thrown away
//! here, not hidden in the sound. Nothing is written down or kept, and nothing here reads the game.

use crate::{
    live::Ear,
    radiofx::{Biquad, Noise, TALK_RATE},
};

const MS: usize = TALK_RATE as usize / 1000;
const WIN: usize = 20 * MS;
/// Whoever talks long is overheard in parts.
const LONGEST: usize = 8 * TALK_RATE as usize;
const SHORTEST: usize = 300 * MS;

/// One of the two, as their voice passes through.
#[derive(Default)]
pub struct Overheard {
    ear: Ear,
    said: Vec<f32>,
}

impl Overheard {
    /// One more piece of the voice. Some: enough of it to be overheard.
    pub fn take(&mut self, piece: &[u8]) -> Option<Vec<f32>> {
        let (sound, first, last) = self.ear.open(piece)?;
        if first {
            self.said.clear();
        }
        self.said.extend(sound);
        if !last && self.said.len() < LONGEST {
            return None;
        }
        Some(std::mem::take(&mut self.said)).filter(|s| s.len() >= SHORTEST)
    }
}

fn rms(s: &[f32]) -> f32 {
    (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
}

/// Cuts where the voice is quietest, after a word or two each: (from, to, somebody speaks in it).
fn cut(voice: &[f32]) -> Vec<(usize, usize, bool)> {
    let level: Vec<f32> = voice.chunks(WIN).map(rms).collect();
    let mut sorted = level.clone();
    sorted.sort_by(f32::total_cmp);
    let least = (sorted.get(sorted.len() * 9 / 10).copied().unwrap_or(0.0) * 0.15).max(0.002);
    let (mut out, mut at) = (Vec::new(), 0);
    while at < level.len() {
        let (a, b) = (at + 15, (at + 36).min(level.len()));
        let to = if a >= b { level.len() } else { (a..b).min_by(|x, y| level[*x].total_cmp(&level[*y])).map_or(b, |i| i + 1) };
        let loud = level[at..to].iter().filter(|l| **l > least).count() * 5 > to - at;
        out.push((at * WIN, (to * WIN).min(voice.len()), loud));
        at = to;
    }
    out
}

/// The same loudness and rhythm, and no words: a part of the sound in bits, in any order and direction.
fn babble(s: &[f32], noise: &mut Noise) -> Vec<f32> {
    let bit = 45 * MS;
    if s.len() < bit * 2 {
        return vec![0.0; s.len()];
    }
    // Only every other bit is used at all. The others are gone.
    let pool: Vec<usize> = (0..s.len() / bit).filter(|_| noise.part() < 0.5).collect();
    let pool = if pool.is_empty() { vec![0] } else { pool };
    let mut dull = [Biquad::new(false, 1300.0, TALK_RATE as f32), Biquad::new(false, 1300.0, TALK_RATE as f32)];
    let mut out = Vec::with_capacity(s.len());
    let mut gain = 1.0f32;
    while out.len() < s.len() {
        let p = pool[(noise.part() * pool.len() as f32) as usize % pool.len()] * bit;
        let (back, want) = (noise.part() < 0.6, if noise.part() < 0.35 { 0.08 } else { 0.55 + 0.45 * noise.part() });
        for i in 0..bit.min(s.len() - out.len()) {
            let edge = (i.min(bit - 1 - i) as f32 / (6 * MS) as f32).min(1.0);
            gain += (want - gain) * 0.01;
            let x = s[p + if back { bit - 1 - i } else { i }] * edge * gain;
            out.push(dull.iter_mut().fold(x, |y, f| f.run(y)));
        }
    }
    out
}

/// The chatter that others hear of this, one channel at TALK_RATE.
pub fn chatter(voice: &[f32]) -> Vec<f32> {
    let mut noise = Noise(rand::random::<u32>() | 1);
    let peak = voice.iter().fold(0.05f32, |m, x| m.max(x.abs()));
    let voice: Vec<f32> = voice.iter().map(|x| x / peak).collect();
    let parts = cut(&voice);
    let spoken: Vec<usize> = (0..parts.len()).filter(|i| parts[*i].2).collect();
    // About one in three gets through, never two in a row, and never all that was said.
    let mut clear = Vec::new();
    if spoken.len() > 1 {
        let mut next = (noise.part() * 2.0) as usize;
        while next < spoken.len() {
            clear.push(spoken[next]);
            next += 2 + (noise.part() * 2.5) as usize;
        }
    }
    let (open, tail) = (90 * MS, 140 * MS);
    let mut out = vec![0.0f32; open];
    let mut holes = vec![1.0f32; open];
    for (i, (a, b, loud)) in parts.iter().enumerate() {
        let s = &voice[*a..*b];
        if clear.contains(&i) {
            let n = s.len();
            out.extend(s.iter().enumerate().map(|(k, x)| x * (k.min(n - 1 - k) as f32 / (25 * MS) as f32).min(1.0)));
            holes.extend(std::iter::repeat_n(0.0, n));
        } else {
            out.extend(babble(s, &mut noise).iter().map(|x| x * if *loud { 0.75 } else { 0.4 }));
            holes.extend(std::iter::repeat_n(if *loud { 1.0 } else { 0.4 }, s.len()));
        }
    }
    out.resize(out.len() + tail, 0.0);
    holes.resize(out.len(), 1.0);
    let r = TALK_RATE as f32;
    let mut band = [Biquad::new(true, 450.0, r), Biquad::new(true, 450.0, r), Biquad::new(false, 2500.0, r), Biquad::new(false, 2500.0, r)];
    let (mut hole, mut crackle, n) = (0.0f32, 0.0f32, out.len());
    for (i, x) in out.iter_mut().enumerate() {
        hole += (holes[i] - hole) * 0.002;
        if noise.part() < (1.5 + 7.0 * hole) / r {
            crackle = 0.6;
        }
        crackle *= 0.98;
        let hiss = if i < 40 * MS || i + 90 * MS > n { 0.22 } else { 0.03 + 0.07 * hole };
        let y = (*x * 2.4).tanh() * 0.7 + noise.next() * (hiss + crackle * 0.5);
        *x = band.iter_mut().fold(y, |y, f| f.run(y));
    }
    let peak = out.iter().fold(0.05f32, |m, x| m.max(x.abs()));
    out.iter_mut().for_each(|x| *x *= 0.7 / peak);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words as short rising tones, each with its own pitch, and pauses between them. A tone that stays the same
    /// would still look like itself after its bits have been shuffled.
    fn words(n: usize) -> Vec<f32> {
        (0..n).flat_map(|w| {
            let f = 500.0 + 90.0 * w as f32;
            let tone = (0..400 * MS).map(move |i| { let t = i as f32 / TALK_RATE as f32; ((f + 700.0 * t) * t * 6.2832).sin() * 0.3 });
            tone.chain(std::iter::repeat_n(0.0, 80 * MS))
        }).collect()
    }

    /// How much of `b` is in `a`, at the same place.
    fn alike(a: &[f32], b: &[f32]) -> f32 {
        let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        dot / (rms(a) * rms(b) * a.len().min(b.len()) as f32).max(1e-6)
    }

    #[test]
    fn only_some_words_get_through() {
        let v = words(12);
        let one = 480 * MS;
        let (mut most, mut least) = (0, 99);
        for _ in 0..12 {
            let c = chatter(&v);
            assert!(c.iter().all(|x| x.is_finite() && x.abs() <= 0.71));
            assert!(c.len().abs_diff(v.len()) < 400 * MS);
            // Which words are still themselves: the filter shifts them a little.
            let through = (0..12).filter(|w| {
                let word = &v[w * one + 60 * MS..w * one + 340 * MS];
                (0..40).any(|d| alike(&c[90 * MS + w * one + 60 * MS + d..], word) > 0.75)
            }).count();
            (most, least) = (most.max(through), least.min(through));
        }
        assert!(least >= 1 && most <= 7, "{least} to {most} of 12");
    }

    #[test]
    fn a_single_word_is_never_understood() {
        for _ in 0..20 {
            let c = chatter(&words(1));
            let v = words(1);
            assert!((0..40).all(|d| alike(&c[90 * MS + 60 * MS + d..], &v[60 * MS..340 * MS]) < 0.75));
        }
        assert!(!chatter(&[]).is_empty() && !chatter(&[0.0; 5000]).is_empty());
    }

    #[test]
    fn pieces_are_put_together_until_they_stop() {
        let mut m = crate::live::Mouth::new(true).unwrap();
        let mut o = Overheard::default();
        let v = words(24);
        let mut got = Vec::new();
        for c in v.chunks(1600) {
            got.extend(m.speak(c, TALK_RATE, false).and_then(|b| o.take(&b)));
        }
        got.extend(m.speak(&[], TALK_RATE, true).and_then(|b| o.take(&b)));
        assert_eq!(got.len(), 2, "eight seconds, then the rest");
        assert!(got.iter().map(Vec::len).sum::<usize>().abs_diff(v.len()) < 2000);
        assert!(o.take(b"rubbish").is_none());
    }

    /// What a good recogniser still understands of real sentences.
    /// SCDASH_ORT=… SCDASH_KOKORO=dir SCDASH_PARAKEET=dir cargo test --release -p scdash-core -- --ignored farradio --nocapture
    #[test]
    #[ignore]
    fn real_sentences_become_scraps() {
        let var = |k: &str| std::path::PathBuf::from(std::env::var(k).unwrap());
        let (ort, tts) = (var("SCDASH_ORT"), var("SCDASH_KOKORO"));
        let mut voice = scdash_tts::Kokoro::load(&ort, &tts.join("kokoro-v1.0.int8.onnx"), &tts.join("voices-v1.0.bin")).unwrap();
        let mut ears = crate::listen::Engine::load(&crate::listen::MODELS[1], &ort, &var("SCDASH_PARAKEET")).unwrap();
        let (mut all, mut got) = (0, 0);
        for (i, text) in ["I have two ships on my left, come in low behind the station", "My engine is dead and the shields are gone, how long until you get here", "Copy that, I will meet you at the landing pad in five minutes", "Take the big one first and then help me with the other two"].iter().enumerate() {
            let clear = crate::listen::to_16k(&voice.synth(text, ["am_michael", "af_heart"][i % 2], 1.0).unwrap(), 24_000, 1);
            let said = ears.transcribe(&chatter(&clear)).unwrap();
            let heard = crate::copilot::normalize(&said);
            let n = crate::copilot::normalize(text).split(' ').filter(|w| heard.split(' ').any(|h| h == *w)).count();
            println!("{n} of {}: {text}\n        {said}", text.split(' ').count());
            (all, got) = (all + text.split(' ').count(), got + n);
        }
        assert!(got * 2 < all, "{got} of {all} words");
    }
}
