//! Cuts a piece out of an MP4 or MOV without encoding it again: the picture and sound are copied as
//! they are, so it takes a moment and loses nothing. A video can only begin at a full picture (a
//! "sync sample"), so the piece may start a little earlier than asked.
//! Also reads MP4s that were written in fragments (OBS, a browser's recorder) and writes them as ordinary ones, which
//! every player can jump around in and shows the length of.

use std::{
    fs::File,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
};

type Res<T> = Result<T, String>;
const ODD: &str = "This video is built in a way VerseLink can't cut.";

/// A piece of the file: its kind, and where its content lies in `buf`.
#[derive(Clone, Copy)]
struct Atom {
    kind: [u8; 4],
    start: usize,
    body: usize,
    end: usize,
}

fn u32_at(b: &[u8], i: usize) -> Res<u32> {
    b.get(i..i + 4).map(|x| u32::from_be_bytes(x.try_into().unwrap())).ok_or_else(|| ODD.into())
}
fn u64_at(b: &[u8], i: usize) -> Res<u64> {
    Ok((u32_at(b, i)? as u64) << 32 | u32_at(b, i + 4)? as u64)
}

fn atoms(b: &[u8], mut at: usize, end: usize) -> Res<Vec<Atom>> {
    let mut out = vec![];
    while at + 8 <= end {
        let (mut size, mut head) = (u32_at(b, at)? as usize, 8);
        if size == 1 {
            size = usize::try_from(u64_at(b, at + 8)?).map_err(|_| ODD)?;
            head = 16;
        } else if size == 0 {
            size = end - at;
        }
        if size < head || size > end - at {
            return Err(ODD.into());
        }
        out.push(Atom { kind: b[at + 4..at + 8].try_into().unwrap(), start: at, body: at + head, end: at + size });
        at += size;
    }
    Ok(out)
}

fn child(b: &[u8], a: Atom, kind: &[u8; 4]) -> Option<Atom> {
    atoms(b, a.body, a.end).ok()?.into_iter().find(|x| &x.kind == kind)
}
fn within(b: &[u8], a: Atom, path: &[&[u8; 4]]) -> Option<Atom> {
    path.iter().try_fold(a, |a, k| child(b, a, k))
}

fn pack(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat()
}
fn put(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_be_bytes());
}

#[derive(Clone, Copy)]
struct Sample {
    offset: u64,
    size: u32,
    dts: u64,
    dur: u32,
    /// Shown this much after it is decoded.
    cts: i64,
    sync: bool,
    desc: u32,
}

struct Track {
    atom: Atom,
    id: u32,
    video: bool,
    scale: u32,
    /// Added to a sample's own time to get its time in the film, in seconds.
    shift: f64,
    has_cts: bool,
    has_sync: bool,
    samples: Vec<Sample>,
}

impl Track {
    fn shown(&self, s: &Sample) -> f64 {
        (s.dts as f64 + s.cts as f64) / self.scale as f64 + self.shift
    }
}

/// The time scale and length in an "mvhd" or "mdhd".
fn clock(b: &[u8], a: Atom) -> Res<(u32, u64)> {
    Ok(if b.get(a.body) == Some(&1) { (u32_at(b, a.body + 20)?, u64_at(b, a.body + 24)?) } else { (u32_at(b, a.body + 12)?, u32_at(b, a.body + 16)? as u64) })
}

