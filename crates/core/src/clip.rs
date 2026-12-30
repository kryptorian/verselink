//! One short message in somebody's voice, as it goes through the squad session: Opus, with its rate
//! in front. About 3 KB for each second, so a message is as cheap to pass on as a line of text.

use opus2::{Application, Bitrate, Channels, Decoder, Encoder};

/// The form, in case it ever changes.
const FORM: u8 = 1;
const BITS: i32 = 24_000;
/// The longest message: somebody's own voice is at most 20 seconds, a call with its effects a little more.
pub const LONGEST_S: usize = 30;
/// What nobody can go over with that.
pub const MAX: usize = 120_000;
/// Opus' longest piece, 60 ms, needs the least around it.
const PIECE_MS: usize = 60;
const RATES: [u32; 3] = [16_000, 24_000, 48_000];

/// One channel. None: a rate that Opus doesn't know, or nothing in it.
pub fn pack(sound: &[f32], rate: u32) -> Option<Vec<u8>> {
    if sound.is_empty() || !RATES.contains(&rate) {
        return None;
    }
    let mut opus = Encoder::new(rate, Channels::Mono, Application::Voip).ok()?;
    opus.set_bitrate(Bitrate::Bits(BITS)).ok()?;
    let mut out = vec![FORM, (rate / 1000) as u8];
    let n = rate as usize * PIECE_MS / 1000;
    let mut room = [0u8; 1500];
    for piece in sound[..sound.len().min(LONGEST_S * rate as usize)].chunks(n) {
        let mut whole = piece.to_vec();
        whole.resize(n, 0.0);
        let len = opus.encode_float(&whole, &mut room).ok()?;
        out.extend((len as u16).to_le_bytes());
        out.extend(&room[..len]);
    }
    Some(out)
}

/// The sound and its rate. Whoever sent it: anything that isn't in this form, or is too long, is refused.
pub fn unpack(b: &[u8]) -> Option<(Vec<f32>, u32)> {
    let (&[form, k], mut rest) = b.split_first_chunk::<2>()?;
    let rate = k as u32 * 1000;
    if form != FORM || !RATES.contains(&rate) || b.len() > MAX {
        return None;
    }
    let mut opus = Decoder::new(rate, Channels::Mono).ok()?;
    let (n, most) = (rate as usize * PIECE_MS / 1000, LONGEST_S * rate as usize);
    let mut out = Vec::new();
    let mut room = vec![0.0f32; n];
    while !rest.is_empty() {
        let (len, more) = rest.split_first_chunk::<2>()?;
        let (piece, more) = more.split_at_checked(u16::from_le_bytes(*len) as usize)?;
        if piece.is_empty() {
            return None;
        }
        let got = opus.decode_float(piece, &mut room, false).ok()?;
        out.extend(room[..got].iter().map(|x| if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 }));
        if out.len() > most + n {
            return None;
        }
        rest = more;
    }
    (!out.is_empty()).then_some((out, rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_comes_out_as_it_went_in() {
        for rate in RATES {
            let s: Vec<f32> = (0..rate as usize * 5).map(|i| (i as f32 * 440.0 * 6.2832 / rate as f32).sin() * 0.5).collect();
            let b = pack(&s, rate).unwrap();
            assert!(b.len() < 20_000, "{}", b.len());
            let (o, r) = unpack(&b).unwrap();
            let loud = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
            assert!(r == rate && o.len().abs_diff(s.len()) < rate as usize / 10 && (loud(&o) - loud(&s)).abs() < 0.05, "{} {}", o.len(), loud(&o));
        }
        assert!(pack(&[], 16_000).is_none() && pack(&[0.0; 100], 44_100).is_none());
        let long = pack(&vec![0.1; 16_000 * 60], 16_000).unwrap();
        assert!(long.len() < MAX && unpack(&long).unwrap().0.len() <= 16_000 * LONGEST_S);
    }

    #[test]
    fn rubbish_is_refused() {
        for b in [&b""[..], &[1], &[1, 16], &[2, 16, 1, 0, 9], &[1, 17, 1, 0, 9], &[1, 16, 200, 0, 9], &[1, 16, 0, 0], b"RIFF----WAVE"] {
            assert!(unpack(b).is_none(), "{b:?}");
        }
        // Whatever the bytes say, it neither ends the program nor grows without end.
        let mut x = 7u32;
        for _ in 0..300 {
            let mut b = vec![1, 16];
            for _ in 0..40 {
                b.extend([30, 0]);
                b.extend((0..30).map(|_| { x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345); (x >> 16) as u8 }));
            }
            assert!(unpack(&b).is_none_or(|(s, _)| s.len() < 16_000 * 8 && s.iter().all(|x| x.abs() <= 1.0)));
        }
        assert!(unpack(&[&[1, 16][..], &[0; MAX]].concat()).is_none());
    }
}
