//! Kills the player calls out. The game doesn't tell apps about kills, so while a contract is tracked
//! or a squad session is open, the app listens for the player's own words ("splash one") and counts them. Anything else it hears is dropped without a
//! word. A key counts too. Off until the player switches it on; the sound is looked at on this PC and never kept.

use std::collections::{HashMap, VecDeque};

use serde_json::{json, Value};

/// What counts until the player makes their own list.
pub const STANDARD: &[&str] = &["splash one", "target down", "enemy down", "scratch one", "good kill", "got him"];
pub const MAX_WORDS: usize = 20;
/// Also understood while listening: keep the last minute (server.rs).
const SAVE: &[&str] = &["save clip", "save the clip", "save that clip", "save this clip", "clip that", "clip it"];
/// How the recogniser writes some of them.
const ALSO: &[(&str, &[&str])] = &[("got him", &["got em", "gottem", "god him", "gods him"]), ("splash one", &["flash one", "splash won"]), ("save clip", &["safe clip", "save clips"]), ("clip that", &["click that"])];
/// "Save clip" means the last fight only for so long after a kill.
const SAVE_MS: i64 = 5 * 60_000;
/// A line of the copilot's own that was playing this close to the words may be what the microphone heard.
const ECHO_MS: i64 = 400;

/// Lower case, no signs, "1" as "one".
fn plain(said: &str) -> String {
    let t: String = said.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '\u{2019}')).map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    t.split_whitespace().map(|w| if w == "1" { "one" } else { w }).collect::<Vec<_>>().join(" ")
}

/// Whether `phrase` was said in these words, and not to say that it didn't happen.
fn says(text: &str, phrase: &str) -> bool {
    const NOT: &[&str] = &["not", "no", "never", "didnt", "dont", "almost", "nearly", "havent", "hasnt", "isnt", "wasnt", "cant", "couldnt", "if", "until", "need", "want"];
    let phrase = plain(phrase);
    let (t, p): (Vec<&str>, Vec<&str>) = (text.split(' ').collect(), phrase.split(' ').collect());
    if phrase.is_empty() || t.len() < p.len() {
        return false;
    }
    let ways: Vec<&str> = ALSO.iter().filter(|(a, _)| *a == phrase).flat_map(|(_, v)| v.iter().copied()).chain([phrase.as_str()]).collect();
    // A long phrase may be written a little differently ("target done"); a short one has to be right.
    let near = phrase.len() >= 10;
    t.windows(p.len()).enumerate().any(|(i, w)| {
        let w = w.join(" ");
        let same = ways.contains(&w.as_str()) || (near && crate::listen::apart(&w, &phrase) <= 0.2);
        same && !t[i.saturating_sub(3)..i].iter().any(|x| NOT.contains(x))
    }) || (p.len() > 1 && ways.iter().any(|w| !w.contains(' ') && t.contains(w)))
}

/// The player's phrase in what was said, if there is one.
pub fn called<'a>(said: &str, words: &'a [String]) -> Option<&'a str> {
    let t = plain(said);
    words.iter().map(String::as_str).find(|w| says(&t, w))
}

/// "I got a kill", "got two kills": how many the player says they got. Understood whatever is on their list.
fn told(text: &str) -> u32 {
    const GOT: &[&str] = &["got", "scored", "have", "made", "thats", "get"];
    const NOT: &[&str] = &["he", "she", "they", "you", "who", "we", "not", "no", "never", "didnt", "dont", "almost", "nearly", "havent", "if", "until", "need", "want", "to", "can", "cant", "could", "couldnt", "will", "gotta"];
    const LEFT: &[&str] = &["left", "more", "to", "assist", "assists", "shot", "count"];
    let n = |w: &str| match w {
        "a" | "one" | "another" | "my" | "the" => 1,
        "two" | "2" => 2,
        "three" | "3" => 3,
        "four" | "4" => 4,
        "five" | "5" => 5,
        _ => 0,
    };
    let t: Vec<&str> = text.split(' ').collect();
    for (i, w) in t.iter().enumerate() {
        if !matches!(*w, "kill" | "kills") || t.get(i + 1).is_some_and(|x| LEFT.contains(x)) {
            continue;
        }
        // "got a kill", "got kills", "got another good kill".
        let Some(g) = (i.saturating_sub(3)..i).rev().find(|j| GOT.contains(&t[*j])) else { continue };
        if t[g.saturating_sub(3)..i].iter().any(|x| NOT.contains(x)) {
            continue;
        }
        return t[g + 1..i].iter().map(|x| n(x)).max().filter(|n| *n > 0).unwrap_or(1);
    }
    0
}

