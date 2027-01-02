//! Roleplay scenes: what the player's character says in a situation, and the game's emote that goes with it.
//! The player builds them: sets of scenes, one set for each character.
//!
//! A scene happens only when the player says its words after push-to-talk, presses its key, or clicks it: then the
//! line is spoken and one emote is sent to the game, one press for one action (SDK licence §4). What somebody
//! else says ("Attention!") or what happens in the game only *offers* the scene on a card. Nothing here ever
//! turns an offer into an emote; server/scenes.rs does that after the player's yes.

use rand::seq::IndexedRandom;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{copilot::normalize, radio::tidy};

const READY: &str = include_str!("scenes_ready.txt");
pub const MAX_LINE: usize = 160;
const MAX_LINES: usize = 12;
const MAX_WORDS: usize = 8;
const MAX_SCENES: usize = 40;
const MAX_CAST: usize = 20;
/// The same scene isn't offered again right after the player saw it.
const AGAIN_MS: i64 = 15_000;
/// More than this on one card is no quick choice any more.
const OFFERED: usize = 3;
/// What others say in a longer speech isn't meant as a command.
const SPEECH: usize = 16;

/// The emotes the game is known to have, with what they look like: for the list before the game is connected, and
/// for the AI. Which ones there are is decided by the game's own list.
pub const EMOTES: &[(&str, &str)] = &[
    ("agree", "thumbs up, yes"), ("angry", "shaking a fist"), ("atease", "standing at ease"), ("attention", "standing at attention"),
    ("blah", "making fun of somebody who talks too much"), ("bored", "looking around bored"), ("bow", "a bow"), ("burp", "a burp"),
    ("cheer", "arms in the air, cheering"), ("chicken", "calling somebody a coward"), ("clap", "applause"), ("come", "waving somebody over"),
    ("cry", "crying"), ("dance", "dancing"), ("disagree", "no, shaking the head"), ("failure", "kicking the ground, disappointed"),
    ("flex", "showing muscles"), ("flirt", "blowing a kiss"), ("gasp", "shocked, hand to the face"), ("gloat", "proud and smug"),
    ("greet", "waving hello"), ("laugh", "laughing"), ("point", "pointing at something"), ("rude", "a rude gesture"),
    ("salute", "a military salute"), ("sit", "sitting down"), ("sleep", "sleepy"), ("smell", "something smells bad"),
    ("threaten", "a threat"), ("wait", "hand up: wait, stop"), ("wave", "waving"), ("whistle", "whistling"),
];

/// What in the game can bring up a scene. The ids are those of the roleplay cards (roleplay.rs).
pub const MOMENTS: &[(&str, &str)] = &[
    ("done", "A contract is complete"), ("down", "You go down"), ("back", "You are back after dying"), ("hurt", "You are badly hurt"),
    ("oxygen_low", "Your oxygen runs low"), ("landed", "You landed"), ("takeoff", "You took off"), ("arrived", "You arrive from quantum travel"),
    ("fire", "Your ship is under fire"),
];

/// "emote_agree" and "pl_emote_cs_stop" -> "agree" and "cs_stop".
pub fn short(action: &str) -> Option<&str> {
    action.find("emote_").map(|i| &action[i + 6..]).filter(|s| !s.is_empty())
}