fn track(b: &[u8], atom: Atom, film: u32, in_fragments: bool) -> Res<Option<Track>> {
    let tkhd = child(b, atom, b"tkhd").ok_or(ODD)?;
    let id = u32_at(b, tkhd.body + if b.get(tkhd.body) == Some(&1) { 20 } else { 12 })?;
    let mdia = child(b, atom, b"mdia").ok_or(ODD)?;
    let hdlr = child(b, mdia, b"hdlr").ok_or(ODD)?;
    let video = match b.get(hdlr.body + 8..hdlr.body + 12) {
        Some(b"vide") => true,
        Some(b"soun") => false,
        _ => return Ok(None),
    };
    let (scale, _) = clock(b, child(b, mdia, b"mdhd").ok_or(ODD)?)?;
    let stbl = within(b, mdia, &[b"minf", b"stbl"]).ok_or(ODD)?;
    let table = |k: &[u8; 4]| child(b, stbl, k);
    let count = |a: Atom, at: usize| -> Res<usize> { Ok((u32_at(b, a.body + at)? as usize).min(20_000_000)) };

    let stsz = table(b"stsz").ok_or(ODD)?;
    let (same, n) = (u32_at(b, stsz.body + 4)?, count(stsz, 8)?);
    if scale == 0 || (n == 0 && !in_fragments) {
        return Ok(None);
    }
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let size = if same > 0 { same } else { u32_at(b, stsz.body + 12 + i * 4)? };
        samples.push(Sample { offset: 0, size, dts: 0, dur: 0, cts: 0, sync: true, desc: 1 });
    }

    let stts = table(b"stts").ok_or(ODD)?;
    let (mut i, mut dts) = (0, 0u64);
    for e in 0..count(stts, 4)? {
        let (many, dur) = (u32_at(b, stts.body + 8 + e * 8)?, u32_at(b, stts.body + 12 + e * 8)?);
        for _ in 0..many {
            let Some(s) = samples.get_mut(i) else { break };
            (s.dts, s.dur) = (dts, dur);
            dts += dur as u64;
            i += 1;
        }
    }
    let ctts = table(b"ctts");
    if let Some(t) = ctts {
        let mut i = 0;
        for e in 0..count(t, 4)? {
            let (many, off) = (u32_at(b, t.body + 8 + e * 8)?, u32_at(b, t.body + 12 + e * 8)?);
            for _ in 0..many {
                let Some(s) = samples.get_mut(i) else { break };
                s.cts = off as i32 as i64;
                i += 1;
            }
        }
    }
    let stss = table(b"stss");
    if let Some(t) = stss {
        samples.iter_mut().for_each(|s| s.sync = false);
        for e in 0..count(t, 4)? {
            if let Some(s) = (u32_at(b, t.body + 8 + e * 4)? as usize).checked_sub(1).and_then(|i| samples.get_mut(i)) {
                s.sync = true;
            }
        }
    }

    // Where each sample lies: chunk by chunk.
    let stsc = table(b"stsc").ok_or(ODD)?;
    let (chunks, wide) = match (table(b"stco"), table(b"co64")) {
        (Some(t), _) => (t, false),
        (_, Some(t)) => (t, true),
        _ => return Err(ODD.into()),
    };
    let (runs, total) = (count(stsc, 4)?, count(chunks, 4)?);
    let mut i = 0;
    for r in 0..runs {
        let at = stsc.body + 8 + r * 12;
        let (first, per, desc) = (u32_at(b, at)? as usize, u32_at(b, at + 4)?, u32_at(b, at + 8)?);
        let last = if r + 1 < runs { u32_at(b, at + 12)? as usize } else { total + 1 };
        for c in first.max(1)..last.min(total + 1) {
            let mut offset = if wide { u64_at(b, chunks.body + 8 + (c - 1) * 8)? } else { u32_at(b, chunks.body + 8 + (c - 1) * 4)? as u64 };
            for _ in 0..per {
                let Some(s) = samples.get_mut(i) else { break };
                (s.offset, s.desc) = (offset, desc);
                offset += s.size as u64;
                i += 1;
            }
        }
    }
    if i < n {
        return Err(ODD.into());
    }

    // The edit list moves the whole track: an empty start, or the first moment left out.
    let mut shift = 0.0;
    if let Some(e) = within(b, atom, &[b"edts", b"elst"]) {
        let v1 = b.get(e.body) == Some(&1);
        for i in 0..count(e, 4)?.min(4) {
            let (len, from) = if v1 { (u64_at(b, e.body + 8 + i * 20)?, u64_at(b, e.body + 16 + i * 20)? as i64) } else { (u32_at(b, e.body + 8 + i * 12)? as u64, u32_at(b, e.body + 12 + i * 12)? as i32 as i64) };
            if from >= 0 {
                shift -= from as f64 / scale as f64;
                break;
            }
            shift += len as f64 / film.max(1) as f64;
        }
    }
    Ok(Some(Track { atom, id, video, scale, shift, has_cts: ctts.is_some(), has_sync: stss.is_some(), samples }))
}

