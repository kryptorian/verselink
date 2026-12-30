//! A voice while it is spoken: small pieces of Opus, one after the other, for a private call.
//! A piece begins with what it is (FIRST, LAST), then come the frames, each with its length.

use crate::radiofx::{Biquad, Noise, TALK_RATE};
use opus2::{Application, Bitrate, Channels, Decoder, Encoder};

const FIRST: u8 = 1;
const LAST: u8 = 2;
const FRAME: usize = TALK_RATE as usize * 40 / 1000;
/// So much speech goes in one piece: less would be more messages, more would be later.
const PIECE: usize = 5;
/// The longest piece, also when several were put together: two seconds.
const MOST: usize = 50;
pub const MAX: usize = 1 + MOST * 502;

/// The player's side: resamples, makes it sound like a radio, packs it.
pub struct Mouth {
    opus: Encoder,
    fx: Radio,
    low: Option<(u32, [Biquad; 2])>,
    /// Where the next output sample is, counted from `before`, the last input sample of the piece before.
    pos: f64,
    before: f32,
    rest: Vec<f32>,
    begun: bool,
}

impl Mouth {
    pub fn new(effect: bool) -> Option<Self> {
        let mut opus = Encoder::new(TALK_RATE, Channels::Mono, Application::Voip).ok()?;
        opus.set_bitrate(Bitrate::Bits(24_000)).ok()?;
        Some(Self { opus, fx: Radio::new(effect), low: None, pos: 1.0, before: 0.0, rest: Vec::new(), begun: false })
    }

    /// One more bit of the microphone, one channel. Some: a piece is full, or it is the `last` one.
    pub fn speak(&mut self, sound: &[f32], rate: u32, last: bool) -> Option<Vec<u8>> {
        self.resample(sound, rate.max(1));
        let frames = if last { self.rest.len().div_ceil(FRAME).max(1) } else { self.rest.len() / FRAME / PIECE * PIECE };
        if frames == 0 {
            return None;
        }
        let n = (frames * FRAME).min(self.rest.len());
        let mut s: Vec<f32> = self.rest.drain(..n).collect();
        self.fx.run(&mut s, last);
        s.resize(frames * FRAME, 0.0);
        let mut out = vec![if self.begun { 0 } else { FIRST } | if last { LAST } else { 0 }];
        self.begun = true;
        let mut room = [0u8; 500];
        for f in s.chunks(FRAME) {
            let len = self.opus.encode_float(f, &mut room).ok()?;
            out.extend((len as u16).to_le_bytes());
            out.extend(&room[..len]);
        }
        Some(out)
    }

    fn resample(&mut self, sound: &[f32], rate: u32) {
        if sound.is_empty() {
            return;
        }
        if rate == TALK_RATE {
            return self.rest.extend(sound);
        }
        // Without what the lower rate can't hold.
        if self.low.as_ref().is_none_or(|l| l.0 != rate) {
            self.low = Some((rate, [(); 2].map(|_| Biquad::new(false, 7000.0, rate as f32))));
        }
        let low = &mut self.low.as_mut().unwrap().1;
        let s: Vec<f32> = sound.iter().map(|x| low.iter_mut().fold(*x, |y, f| f.run(y))).collect();
        let step = rate as f64 / TALK_RATE as f64;
        let at = |i: usize| if i == 0 { self.before } else { s[i - 1] };
        while (self.pos as usize) < s.len() {
            let i = self.pos as usize;
            let k = (self.pos - i as f64) as f32;
            self.rest.push(at(i) * (1.0 - k) + at(i + 1) * k);
            self.pos += step;
        }
        self.pos -= s.len() as f64;
        self.before = s[s.len() - 1];
    }
}

/// The radio's sound without waiting for the end of the sentence: narrow, a little overdriven, with a click at both ends.
struct Radio {
    on: bool,
    band: [Biquad; 4],
    noise: Noise,
    loud: f32,
    click: usize,
}

impl Radio {
    fn new(on: bool) -> Self {
        let r = TALK_RATE as f32;
        Self { on, band: [Biquad::new(true, 380.0, r), Biquad::new(true, 380.0, r), Biquad::new(false, 3000.0, r), Biquad::new(false, 3000.0, r)], noise: Noise(rand::random::<u32>() | 1), loud: 0.1, click: FRAME / 2 }
    }