pub fn named(emote: &str) -> String {
    if emote == "atease" {
        return "At ease".into();
    }
    let t = emote.replace('_', " ");
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub id: u32,
    pub name: String,
    /// What the player says to do it.
    pub say: Vec<String>,
    pub key: String,
    /// What others say that brings up its card.
    pub calls: Vec<String>,
    /// What in the game brings up its card, one of MOMENTS, or "".
    pub moment: String,
    /// One of these is spoken. None: only the emote.
    pub lines: Vec<String>,
    /// The short name, "" for none.
    pub emote: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Character {
    pub id: u32,
    pub name: String,
    /// Who they are, in the player's words: how the AI writes for them.
    pub about: String,
    pub scenes: Vec<Scene>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Set {
    pub on: bool,
    /// Others' words and the game may bring up cards.
    pub offer: bool,
    /// Also while the player sits in a ship.
    pub ship: bool,
    /// Squadmates' voice messages are understood on this PC, for their words.
    pub voices: bool,
    pub now: u32,
    pub cast: Vec<Character>,
    /// A commander's orders bring up a card, also while the scenes are off.
    pub follow: bool,
    /// What the player orders when they lead the squad.
    pub orders: Vec<Order>,
}

/// An order on foot: the commander's words, and what they ask of the squad.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Order {
    pub id: u32,
    pub name: String,
    pub line: String,
    /// The emote that the squad is asked for.
    pub emote: String,
    /// What the commander does with it themselves.
    pub own: String,
    pub key: String,
}

const MAX_ORDERS: usize = 24;
/// Name, words, the squad's emote, the commander's own.
const ORDERS: &[(&str, &str, &str, &str)] = &[
    ("Attention", "Attention!", "attention", ""),
    ("At ease", "At ease.", "atease", ""),
    ("Salute", "Present arms!", "salute", "salute"),
    ("Hold", "Hold position.", "wait", "wait"),
    ("Follow me", "On me. Move.", "agree", "come"),
    ("Move out", "Move out.", "agree", "point"),
    ("Is that clear", "Is that clear?", "agree", ""),
    ("Well done", "Good work, everybody.", "cheer", "clap"),
    ("Dismissed", "Squad dismissed.", "salute", "salute"),
];

fn orders() -> Vec<Order> {
    ORDERS.iter().enumerate().map(|(i, o)| Order { id: i as u32 + 1, name: o.0.into(), line: o.1.into(), emote: o.2.into(), own: o.3.into(), key: String::new() }).collect()
}

fn is_emote(e: &str) -> bool {
    e.len() <= 40 && e.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

impl Default for Set {
    fn default() -> Self {
        Self { on: false, offer: true, ship: false, voices: true, now: 1, cast: ready(), follow: true, orders: orders() }
    }
}

/// The five characters of the roleplay cards, each with the ready-made scenes.
pub fn ready() -> Vec<Character> {
    [('S', 0), ('M', 1), ('R', 2), ('H', 3), ('E', 4)]
        .into_iter()
        .enumerate()
        .map(|(i, (who, n))| {
            let c = crate::roleplay::CHARACTERS[n];
            Character { id: i as u32 + 1, name: c.1.into(), about: c.2.into(), scenes: scenes_of(who) }
        })
        .collect()
}

fn scenes_of(who: char) -> Vec<Scene> {
    let mut out: Vec<Scene> = Vec::new();
    let list = |t: &str| t.split(';').map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    for l in READY.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some(head) = l.strip_prefix('@') {
            let f: Vec<&str> = head.split('|').map(str::trim).collect();
            out.push(Scene { id: out.len() as u32 + 1, name: f[1].into(), emote: list(f[2]).remove(0), say: list(f[3]), calls: list(f[4]), moment: f[5].into(), ..Default::default() });
        } else if let Some(t) = l.strip_prefix(who).and_then(|t| t.strip_prefix(' ')) {
            out.last_mut().unwrap().lines.push(t.into());
        }
    }
    out
}

/// Other emotes that fit as well, if the game doesn't have this one.
fn instead(emote: &str) -> Vec<String> {
    READY.lines().filter_map(|l| l.strip_prefix('@')?.split('|').nth(2)).map(|e| e.split(';').map(|e| e.trim().to_owned()).collect::<Vec<_>>()).find(|e| e[0] == emote).unwrap_or_else(|| vec![emote.to_owned()])
}

/// The game's action for an emote, from the list it gives. None: it doesn't have it.
pub fn action(emote: &str, offered: &[String]) -> Option<String> {
    instead(emote).iter().find_map(|e| offered.iter().find(|a| short(a) == Some(e)).cloned())
}

fn phrases(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in list.iter().map(|p| normalize(&tidy(p, 40))).filter(|p| p.chars().count() >= 2) {
        if !out.contains(&p) && out.len() < MAX_WORDS {
            out.push(p);
        }
    }
    out
}

/// Spoken by the same microphone key, so it must not be a command, a yes or a number already.
fn is_command(p: &str) -> bool {
    crate::meaning::resolve(p).is_some() || crate::listen::match_said(p, true, &Default::default()).is_some()
}

/// Half a word more or less, in words long enough to tell apart.
fn sounds(said: &str, phrase: &str) -> bool {
    said == phrase || phrase.chars().count() >= 5 && said.split(' ').count() == phrase.split(' ').count() && crate::listen::apart(said, phrase) <= 0.2
}

impl Set {
    pub fn load(path: &std::path::Path) -> Self {
        let Ok(b) = std::fs::read(path) else { return Self::default() };
        match serde_json::from_slice::<Self>(&b).map_err(|e| e.to_string()).and_then(Self::cleaned) {
            Ok(s) => s,
            Err(e) => {
                // The player's own work: kept next to it, never written over.
                println!("[scenes] couldn't read them: {e}");
                let _ = std::fs::copy(path, path.with_extension("unreadable.json"));
                Self::default()
            }
        }
    }

    pub fn cleaned(mut self) -> Result<Self, String> {
        self.cast.truncate(MAX_CAST);
        if self.cast.is_empty() {
            return Err("Keep at least one character.".into());
        }
        let mut top = self.cast.iter().map(|c| c.id).max().unwrap_or(0);
        let mut ids = std::collections::HashSet::new();
        for c in &mut self.cast {
            if c.id == 0 || !ids.insert(c.id) {
                top += 1;
                c.id = top;
                ids.insert(top);
            }
            c.name = tidy(&c.name, 30);
            if c.name.is_empty() {
                return Err("Give your character a name.".into());
            }
            c.about = tidy(&c.about, 300);
            c.clean()?;
        }
        if !self.cast.iter().any(|c| c.id == self.now) {
            self.now = self.cast[0].id;
        }
        self.orders.truncate(MAX_ORDERS);
        let (mut top, mut ids) = (self.orders.iter().map(|o| o.id).max().unwrap_or(0), std::collections::HashSet::new());
        for o in &mut self.orders {
            if o.id == 0 || !ids.insert(o.id) {
                top += 1;
                o.id = top;
                ids.insert(top);
            }
            (o.name, o.line) = (tidy(&o.name, 30), tidy(&o.line, MAX_LINE));
            if o.name.is_empty() || o.line.is_empty() {
                return Err("An order needs a name and the words that you say.".into());
            }
            if !is_emote(&o.emote) || !is_emote(&o.own) {
                return Err("Pick an emote from the list.".into());
            }
        }
        Ok(self)
    }

    pub fn who(&self) -> &Character {
        self.cast.iter().find(|c| c.id == self.now).unwrap_or(&self.cast[0])
    }

    pub fn scene(&self, id: u32) -> Option<&Scene> {
        self.who().scenes.iter().find(|s| s.id == id)
    }

    /// The scene whose words these are.
    pub fn said(&self, said: &str) -> Option<u32> {
        let t = normalize(said);
        if !self.on || t.is_empty() {
            return None;
        }
        let all = || self.who().scenes.iter().flat_map(|s| s.say.iter().map(move |p| (s.id, p)));
        all().find(|(_, p)| **p == t).or_else(|| if is_command(&t) { None } else { all().find(|(_, p)| sounds(&t, p)) }).map(|x| x.0)
    }

    /// The scenes that what somebody else said brings up, and the words that did.
    pub fn called(&self, text: &str) -> Option<(Vec<u32>, String)> {
        if self.on && self.offer { self.matching(text) } else { None }
    }

    /// The player says one of their orders after push-to-talk: "squad, attention".
    pub fn orders_said(&self, said: &str) -> Option<u32> {
        let t = normalize(said);
        let t = ["squad ", "team ", "order "].iter().find_map(|p| t.strip_prefix(p))?;
        self.orders.iter().find(|o| [&o.name, &o.line].iter().any(|w| sounds(t, &normalize(w)))).map(|o| o.id)
    }

    /// What the player's character has for their commander's order: the scenes with its words, or the first with its emote.
    pub fn answers(&self, text: &str, emote: &str) -> Vec<u32> {
        match self.matching(text) {
            Some((ids, _)) => ids,
            None => self.who().scenes.iter().find(|s| !emote.is_empty() && s.emote == emote).map(|s| s.id).into_iter().collect(),
        }
    }

    fn matching(&self, text: &str) -> Option<(Vec<u32>, String)> {
        let t = normalize(text);
        if t.is_empty() || t.split(' ').count() > SPEECH {
            return None;
        }
        let padded = format!(" {t} ");
        let mut words = String::new();
        let ids: Vec<u32> = self.who().scenes.iter().filter(|s| match s.calls.iter().find(|c| padded.contains(&format!(" {c} "))) {
            Some(c) => {
                if words.is_empty() {
                    words.clone_from(c);
                }
                true
            }
            None => false,
        }).map(|s| s.id).take(OFFERED).collect();
        (!ids.is_empty()).then_some((ids, words))
    }

    pub fn at(&self, moment: &str) -> Vec<u32> {
        if !self.on || !self.offer {
            return vec![];
        }
        self.who().scenes.iter().filter(|s| !s.moment.is_empty() && s.moment == moment).map(|s| s.id).take(OFFERED).collect()
    }

    pub fn wants_moments(&self) -> bool {
        self.on && self.offer && self.who().scenes.iter().any(|s| !s.moment.is_empty())
    }

    pub fn wants_voices(&self) -> bool {
        self.on && self.offer && self.voices && self.who().scenes.iter().any(|s| !s.calls.is_empty())
    }

    /// The scene on a key of the character that is played.
    pub fn key(&self, hit: impl Fn(&str) -> bool) -> Option<&Scene> {
        self.who().scenes.iter().find(|s| self.on && !s.key.is_empty() && hit(&s.key))
    }

    /// All keys, also of characters that aren't played now: they would clash later.
    pub fn keys(&self) -> impl Iterator<Item = (&Character, &Scene)> {
        self.cast.iter().flat_map(|c| c.scenes.iter().filter(|s| !s.key.is_empty()).map(move |s| (c, s)))
    }
}

impl Character {
    fn clean(&mut self) -> Result<(), String> {
        self.scenes.truncate(MAX_SCENES);
        let mut top = self.scenes.iter().map(|s| s.id).max().unwrap_or(0);
        let mut ids = std::collections::HashSet::new();
        let mut spoken: Vec<(String, String)> = Vec::new();
        for s in &mut self.scenes {
            if s.id == 0 || !ids.insert(s.id) {
                top += 1;
                s.id = top;
                ids.insert(top);
            }
            s.name = tidy(&s.name, 30);
            if s.name.is_empty() {
                return Err("Give the scene a name.".into());
            }
            s.say = phrases(&s.say);
            s.calls = phrases(&s.calls);
            for p in &s.say {
                if is_command(p) {
                    return Err(format!("“{p}” already does something else when you say it. Use other words for “{}”.", s.name));
                }
                if let Some((_, n)) = spoken.iter().find(|(o, _)| o == p) {
                    return Err(format!("“{p}” already starts “{n}”. Use other words for “{}”.", s.name));
                }
                spoken.push((p.clone(), s.name.clone()));
            }
            if !s.moment.is_empty() && !MOMENTS.iter().any(|m| m.0 == s.moment) {
                return Err("Pick a game moment from the list.".into());
            }
            let mut lines: Vec<String> = Vec::new();
            for l in s.lines.iter().map(|l| tidy(l, MAX_LINE)).filter(|l| !l.is_empty()) {
                if !lines.contains(&l) && lines.len() < MAX_LINES {
                    lines.push(l);
                }
            }
            s.lines = lines;
            if !is_emote(&s.emote) {
                return Err("Pick an emote from the list.".into());
            }
            if s.lines.is_empty() && s.emote.is_empty() {
                return Err(format!("“{}” needs a line to say or an emote.", s.name));
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- offers

/// One thing that waits for the player's yes.
#[derive(Debug, Clone, PartialEq)]
pub struct Act {
    /// 0: made by the AI for the words the player typed.
    pub scene: u32,
    pub name: String,
    pub line: String,
    pub emote: String,
    /// The commander's order that it answers. 0: none.
    pub order: u64,
}

#[derive(Debug, Clone)]
struct Offer {
    acts: Vec<Act>,
    who: String,
    why: String,
    until: i64,
    seq: u64,
}

/// What is offered now, and which lines were used last.
#[derive(Default)]
pub struct Stage {
    offer: Option<Offer>,
    seq: u64,
    seen: std::collections::HashMap<u32, i64>,
    last: std::collections::HashMap<u32, String>,
    /// What the player's character said last, so that it doesn't bring up a card of their own.
    own: Option<(String, i64)>,
    /// The scene that the player did last.
    did: Option<(u32, i64)>,
}

impl Stage {
    pub fn act(&mut self, s: &Scene) -> Act {
        let last = self.last.get(&s.id).cloned();
        let others: Vec<&String> = s.lines.iter().filter(|l| Some(*l) != last.as_ref()).collect();
        let line = others.choose(&mut rand::rng()).map(|l| (*l).clone()).or_else(|| s.lines.first().cloned()).unwrap_or_default();
        self.last.insert(s.id, line.clone());
        Act { scene: s.id, name: s.name.clone(), line, emote: s.emote.clone(), order: 0 }
    }

    /// Brings up a card. False: the player saw it a moment ago.
    pub fn offer(&mut self, set: &Set, ids: &[u32], why: String, now: i64, stay_ms: i64) -> bool {
        let scenes: Vec<&Scene> = ids.iter().filter(|i| self.seen.get(i).is_none_or(|t| now - t >= AGAIN_MS)).filter_map(|i| set.scene(*i)).collect();
        if scenes.is_empty() {
            return false;
        }
        let acts: Vec<Act> = scenes.into_iter().map(|s| self.act(s)).collect();
        for a in &acts {
            self.seen.insert(a.scene, now);
        }
        self.put(acts, set.who().name.clone(), why, now + stay_ms);
        true
    }

    /// A commander's order `n`. Its card takes the place of any other. False: the player has just done it, when they heard it.
    pub fn order(&mut self, set: &Set, (n, by, text, emote): (u64, &str, &str, &str), now: i64, stay_ms: i64) -> bool {
        let ids = set.answers(text, emote);
        if self.did.is_some_and(|(s, t)| ids.contains(&s) && now - t < 5_000) {
            return false;
        }
        let mut acts: Vec<Act> = ids.iter().filter_map(|i| set.scene(*i)).map(|s| self.act(s)).collect();
        if acts.is_empty() {
            acts.push(Act { scene: 0, name: "Your order".into(), line: String::new(), emote: emote.to_owned(), order: 0 });
        }
        for a in &mut acts {
            a.order = n;
            // The voice that gives the order arrives too: not a second card for it.
            self.seen.insert(a.scene, now);
        }
        self.put(acts, set.who().name.clone(), format!("{by} orders: “{text}”"), now + stay_ms);
        true
    }

    pub fn did(&mut self, scene: u32, now: i64) {
        self.did = Some((scene, now));
    }

    pub fn put(&mut self, acts: Vec<Act>, who: String, why: String, until: i64) {
        self.seq += 1;
        self.offer = Some(Offer { acts, who, why, until, seq: self.seq });
    }

    pub fn open(&self, now: i64) -> bool {
        self.offer.as_ref().is_some_and(|o| now < o.until)
    }

    /// The player's yes: to the first one on the card, or to this one. It is gone after that.
    pub fn take(&mut self, scene: Option<u32>, now: i64) -> Option<Act> {
        let o = self.offer.as_ref().filter(|o| now < o.until)?;
        let a = match scene {
            None => o.acts.first(),
            Some(id) => o.acts.iter().find(|a| a.scene == id),
        }?
        .clone();
        self.offer = None;
        Some(a)
    }

    /// True: there was one.
    pub fn close(&mut self) -> bool {
        self.offer.take().is_some()
    }

    pub fn saying(&mut self, line: &str, now: i64) {
        self.own = Some((normalize(line), now));
    }

    /// These are the player's own words coming back.
    pub fn is_own(&self, text: &str, now: i64) -> bool {
        self.own.as_ref().is_some_and(|(l, t)| !l.is_empty() && now - t < 60_000 && normalize(text).ends_with(l.as_str()))
    }

    /// The card, as the overlay and the page show it. Null: none.
    pub fn view(&self, set: &Set, now: i64) -> Value {
        let Some(o) = self.offer.as_ref().filter(|o| now < o.until) else { return Value::Null };
        let a = &o.acts[0];
        let words = |id: u32| set.scene(id).and_then(|s| s.say.first().cloned());
        json!({ "id": format!("s{}", o.seq), "call": "scene", "scene": a.scene, "name": a.name, "who": o.who, "why": o.why, "line": a.line, "emote": if a.emote.is_empty() { String::new() } else { named(&a.emote) },
            "marks": [], "ms": (o.until - now).max(0),
            "others": o.acts[1..].iter().map(|x| json!({ "call": "scene", "scene": x.scene, "name": x.name, "say": words(x.scene), "line": x.line, "emote": named(&x.emote) })).collect::<Vec<_>>() })
    }
}

// ---------------------------------------------------------------- the local AI

fn emote_list(offered: &[String]) -> Vec<&'static str> {
    EMOTES.iter().filter(|(e, _)| offered.is_empty() || offered.iter().any(|o| o == e)).map(|e| e.0).collect()
}

fn emote_words(list: &[&str]) -> String {
    EMOTES.iter().filter(|(e, _)| list.contains(e)).map(|(e, t)| format!("{e} ({t})")).collect::<Vec<_>>().join(", ")
}

/// Lines and an emote for a scene. `offered`: the short names of the game's emotes, if they are known.
pub fn write_prompt(who: &Character, scene: &str, what: &str, offered: &[String]) -> crate::ai::Prompt {
    let list = emote_list(offered);
    let what = tidy(what, 200);
    crate::ai::Prompt {
        system: format!(
            "You write for an actor in a space game who walks around on foot among other players. Write four different things this one character says out loud in the scene, 3 to 12 words each, clearly in their own way of talking. \
             The character speaks to the people there. No names, no numbers, no stage directions. Then pick the one gesture that fits the scene best.\nGestures: {}.\nAnswer as JSON: {{\"lines\": [four lines], \"emote\": gesture}}",
            emote_words(&list)
        ),
        user: format!("The character: {}, {}.\nThe scene: {}{}", who.name, if who.about.is_empty() { "a space pilot" } else { &who.about }, tidy(scene, 30), if what.is_empty() { ".".into() } else { format!(". {what}") }),
        max_tokens: 180,
        schema: Some(json!({ "type": "object", "properties": { "lines": { "type": "array", "minItems": 4, "maxItems": 4, "items": { "type": "string", "maxLength": 110 } }, "emote": { "type": "string", "enum": list } }, "required": ["lines", "emote"] })),
        loose: true,
    }
}

/// The player's own words, said as the character would.
pub fn type_prompt(who: &Character, words: &str, offered: &[String]) -> crate::ai::Prompt {
    let list = emote_list(offered);
    crate::ai::Prompt {
        system: format!(
            "You are an actor who plays this character in a space game: {}, {}. You get what you want to say in plain words. Say the same thing to the people in front of you, in your character's own way of talking, in at most 22 words. \
             Keep the meaning, every name and every number, and add no facts. Then pick the one gesture that fits.\nGestures: {}.\nAnswer as JSON: {{\"line\": what you say, \"emote\": gesture}}",
            who.name,
            if who.about.is_empty() { "a space pilot" } else { &who.about },
            emote_words(&list)
        ),
        user: format!("What you want to say: {}", tidy(words, MAX_LINE)),
        max_tokens: 90,
        schema: Some(json!({ "type": "object", "properties": { "line": { "type": "string", "maxLength": 150 }, "emote": { "type": "string", "enum": list } }, "required": ["line", "emote"] })),
        loose: true,
    }
}

/// What of the AI's answer can be used: its lines, and an emote that there is. Empty: nothing.
pub fn answer(a: &str) -> (Vec<String>, String) {
    let v: Value = serde_json::from_str(a.trim()).unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    for l in v["lines"].as_array().into_iter().flatten().chain([&v["line"]]).filter_map(Value::as_str) {
        let l = tidy(l, MAX_LINE).trim_matches(['"', '“', '”', ' ']).to_owned();
        // Stage directions, or half an answer.
        if l.split(' ').count() > 30 || l.chars().filter(|c| c.is_alphabetic()).count() < 2 || l.contains(['(', '[', '#', ':']) || lines.contains(&l) {
            continue;
        }
        lines.push(l);
    }
    let emote = v["emote"].as_str().filter(|e| EMOTES.iter().any(|x| x.0 == *e)).unwrap_or_default().to_owned();
    (lines, emote)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on() -> Set {
        Set { on: true, ..Default::default() }
    }
    fn name(s: &Set, id: u32) -> &str {
        &s.scene(id).unwrap().name
    }

    #[test]
    fn the_ready_scenes_are_complete() {
        let s = Set::default().cleaned().unwrap();
        assert_eq!(s, Set::default(), "nothing in them needs cleaning");
        assert!(!s.on && s.cast.len() == 5);
        let calls: Vec<&String> = s.cast[0].scenes.iter().flat_map(|x| &x.calls).collect();
        for c in &s.cast {
            assert_eq!(c.scenes.len(), 12, "{}", c.name);
            for x in &c.scenes {
                assert!(x.lines.len() == 3 && !x.say.is_empty() && EMOTES.iter().any(|e| e.0 == x.emote), "{} {x:?}", c.name);
                for l in &x.lines {
                    assert!(!calls.iter().any(|k| format!(" {} ", normalize(l)).contains(&format!(" {k} "))), "would bring up a card for others: {l}");
                }
            }
        }
    }

    #[test]
    fn the_players_words_start_a_scene_and_nothing_else_does() {
        let mut s = on();
        for (said, want) in [("Agree.", "I agree"), ("I disagree!", "I don't agree"), ("Hold", "Hold"), ("Attention", "Attention"), ("atention", "Attention"), ("yes, sir", "Salute"), ("Copilot, at ease", "At ease")] {
            assert_eq!(s.said(said).map(|i| name(&s, i)), Some(want), "{said}");
        }
        for said in ["I don't think we agree on that", "lights on", "yes", "no", "", "hold the door open for me", "report card"] {
            assert_eq!(s.said(said), None, "{said}");
        }
        s.on = false;
        assert_eq!(s.said("agree"), None);
    }

    #[test]
    fn others_only_bring_up_a_card() {
        let mut s = on();
        let called = |s: &Set, t: &str| s.called(t).map(|(i, _)| i.iter().map(|i| name(s, *i).to_owned()).collect::<Vec<_>>()).unwrap_or_default();
        assert_eq!(called(&s, "Squad, attention!"), ["Attention"]);
        assert_eq!(called(&s, "Is that clear?"), ["I agree", "I don't agree"]);
        assert!(called(&s, "Pay no attentions").is_empty() && called(&s, "").is_empty());
        assert!(called(&s, "I want to draw your attention to the long list of things that went wrong yesterday when we landed there").is_empty());
        assert_eq!(s.at("done").len(), 1);
        assert!(s.at("down").is_empty() && s.at("").is_empty());

        let mut st = Stage::default();
        let (ids, _) = s.called("Do you agree").unwrap();
        assert!(st.offer(&s, &ids, "why".into(), 0, 20_000));
        assert!(!st.offer(&s, &ids, "why".into(), 5_000, 20_000), "not twice in a row");
        let v = st.view(&s, 1_000);
        assert!(v["name"] == "I agree" && v["emote"] == "Agree" && v["ms"] == 19_000 && v["others"][0]["say"] == "disagree" && !v["line"].as_str().unwrap().is_empty(), "{v}");
        // What was shown is what is done, once, and not when it is late.
        let (line, second) = (v["others"][0]["line"].clone(), ids[1]);
        let a = st.take(Some(second), 2_000).unwrap();
        assert!(line == a.line.as_str() && a.emote == "disagree");
        assert!(st.take(None, 2_000).is_none() && !st.open(2_000));
        assert!(st.offer(&s, &ids, "why".into(), 30_000, 20_000) && st.take(None, 50_000).is_none());
        // The player's own line comes back from the squad.
        st.saying("Squad, attention now.", 0);
        assert!(st.is_own("Viper. Squad, attention now.", 1_000) && !st.is_own("Attention", 1_000));
        s.offer = false;
        assert!(s.called("attention").is_none() && s.at("done").is_empty());
    }

    #[test]
    fn lines_take_turns() {
        let (s, mut st) = (on(), Stage::default());
        let x = s.scene(1).unwrap();
        let mut last = String::new();
        for _ in 0..20 {
            let a = st.act(x);
            assert_ne!(a.line, last);
            last = a.line;
        }
    }

    #[test]
    fn what_the_player_builds_is_checked() {
        let with = |f: &dyn Fn(&mut Scene)| {
            let mut s = on();
            let mut x = Scene { name: "Toast".into(), say: vec!["Cheers, everyone!".into()], lines: vec![" To us! ".into(), "To us!".into()], emote: "cheer".into(), ..Default::default() };
            f(&mut x);
            s.cast[0].scenes.push(x);
            s.cleaned().map(|s| s.cast[0].scenes.last().unwrap().clone())
        };
        let ok = with(&|_| {}).unwrap();
        assert!(ok.id == 13 && ok.say == ["cheers everyone"] && ok.lines == ["To us!"], "{ok:?}");
        for (f, why) in [
            (&(|x: &mut Scene| x.say = vec!["lights on".into()]) as &dyn Fn(&mut Scene), "already does something"),
            (&|x: &mut Scene| x.say = vec!["yes".into()], "already does something"),
            (&|x: &mut Scene| x.say = vec!["Attention".into()], "already starts"),
            (&|x: &mut Scene| x.name.clear(), "name"),
            (&|x: &mut Scene| { x.lines.clear(); x.emote.clear() }, "needs a line"),
            (&|x: &mut Scene| x.emote = "v_eject; rm".into(), "emote"),
            (&|x: &mut Scene| x.moment = "sunset".into(), "moment"),
        ] {
            let e = with(f).unwrap_err();
            assert!(e.contains(why), "{e}");
        }
        assert!(with(&|x| x.lines.clear()).is_ok() && with(&|x| x.emote.clear()).is_ok());
        let mut s = on();
        (s.now, s.cast[1].id) = (99, 1);
        let s = s.cleaned().unwrap();
        assert!(s.now == 1 && s.cast[1].id == 6);
    }

    #[test]
    fn emotes_come_from_the_games_own_list() {
        let offered: Vec<String> = ["v_lights", "emote_agree", "pl_emote_cs_stop"].map(String::from).into();
        assert_eq!(action("agree", &offered).as_deref(), Some("emote_agree"));
        assert_eq!(action("wait", &offered).as_deref(), Some("pl_emote_cs_stop"), "the next best");
        assert!(action("salute", &offered).is_none() && action("lights", &offered).is_none() && action("", &offered).is_none());
        assert!(named("atease") == "At ease" && named("cs_stop") == "Cs stop" && short("v_eject").is_none());
    }

    #[test]
    fn the_ai_writes_only_what_can_be_said() {
        let (l, e) = answer(r#"{"lines":["Aye, that be the way!","(laughs)","Aye, that be the way!","Fair winds, {friend}."],"emote":"agree"}"#);
        assert_eq!((l, e.as_str()), (vec!["Aye, that be the way!".to_owned(), "Fair winds, friend.".to_owned()], "agree"));
        assert_eq!(answer(r#"{"line":"No, mate.","emote":"v_eject"}"#), (vec!["No, mate.".to_owned()], String::new()));
        assert_eq!(answer("Sorry"), (vec![], String::new()));
        let p = write_prompt(&Set::default().cast[0], "Hold", "", &["agree".into(), "wait".into()]);
        assert!(p.system.contains("wait (hand up") && !p.system.contains("salute") && p.schema.unwrap()["properties"]["emote"]["enum"] == json!(["agree", "wait"]));
    }
}