/// Adds the samples of one "moof", which lies at `at` in the file. `defaults`: each track's "trex" values.
fn fragment(b: &[u8], at: u64, tracks: &mut [Track], defaults: &[(u32, [u32; 4])]) -> Res<()> {
    let root = *atoms(b, 0, b.len())?.first().ok_or(ODD)?;
    let mut after = at; // where the last piece of data ended
    for traf in atoms(b, root.body, root.end)?.into_iter().filter(|a| &a.kind == b"traf") {
        let h = child(b, traf, b"tfhd").ok_or(ODD)?;
        let (flags, id) = (u32_at(b, h.body)? & 0xff_ffff, u32_at(b, h.body + 4)?);
        let mut p = h.body + 8;
        let mut base = if flags & 0x2_0000 != 0 { at } else { after };
        if flags & 1 != 0 {
            base = u64_at(b, p)?;
            p += 8;
        }
        let mut own = defaults.iter().find(|d| d.0 == id).map(|d| d.1).unwrap_or([1, 0, 0, 0]);
        for (bit, v) in [2, 8, 0x10, 0x20].into_iter().zip(own.iter_mut()) {
            if flags & bit != 0 {
                *v = u32_at(b, p)?;
                p += 4;
            }
        }
        let [desc, dur, size, how] = own;
        let Some(t) = tracks.iter_mut().find(|t| t.id == id) else { continue };
        let mut dts = match child(b, traf, b"tfdt") {
            Some(d) if b.get(d.body) == Some(&1) => u64_at(b, d.body + 4)?,
            Some(d) => u32_at(b, d.body + 4)? as u64,
            None => t.samples.last().map_or(0, |s| s.dts + s.dur as u64),
        };
        let mut offset = base;
        for run in atoms(b, traf.body, traf.end)?.into_iter().filter(|a| &a.kind == b"trun") {
            let (flags, n) = (u32_at(b, run.body)? & 0xff_ffff, u32_at(b, run.body + 4)?);
            let mut p = run.body + 8;
            let mut next = |on: bool| -> Res<Option<u32>> {
                if !on {
                    return Ok(None);
                }
                p += 4;
                u32_at(b, p - 4).map(Some)
            };
            if let Some(o) = next(flags & 1 != 0)? {
                offset = base.checked_add_signed(o as i32 as i64).ok_or(ODD)?;
            }
            let first = next(flags & 4 != 0)?;
            if t.samples.len() + n as usize > 20_000_000 {
                return Err(ODD.into());
            }
            for i in 0..n {
                let dur = next(flags & 0x100 != 0)?.unwrap_or(dur);
                let size = next(flags & 0x200 != 0)?.unwrap_or(size);
                let how = next(flags & 0x400 != 0)?.unwrap_or(first.filter(|_| i == 0).unwrap_or(how));
                let cts = next(flags & 0x800 != 0)?.map_or(0, |c| c as i32 as i64);
                t.has_cts |= cts != 0;
                t.samples.push(Sample { offset, size, dts, dur, cts, sync: !t.video || how & 0x1_0000 == 0, desc });
                // An empty run (n without sizes or lengths) can't make the file read forever: n is limited above.
                offset += size as u64;
                dts += dur as u64;
            }
        }
        t.has_sync |= t.video;
        after = offset;
    }
    Ok(())
}

/// Runs of the same value, as (how many, value).
fn runs<T: PartialEq + Copy>(it: impl Iterator<Item = T>) -> Vec<(u32, T)> {
    let mut out: Vec<(u32, T)> = vec![];
    for x in it {
        match out.last_mut() {
            Some((n, y)) if *y == x => *n += 1,
            _ => out.push((1, x)),
        }
    }
    out
}

/// Samples that lie together in the new file: track, first sample, how many, offset in the new data.
struct Chunk {
    track: usize,
    first: usize,
    many: usize,
    at: u64,
}