/// How many kills these words count for.
pub fn counted(said: &str, words: &[String]) -> u32 {
    told(&plain(said)).max(u32::from(called(said, words).is_some()))
}

pub fn wants_clip(said: &str) -> bool {
    let t = plain(said);
    SAVE.iter().any(|w| says(&t, w))
}

/// The player's list as it may be saved: no doubles, nothing too short to tell from noise.
pub fn cleaned(words: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for w in words {
        let w = plain(w);
        if w.is_empty() || out.contains(&w) {
            continue;
        }
        if w.chars().filter(|c| *c != ' ').count() < 4 {
            return Err(format!("\u{201c}{w}\u{201d} is too short: noise would sound like it. Use at least four letters."));
        }
        if w.len() > 40 || w.split(' ').count() > 5 {
            return Err("Keep it to five words at most.".into());
        }
        if wants_clip(&w) {
            return Err(format!("\u{201c}{w}\u{201d} already saves a clip."));
        }
        out.push(w);
    }
    if out.len() > MAX_WORDS {
        return Err(format!("{MAX_WORDS} at most."));
    }
    Ok(out)
}

/// What came of something the microphone heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Heard {
    Nothing,
    /// `n` kills: how many in a row with these, and how many since the app started.
    Kill { n: u32, row: u32, total: u32 },
    Clip,
}

#[derive(Default)]
pub struct Kills {
    /// The tracked contract, and its title.
    contract: Option<(String, String)>,
    per: HashMap<String, u32>,
    total: u32,
    row: u32,
    best: u32,
    last: Option<i64>,
    /// The last one was told aloud, and not with a key.
    aloud: bool,
    /// What the app itself plays, while it does: from, to, words.
    own: VecDeque<(i64, i64, String)>,
    /// The open microphone: "off", "on" or "error", and why.
    mic: (&'static str, String),
    /// The last words heard: only for the Squad page, and gone with the next ones.
    said: Option<(i64, String, bool)>,
    /// When each kill was, by the clock on the wall, and how many in a row: for finding them in the player's videos.
    log: VecDeque<(i64, u32)>,
    path: Option<std::path::PathBuf>,
}

const LOG: usize = 1_000;

impl Kills {
    pub fn load(path: Option<std::path::PathBuf>) -> Self {
        let log = path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { log, path, ..Self::default() }
    }

    fn store(&self) {
        if let Some(p) = &self.path {
            let _ = std::fs::write(p, serde_json::to_vec(&self.log).unwrap_or_default());
        }
    }

    /// Writes down when the kill was.
    pub fn note(&mut self, wall: i64, row: u32) {
        self.log.push_back((wall, row));
        if self.log.len() > LOG {
            self.log.pop_front();
        }
        self.store();
    }

    /// The kills between two moments by the clock on the wall.
    pub fn between(&self, from: i64, to: i64) -> Vec<(i64, u32)> {
        self.log.iter().filter(|k| (from..=to).contains(&k.0)).copied().collect()
    }

    /// Every frame: which contract is tracked. True when that changed.
    pub fn absorb(&mut self, f: &Value) -> bool {
        let before = self.contract.clone();
        match f.pointer("/actor/state/tracked_contract") {
            None | Some(Value::Null) => self.contract = None,
            // The details come once for each change; the frames in between leave them out.
            Some(c) => {
                if let Some(d) = c.get("details") {
                    let s = |k: &str| d[k].as_str().unwrap_or("");
                    self.contract = Some((format!("{}|{}", s("contract_id"), s("title")), s("title").to_owned()));
                } else if self.contract.is_none() {
                    self.contract = Some(Default::default());
                }
            }
        }
        self.contract != before
    }