    fn run(&mut self, s: &mut [f32], last: bool) {
        let end = if last { s.len().saturating_sub(FRAME) } else { usize::MAX };
        for (i, x) in s.iter_mut().enumerate() {
            // Quiet microphones come up, loud ones come down; silence stays silence.
            let a = x.abs();
            self.loud += (a - self.loud) * if a > self.loud { 0.02 } else { 0.00004 };
            let mut y = *x * (0.45 / self.loud.max(0.03));
            if self.on {
                let hiss = if self.click > 0 || i >= end { 0.22 } else { 0.012 };
                self.click = self.click.saturating_sub(1);
                y = (y * 1.8).tanh() * 0.75 + self.noise.next() * hiss;
                y = self.band.iter_mut().fold(y, |y, f| f.run(y));
            }
            *x = y.clamp(-0.9, 0.9);
        }
    }
}

/// Puts `more` behind `b`. False: `more` starts anew, or it would be too long.
pub fn join(b: &mut Vec<u8>, more: &[u8]) -> bool {
    if more.first().is_none_or(|k| k & FIRST != 0) || b.first().is_none_or(|k| k & LAST != 0) || b.len() + more.len() > MAX / 2 {
        return false;
    }
    b[0] |= more[0] & LAST;
    b.extend(&more[1..]);
    true
}

/// The other side: opens the pieces in their order.
#[derive(Default)]
pub struct Ear(Option<Decoder>);

impl Ear {
    /// The sound, whether somebody just began, and whether they stopped. None: not in this form.
    pub fn open(&mut self, b: &[u8]) -> Option<(Vec<f32>, bool, bool)> {
        let (kind, mut rest) = b.split_first()?;
        if b.len() > MAX || *kind > (FIRST | LAST) {
            return None;
        }
        let first = kind & FIRST != 0 || self.0.is_none();
        if first {
            self.0 = Decoder::new(TALK_RATE, Channels::Mono).ok();
        }
        let opus = self.0.as_mut()?;
        let mut out = Vec::new();
        let mut room = [0.0f32; TALK_RATE as usize * 120 / 1000];
        while !rest.is_empty() {
            let (len, more) = rest.split_first_chunk::<2>()?;
            let (f, more) = more.split_at_checked(u16::from_le_bytes(*len) as usize)?;
            if f.is_empty() || out.len() > MOST * FRAME {
                return None;
            }
            let n = opus.decode_float(f, &mut room, false).ok()?;
            out.extend(room[..n].iter().map(|x| if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 }));
            rest = more;
        }
        let last = kind & LAST != 0;
        if last {
            self.0 = None;
        }
        Some((out, first, last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_comes_through_piece_by_piece() {
        for (rate, effect) in [(48_000u32, false), (44_100, true), (16_000, false)] {
            let s: Vec<f32> = (0..rate * 3).map(|i| (i as f32 * 700.0 * 6.2832 / rate as f32).sin() * 0.05).collect();
            let (mut m, mut e) = (Mouth::new(effect).unwrap(), Ear::default());
            let (mut out, mut ends, mut bytes, mut n) = (Vec::new(), (0, 0), 0, 0);
            let mut got = |b: Vec<u8>| {
                bytes += b.len();
                n += 1;
                let (s, a, z) = e.open(&b).unwrap();
                out.extend(s);
                ends.0 += a as u32;
                ends.1 += z as u32;
            };
            for c in s.chunks(rate as usize / 10 + 7) {
                if let Some(b) = m.speak(c, rate, false) { got(b) }
            }
            got(m.speak(&[], rate, true).unwrap());
            assert_eq!(ends, (1, 1));
            assert!(out.len().abs_diff(48_000) < 1300 && n < 20 && bytes < 14_000, "{} {n} {bytes}", out.len());
            // The same tone, louder than it was, and no seams between the pieces: nothing beside it.
            let mid = &out[16_000..40_000];
            let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
            let mut b = Biquad::band(700.0, 3.0, 16_000.0);
            let tone: Vec<f32> = mid.iter().map(|x| b.run(*x)).collect();
            assert!(rms(mid) > 0.12 && rms(&tone[2000..]) > rms(mid) * 0.85, "{rate}: {} {}", rms(mid), rms(&tone[2000..]));
        }
    }

    #[test]
    fn pieces_join_and_rubbish_is_refused() {
        let mut m = Mouth::new(true).unwrap();
        let s = vec![0.1; 3200];
        let mut a = m.speak(&s, 16_000, false).unwrap();
        let b = m.speak(&s, 16_000, false).unwrap();
        let z = m.speak(&[], 16_000, true).unwrap();
        assert!(join(&mut a, &b) && join(&mut a, &z) && !join(&mut a, &b));
        assert_eq!(Ear::default().open(&a).map(|r| (r.0.len(), r.1, r.2)), Some((3200 * 2 + FRAME, true, true)));
        let mut e = Ear::default();
        for b in [&b""[..], &[9], &[0, 1], &[0, 5, 0, 1], &[0, 0, 0]] {
            assert!(e.open(b).is_none(), "{b:?}");
        }
        assert!(e.open(&vec![0; MAX + 1]).is_none());
    }
}