/// Writes `from_ms..to_ms` of `src` to `dst`. Answers where the piece really starts, and its length.
pub fn cut(src: &Path, dst: &Path, from_ms: i64, to_ms: i64) -> Res<(i64, i64)> {
    let io = |e: std::io::Error| format!("Couldn't cut it: {e}");
    let mut f = File::open(src).map_err(io)?;
    let len = f.metadata().map_err(io)?.len();
    // The outer pieces, without reading the picture data.
    let (mut at, mut head, mut moov, mut moofs) = (0u64, vec![], None, vec![]);
    while at + 8 <= len {
        let mut h = [0u8; 16];
        f.seek(SeekFrom::Start(at)).map_err(io)?;
        f.read_exact(&mut h[..8]).map_err(io)?;
        let mut size = u32_at(&h, 0)? as u64;
        if size == 1 {
            f.read_exact(&mut h[8..]).map_err(io)?;
            size = u64_at(&h, 8)?;
        } else if size == 0 {
            size = len - at;
        }
        if size < 8 || size > len - at {
            return Err("This video isn't finished, or it is damaged.".into());
        }
        let kind: [u8; 4] = h[4..8].try_into().unwrap();
        if matches!(&kind, b"ftyp" | b"moov" | b"moof") {
            if size > 200 << 20 {
                return Err(ODD.into());
            }
            let mut b = vec![0; size as usize];
            f.seek(SeekFrom::Start(at)).map_err(io)?;
            f.read_exact(&mut b).map_err(io)?;
            match &kind {
                b"ftyp" => head = b,
                b"moov" => moov = Some(b),
                _ => moofs.push((at, b)),
            }
        }
        at += size;
    }
    let b = moov.ok_or("Only MP4 and MOV videos can be cut.")?;
    let root = atoms(&b, 0, b.len())?[0];
    let mvhd = child(&b, root, b"mvhd").ok_or(ODD)?;
    let (film, _) = clock(&b, mvhd)?;
    let mut tracks = vec![];
    for a in atoms(&b, root.body, root.end)?.into_iter().filter(|a| &a.kind == b"trak") {
        tracks.extend(track(&b, a, film, !moofs.is_empty())?);
    }
    if !moofs.is_empty() {
        let mut defaults = vec![];
        for x in child(&b, root, b"mvex").map_or(Ok(vec![]), |m| atoms(&b, m.body, m.end))?.into_iter().filter(|a| &a.kind == b"trex") {
            let v = |i: usize| u32_at(&b, x.body + 4 + i * 4);
            defaults.push((v(0)?, [v(1)?, v(2)?, v(3)?, v(4)?]));
        }
        for (at, m) in &moofs {
            fragment(m, *at, &mut tracks, &defaults)?;
        }
        tracks.retain(|t| !t.samples.is_empty());
    }
    let main = tracks.iter().position(|t| t.video).ok_or(ODD)?;

    // The last full picture at or before the start.
    let (from, to) = (from_ms as f64 / 1000.0, to_ms as f64 / 1000.0);
    let v = &tracks[main];
    let first = v.samples.iter().rposition(|s| s.sync && v.shown(s) <= from + 0.001).or_else(|| v.samples.iter().position(|s| s.sync)).ok_or(ODD)?;
    let begin = v.shown(&v.samples[first]);
    let mut keep: Vec<(usize, usize)> = tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let a = if i == main { first } else { t.samples.iter().position(|s| t.shown(s) + s.dur as f64 / t.scale as f64 > begin).unwrap_or(t.samples.len()) };
            let z = t.samples.iter().rposition(|s| t.shown(s) < to).map_or(a, |z| z + 1);
            (a, z.max(a))
        })
        .collect();
    if keep[main].1 <= first {
        return Err("Nothing is left between these two points.".into());
    }
    // Tracks with nothing in the piece are left out.
    let mut i = 0;
    tracks.retain(|_| { i += 1; keep[i - 1].1 > keep[i - 1].0 });
    keep.retain(|k| k.1 > k.0);

    // In the order they lie in the old file, so picture and sound stay side by side.
    let mut order: Vec<(u64, usize, usize)> = vec![];
    for (t, &(a, z)) in keep.iter().enumerate() {
        order.extend((a..z).map(|s| (tracks[t].samples[s].offset, t, s)));
    }
    order.sort_unstable();
    let (mut chunks, mut data): (Vec<Chunk>, u64) = (vec![], 0);
    for &(offset, t, s) in &order {
        let x = tracks[t].samples[s];
        if x.offset != offset || offset + x.size as u64 > len {
            return Err(ODD.into());
        }
        let joins = chunks.last().is_some_and(|c| c.track == t && c.first + c.many == s && { let p = tracks[t].samples[s - 1]; p.offset + p.size as u64 == offset && p.desc == x.desc });
        if joins { chunks.last_mut().unwrap().many += 1 } else { chunks.push(Chunk { track: t, first: s, many: 1, at: data }) }
        data += x.size as u64;
    }
    let long = tracks.iter().zip(&keep).map(|(t, &(a, z))| t.samples[a..z].iter().map(|s| t.shown(s) + s.dur as f64 / t.scale as f64).fold(0.0, f64::max)).fold(0.0, f64::max) - begin;

    // Its size doesn't depend on the offsets in it, so it is made twice: once to know where the data begins.
    let wide = data > 0xf000_0000;
    let make = |base: u64| -> Res<Vec<u8>> {
        let mut out = vec![];
        for a in atoms(&b, root.body, root.end)? {
            match &a.kind {
                b"trak" => {
                    if let Some(t) = tracks.iter().position(|t| t.atom.start == a.start) {
                        out.extend(new_track(&b, &tracks[t], keep[t], chunks.iter().filter(|c| c.track == t), base, wide, film, begin)?);
                    }
                }
                b"mvhd" => out.extend(with_length(&b, a, (long * film as f64).round() as u64, 0)),
                b"mvex" => {} // the new file has no fragments
                _ => out.extend_from_slice(&b[a.start..a.end]),
            }
        }
        Ok(pack(b"moov", &out))
    };
    let mdat = if wide { 16 } else { 8 };
    let base = (head.len() + make(0)?.len() + mdat) as u64;
    let moov = make(base)?;

    let mut out = BufWriter::with_capacity(1 << 20, File::create(dst).map_err(io)?);
    out.write_all(&head).and_then(|_| out.write_all(&moov)).map_err(io)?;
    if wide {
        out.write_all(&1u32.to_be_bytes()).and_then(|_| out.write_all(b"mdat")).and_then(|_| out.write_all(&(data + 16).to_be_bytes())).map_err(io)?;
    } else {
        out.write_all(&(data as u32 + 8).to_be_bytes()).and_then(|_| out.write_all(b"mdat")).map_err(io)?;
    }
    for c in &chunks {
        let s = &tracks[c.track].samples[c.first..c.first + c.many];
        let size: u64 = s.iter().map(|s| s.size as u64).sum();
        f.seek(SeekFrom::Start(s[0].offset)).map_err(io)?;
        if std::io::copy(&mut (&mut f).take(size), &mut out).map_err(io)? != size {
            return Err(ODD.into());
        }
    }
    out.flush().map_err(io)?;
    Ok(((begin * 1000.0).round() as i64, (long * 1000.0).round() as i64))
}