    pub fn listening(&self) -> bool {
        self.mic.0 == "on"
    }

    pub fn on_contract(&self) -> bool {
        self.contract.is_some()
    }

    fn key(&self) -> String {
        self.contract.as_ref().map(|c| c.0.clone()).unwrap_or_default()
    }

    /// A sentence that isn't the player's plays now: the copilot's, the station's or a call's.
    pub fn speaking(&mut self, sentence: &str, now: i64, ms: i64) {
        self.own.push_back((now, now + ms, plain(sentence)));
        if self.own.len() > 6 {
            self.own.pop_front();
        }
    }

    /// Words from the microphone, said between `from` and `now`.
    pub fn hear(&mut self, said: &str, words: &[String], from: i64, now: i64, gap_ms: i64, chain_ms: i64) -> Heard {
        let (hit, n) = (called(said, words), counted(said, words));
        let echo = |p: &str| self.own.iter().any(|(a, b, t)| *a <= now + ECHO_MS && *b >= from - ECHO_MS && says(t, p));
        let r = match hit {
            Some(p) if echo(p) => Heard::Nothing,
            None if n > 0 && self.own.iter().any(|(a, b, t)| *a <= now + ECHO_MS && *b >= from - ECHO_MS && told(t) > 0) => Heard::Nothing,
            _ if n > 0 && self.last.is_some_and(|t| now - t < gap_ms) => Heard::Nothing,
            _ if n > 0 => {
                let mut r = Heard::Nothing;
                for _ in 0..n {
                    r = self.add(now, chain_ms);
                }
                self.aloud = true;
                if let Heard::Kill { n: k, .. } = &mut r {
                    *k = n;
                }
                r
            }
            None if wants_clip(said) && !SAVE.iter().any(|p| echo(p)) && self.last.is_some_and(|t| now - t < SAVE_MS) => Heard::Clip,
            _ => Heard::Nothing,
        };
        self.said = Some((now, said.trim().chars().take(120).collect(), r != Heard::Nothing));
        r
    }

    /// A key was pressed for a kill. Not counted again if the player has just said it.
    pub fn pressed(&mut self, now: i64, gap_ms: i64, chain_ms: i64) -> Heard {
        if std::mem::take(&mut self.aloud) && self.last.is_some_and(|t| now - t < gap_ms) {
            return Heard::Nothing;
        }
        self.add(now, chain_ms)
    }

    /// One more, also from the button.
    pub fn add(&mut self, now: i64, chain_ms: i64) -> Heard {
        self.row = if self.last.is_some_and(|t| now - t <= chain_ms) { self.row + 1 } else { 1 };
        self.best = self.best.max(self.row);
        self.last = Some(now);
        self.aloud = false;
        self.total += 1;
        *self.per.entry(self.key()).or_default() += 1;
        Heard::Kill { n: 1, row: self.row, total: self.total }
    }

    /// The last one wasn't one. False: there is none to take back.
    pub fn undo(&mut self) -> bool {
        let key = self.key();
        let Some(n) = self.per.get_mut(&key).filter(|n| **n > 0) else { return false };
        *n -= 1;
        self.total = self.total.saturating_sub(1);
        self.row = self.row.saturating_sub(1);
        self.log.pop_back();
        self.store();
        true
    }

    /// Dying ends the row.
    pub fn died(&mut self) {
        self.row = 0;
        self.last = None;
    }

    /// True when it changed.
    pub fn set_mic(&mut self, state: &'static str, why: &str) -> bool {
        let new = (state, why.to_owned());
        let changed = self.mic != new;
        self.mic = new;
        changed
    }

    pub fn view(&self, show_words: bool) -> Value {
        json!({
            "mic": if self.mic.0.is_empty() { "off" } else { self.mic.0 }, "why": self.mic.1,
            "contract": self.contract.as_ref().map(|c| c.1.as_str()), "here": self.per.get(&self.key()).copied().unwrap_or(0),
            "total": self.total, "row": self.row, "best": self.best,
            "said": self.said.as_ref().filter(|_| show_words).map(|s| json!({ "text": s.1, "counted": s.2 })),
        })
    }
}

// ---------------------------------------------------------------- finding speech in an open microphone

/// Cuts what an open microphone sends into stretches of speech. Steady noise (fans, engines from the speakers)
/// raises the bar by itself.
pub struct Ear {
    win: usize,
    rest: Vec<f32>,
    /// Loudness of the last ten seconds, one for each 20 ms.
    levels: VecDeque<f32>,
    before: VecDeque<Vec<f32>>,
    speech: Vec<f32>,
    loud: usize,
    quiet: usize,
    floor: f32,
    seen: usize,
}

const WINDOWS_S: usize = 50;
/// Half a second of quiet ends it; a clap or a click is shorter than SHORTEST windows.
const PAUSE: usize = 25;
const SHORTEST: usize = 8;
const LEAD: usize = 15;
/// Longer than any call: cut there, so that somebody talking on and on is still looked at in parts.
const LONGEST_S: usize = 7;

impl Ear {
    pub fn new(rate: u32) -> Self {
        Self { win: (rate as usize / WINDOWS_S).max(1), rest: Vec::new(), levels: VecDeque::new(), before: VecDeque::new(), speech: Vec::new(), loud: 0, quiet: 0, floor: 0.003, seen: 0 }
    }

    /// Takes sound (one channel) and hands on every stretch of speech that is complete.
    pub fn feed(&mut self, sound: &[f32], mut then: impl FnMut(Vec<f32>)) {
        self.rest.extend_from_slice(sound);
        let all = std::mem::take(&mut self.rest);
        let mut parts = all.chunks_exact(self.win);
        for w in &mut parts {
            if let Some(s) = self.window(w) {
                then(s);
            }
        }
        self.rest = parts.remainder().to_vec();
    }