/// An "mvhd", "mdhd" (`skip` 0) or "tkhd" (`skip` 4: a track number and a gap come first) with another length.
fn with_length(b: &[u8], a: Atom, len: u64, skip: usize) -> Vec<u8> {
    let mut v = b[a.start..a.end].to_vec();
    let body = a.body - a.start;
    if v.get(body) == Some(&1) {
        let at = body + 24 + skip;
        if v.len() >= at + 8 {
            v[at..at + 8].copy_from_slice(&len.to_be_bytes());
        }
    } else {
        let at = body + 16 + skip;
        if v.len() >= at + 4 {
            v[at..at + 4].copy_from_slice(&u32::try_from(len).unwrap_or(u32::MAX).to_be_bytes());
        }
    }
    v
}

#[allow(clippy::too_many_arguments)]
fn new_track<'a>(b: &[u8], t: &Track, (from, to): (usize, usize), chunks: impl Iterator<Item = &'a Chunk>, base: u64, wide: bool, film: u32, begin: f64) -> Res<Vec<u8>> {
    let s = &t.samples[from..to];
    let own: u64 = s.iter().map(|s| s.dur as u64).sum();
    let film_len = (own as f64 / t.scale as f64 * film as f64).round() as u64;

    let list = |kind: &[u8; 4], rows: Vec<Vec<u32>>| {
        let mut v = vec![0; 4];
        put(&mut v, rows.len() as u32);
        rows.iter().flatten().for_each(|x| put(&mut v, *x));
        pack(kind, &v)
    };
    let mut tables = vec![];
    tables.extend(list(b"stts", runs(s.iter().map(|s| s.dur)).into_iter().map(|(n, d)| vec![n, d]).collect()));
    if t.has_cts {
        let mut c = list(b"ctts", runs(s.iter().map(|s| s.cts)).into_iter().map(|(n, d)| vec![n, d as i32 as u32]).collect());
        c[8] = u8::from(s.iter().any(|s| s.cts < 0)); // the version that allows negative ones
        tables.extend(c);
    }
    if t.has_sync {
        tables.extend(list(b"stss", s.iter().enumerate().filter(|(_, s)| s.sync).map(|(i, _)| vec![i as u32 + 1]).collect()));
    }
    let mut sizes = vec![0; 8];
    put(&mut sizes, s.len() as u32);
    s.iter().for_each(|s| put(&mut sizes, s.size));
    tables.extend(pack(b"stsz", &sizes));
    let (mut per, mut places) = (vec![], vec![0; 4]);
    let mine: Vec<&Chunk> = chunks.collect();
    put(&mut places, mine.len() as u32);
    for (i, c) in mine.iter().enumerate() {
        let row = [c.many as u32, t.samples[c.first].desc];
        if per.last().is_none_or(|p: &Vec<u32>| p[1..] != row) {
            per.push(vec![i as u32 + 1, row[0], row[1]]);
        }
        if wide { places.extend_from_slice(&(base + c.at).to_be_bytes()) } else { put(&mut places, u32::try_from(base + c.at).map_err(|_| ODD)?) }
    }
    tables.extend(list(b"stsc", per));
    tables.extend(pack(if wide { b"co64" } else { b"stco" }, &places));

    // What the first sample shows is where the piece begins, on every track.
    let skip = ((begin - t.shift) * t.scale as f64).round() as i64 - s[0].dts as i64;
    let mut edit = vec![0; 4];
    let late = (-skip).max(0) as f64 / t.scale as f64;
    put(&mut edit, if late > 0.0 { 2 } else { 1 });
    if late > 0.0 {
        put(&mut edit, (late * film as f64).round() as u32);
        put(&mut edit, u32::MAX);
        put(&mut edit, 0x0001_0000);
    }
    put(&mut edit, film_len.min(u32::MAX as u64) as u32);
    put(&mut edit, skip.max(0) as u32);
    put(&mut edit, 0x0001_0000);

    fn rebuild(b: &[u8], a: Atom, f: &dyn Fn(Atom) -> Option<Vec<u8>>) -> Res<Vec<u8>> {
        let mut v = vec![];
        for x in atoms(b, a.body, a.end)? {
            match f(x) {
                Some(new) => v.extend(new),
                None => v.extend_from_slice(&b[x.start..x.end]),
            }
        }
        Ok(pack(&a.kind, &v))
    }
    let stbl = |a: Atom| {
        // Only the description of the format is kept; the rest is about the old samples.
        let d = child(b, a, b"stsd")?;
        Some(pack(b"stbl", &[&b[d.start..d.end], &tables].concat()))
    };
    let minf = |a: Atom| rebuild(b, a, &|x| if &x.kind == b"stbl" { stbl(x) } else { None }).ok();
    let mdia = |a: Atom| {
        rebuild(b, a, &|x| match &x.kind {
            b"mdhd" => Some(with_length(b, x, own, 0)),
            b"minf" => minf(x),
            _ => None,
        })
        .ok()
    };
    rebuild(b, t.atom, &|x| match &x.kind {
        b"tkhd" => Some([with_length(b, x, film_len, 4), pack(b"edts", &pack(b"elst", &edit))].concat()),
        b"edts" => Some(vec![]),
        b"mdia" => mdia(x),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragments_become_an_ordinary_video() {
        let d = std::env::temp_dir().join(format!("scdash-mp4-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b, x, y) = (d.join("a.mp4"), d.join("b.mp4"), d.join("x.mp4"), d.join("y.mp4"));
        std::fs::write(&a, include_bytes!("../testdata/small.mp4")).unwrap();
        std::fs::write(&b, include_bytes!("../testdata/pieces.mp4")).unwrap();
        let (whole, same) = (cut(&a, &x, 0, 60_000).unwrap(), cut(&b, &y, 0, 60_000).unwrap());
        // Without an edit list the second one begins two pictures later.
        assert_eq!((whole.0, same.0), (0, 67));
        assert!((whole.1 - same.1).abs() < 100 && (crate::clips::duration_ms(&y).unwrap() - 3_000).abs() < 100);
        let (one, two) = (cut(&a, &x, 1_200, 2_000).unwrap(), cut(&b, &y, 1_200, 2_000).unwrap());
        assert!(one.0 == 1_000 && two.0 == 1_067 && (one.1 - two.1).abs() < 100, "{one:?} {two:?}");
        // Damaged files are refused, never a crash.
        let whole = include_bytes!("../testdata/pieces.mp4");
        for i in (0..whole.len()).step_by(37) {
            let mut bad = whole.to_vec();
            bad[i] ^= 0x7f;
            std::fs::write(&b, &bad).unwrap();
            let _ = cut(&b, &y, 0, 60_000);
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