    fn window(&mut self, w: &[f32]) -> Option<Vec<f32>> {
        let level = (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt();
        self.levels.push_back(level);
        if self.levels.len() > WINDOWS_S * 10 {
            self.levels.pop_front();
        }
        // The quietest tenth, looked up twice a second.
        self.seen += 1;
        if self.seen % PAUSE == 0 {
            let mut l: Vec<f32> = self.levels.iter().copied().collect();
            let n = l.len() / 10;
            self.floor = *l.select_nth_unstable_by(n, f32::total_cmp).1;
        }
        // The first half second only shows how loud the room is.
        let loud = self.seen >= PAUSE && level > (self.floor * 3.0).max(0.01);
        if self.speech.is_empty() {
            self.before.push_back(w.to_vec());
            if self.before.len() > LEAD {
                self.before.pop_front();
            }
            if loud {
                self.speech = self.before.drain(..).flatten().collect();
                (self.loud, self.quiet) = (1, 0);
            }
            return None;
        }
        self.speech.extend_from_slice(w);
        if loud {
            self.loud += 1;
            self.quiet = 0;
        } else {
            self.quiet += 1;
        }
        let long = self.speech.len() >= self.win * WINDOWS_S * LONGEST_S;
        if self.quiet < PAUSE && !long {
            return None;
        }
        let s = std::mem::take(&mut self.speech);
        (std::mem::take(&mut self.loud) >= SHORTEST).then_some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standard() -> Vec<String> {
        STANDARD.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn hears_the_words_and_nothing_else() {
        let w = standard();
        for yes in ["Splash one!", "splash 1", "Yeah, got him!", "Got 'em.", "Target done.", "Okay enemy down, two left", "Flash one.", "SCRATCH ONE"] {
            assert!(called(yes, &w).is_some(), "{yes}");
        }
        for (n, t) in [(1, "I got a kill!"), (1, "Got kill."), (1, "I got another good kill"), (2, "I got two kills"), (3, "Yeah I've got 3 kills."), (1, "splash one"), (0, "He got a kill"), (0, "I didn't get a kill"), (0, "We got two kills left"), (0, "I got two kills left"), (0, "You got two kills"), (0, "got to kill him"), (0, "I need to get a kill"), (0, "kill")] {
            assert_eq!(counted(t, &w), n, "{t}");
        }
        for no in ["", "You", "Thank you.", "I didn't get him", "Not a good kill", "almost got him", "Target is down there", "I need one good kill", "kill", "gear down", "he got hit", "splash two of them", "Is the enemy downtown?"] {
            assert_eq!(called(no, &w), None, "{no}");
        }
        assert!(wants_clip("Save clip.") && wants_clip("oh, clip that!") && !wants_clip("don't clip that") && !wants_clip("save the last one"));
    }

    #[test]
    fn counts_once_for_each_contract() {
        let (mut k, w) = (Kills::default(), standard());
        let f = |id: &str| json!({ "actor": { "state": { "tracked_contract": { "details": { "contract_id": id, "title": id } } } } });
        assert!(k.absorb(&f("a")) && k.on_contract());
        assert!(!k.absorb(&json!({ "actor": { "state": { "tracked_contract": { "revision": 1 } } } })), "frames without details keep it");
        let say = |k: &mut Kills, t: &str, now: i64| k.hear(t, &w, now - 1000, now, 3_000, 90_000);
        assert_eq!(say(&mut k, "splash one", 10_000), Heard::Kill { n: 1, row: 1, total: 1 });
        assert_eq!(say(&mut k, "splash one", 11_000), Heard::Nothing, "said twice for one kill");
        assert_eq!(say(&mut k, "what a mess", 14_000), Heard::Nothing);
        assert_eq!(say(&mut k, "got him", 60_000), Heard::Kill { n: 1, row: 2, total: 2 });
        assert_eq!(say(&mut k, "clip that", 62_000), Heard::Clip);
        assert_eq!(say(&mut k, "clip that", 600_000), Heard::Nothing, "long after the last kill");
        k.speaking("Splash one! 3 of 5.", 700_000, 2_000);
        assert_eq!(say(&mut k, "Splash one three of five", 702_100), Heard::Nothing, "the copilot's own voice from the speakers");
        assert_eq!(say(&mut k, "target down", 702_200), Heard::Kill { n: 1, row: 1, total: 3 });
        k.absorb(&f("b"));
        assert_eq!(k.view(true)["here"], 0);
        assert!(!k.undo());
        k.absorb(&f("a"));
        assert_eq!(k.view(true)["here"], 3);
        assert!(k.undo());
        assert_eq!((k.view(false)["here"].as_u64(), k.view(false)["said"].is_null()), (Some(2), true));
        assert_eq!(say(&mut k, "I got two kills", 900_000), Heard::Kill { n: 2, row: 2, total: 4 });
        assert_eq!(k.pressed(901_000, 3_000, 90_000), Heard::Nothing, "said and pressed for one kill");
        assert!(matches!(k.pressed(902_000, 3_000, 90_000), Heard::Kill { row: 3, .. }) && matches!(k.pressed(902_500, 3_000, 90_000), Heard::Kill { row: 4, .. }), "two presses are two");
        assert_eq!(say(&mut k, "splash one", 903_000), Heard::Nothing, "pressed and said for one kill");
        (k.note(1_000, 1), k.note(5_000, 2));
        assert_eq!(k.between(2_000, 6_000), [(5_000, 2)]);
        k.absorb(&json!({ "actor": { "state": {} } }));
        assert!(!k.on_contract());
    }

    #[test]
    fn the_players_list_is_checked() {
        let l = |w: &[&str]| cleaned(&w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert_eq!(l(&[" Boom, baby! ", "boom baby", ""]).unwrap(), ["boom baby"]);
        assert!(l(&["pow"]).is_err() && l(&["clip that"]).is_err() && l(&["one two three four five six"]).is_err());
    }

    #[test]
    fn cuts_speech_out_of_noise() {
        let rate = 48_000;
        let noise = |n: usize, k: f32| -> Vec<f32> { (0..n).scan(1u32, |x, _| { *x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); Some(((*x >> 16) as f32 / 32_768.0 - 1.0) * k) }).collect() };
        let mut sound = noise(rate * 4, 0.03);
        for at in [rate, rate * 5 / 2] {
            for (i, s) in sound[at..at + rate / 2].iter_mut().enumerate() {
                *s += (i as f32 * 0.03).sin() * 0.3;
            }
        }
        sound[200..700].fill(0.9);
        let (mut ear, mut found) = (Ear::new(rate as u32), Vec::new());
        for part in sound.chunks(4_801) {
            ear.feed(part, |s| found.push(s.len()));
        }
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|n| (rate / 2..rate * 3 / 2).contains(n)), "{found:?}");
    }

    /// Made-up voices calling kills and chatting, in growing noise, through the whole path.
    /// SCDASH_ORT=… SCDASH_MOONSHINE=dir SCDASH_KOKORO=dir cargo test --release -p scdash-core -- --ignored made_up_voices --nocapture
    #[test]
    #[ignore]
    fn made_up_voices() {
        use std::path::{Path, PathBuf};
        let var = |k: &str| PathBuf::from(std::env::var(k).unwrap());
        let (ort, stt, tts) = (var("SCDASH_ORT"), var("SCDASH_MOONSHINE"), var("SCDASH_KOKORO"));
        let mut voice = scdash_tts::Kokoro::load(Path::new(&ort), &tts.join("kokoro-v1.0.int8.onnx"), &tts.join("voices-v1.0.bin")).unwrap();
        let ear = crate::listen::Listen::new(stt);
        let words = standard();
        const CHAT: &[&str] = &["He is right behind me, break left.", "I need more ammo for this ship.", "Where is the next target?", "They got my shields down.", "Wait, I will be there in one minute.", "Can you help me with this one?", "That was close.", "Let's go to the station."];
        let voices = ["am_michael", "bm_george", "af_heart", "am_adam"];
        let (mut hit, mut all, mut wrong, mut ms) = (0, 0, 0, 0);
        for (vi, v) in voices.iter().enumerate() {
            for (level, k) in [("quiet", 0.0f32), ("noisy", 0.02)] {
                for (t, kill) in STANDARD.iter().chain(&["clip that", "save clip"]).map(|t| (*t, true)).chain(CHAT.iter().skip(vi % 2).step_by(2).map(|t| (*t, false))) {
                    let speech = voice.synth(&format!("{t}!"), v, 1.1).unwrap();
                    let gap = vec![0.0; 18_000];
                    let mut x = 7u32;
                    let mut low = 0.0f32;
                    let sound: Vec<f32> = gap.iter().chain(&speech).chain(&gap).map(|s| { x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); low = low * 0.9 + ((x >> 16) as f32 / 32_768.0 - 1.0) * 0.3; s * 0.6 + low * k }).collect();
                    let (mut e, mut parts) = (Ear::new(24_000), Vec::new());
                    e.feed(&sound, |s| parts.push(s));
                    let at = std::time::Instant::now();
                    let said: Vec<String> = parts.iter().filter_map(|s| ear.words(&crate::listen::to_16k(s, 24_000, 1)).unwrap()).collect();
                    ms += at.elapsed().as_millis();
                    let got = said.iter().any(|s| called(s, &words).is_some() || wants_clip(s));
                    all += usize::from(kill);
                    hit += usize::from(kill && got);
                    wrong += usize::from(!kill && got);
                    if kill != got {
                        eprintln!("{v} {level} {t:?} -> {said:?}");
                    }
                }
            }
        }
        eprintln!("{hit} of {all} heard, {wrong} wrong, {} ms each", ms / 100);
        assert!(wrong == 0 && hit * 10 >= all * 8);
    }
}
