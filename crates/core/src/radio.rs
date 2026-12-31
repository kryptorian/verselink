//! Radio calls (experimental): the player presses a key and one line is spoken in their voice, to
//! themselves or to their squad through their own Discord bot (discord_voice.rs).
//!
//! One press, one line, and nothing goes out by itself. The words are the player's own, ready
//! ones (radio_lines.txt) or ones the local AI wrote beforehand from the character and the meaning
//! of the call. Nothing here can see the game: telemetry stays on the player's PC (SDK licence §5).
//!
//! The call goes to the player alone, to their Discord bot, or over their own microphone into a
//! virtual cable (winvoice's mixmic.rs). A station can answer it: one reply to one call, chosen by
//! what the call was, never a word of its own accord.

use crate::expressive::{strip, Emotion, Style, Voicing};
use crate::radiofx::{Fx, Places};
use rand::seq::IndexedRandom;
use serde::{Deserialize, Serialize};

const LINES: &str = include_str!("radio_lines.txt");
const REPLIES: &str = include_str!("radio_replies.txt");
pub const MAX_CALLS: usize = 40;
const MAX_LINES: usize = 12;
pub const MAX_LINE: usize = 200;
/// The player's own description instead of a ready character.
const OWN: &str = "own";

/// A ready-made call: id, name, what it means, and its lines by character letter.
pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    pub means: &'static str,
    /// fight, answers, flight or roleplay.
    pub group: &'static str,
    lines: Vec<(char, &'static str)>,
}

pub fn kinds() -> &'static [Kind] {
    static K: std::sync::OnceLock<Vec<Kind>> = std::sync::OnceLock::new();
    K.get_or_init(|| {
        let mut out: Vec<Kind> = Vec::new();
        let mut group = "";
        for l in LINES.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            if let Some(g) = l.strip_prefix('@') {
                group = g.trim();
            } else if let Some((id, rest)) = l.strip_prefix('[').and_then(|l| l.split_once(']')) {
                let (name, means) = rest.split_once('|').unwrap_or((rest, rest));
                out.push(Kind { id, name: name.trim(), means: means.trim(), group, lines: Vec::new() });
            } else if let (Some(k), Some(who)) = (out.last_mut(), l.chars().next()) {
                k.lines.push((who, l[who.len_utf8()..].trim()));
            }
        }
        out
    })
}

fn kind(id: &str) -> Option<&'static Kind> {
    kinds().iter().find(|k| k.id == id)
}

/// The station's ready-made replies to a call; to one it doesn't know, those for "any".
fn replies(id: &str, role: &str) -> Vec<String> {
    let who = if role == "station" { 'T' } else { 'C' };
    let of = |id: &str| -> Vec<String> {
        let head = format!("[{id}]");
        REPLIES.lines().map(str::trim).skip_while(|l| *l != head).skip(1).take_while(|l| !l.starts_with('['))
            .filter_map(|l| l.strip_prefix(who).map(|t| t.trim().to_owned())).filter(|t| !t.is_empty()).collect()
    };
    let l = of(id);
    if l.is_empty() { of("any") } else { l }
}

fn letter(character: &str) -> char {
    match character {
        "smuggler" => 'M',
        "rescue" => 'R',
        "hauler" => 'H',
        "explorer" => 'E',
        _ => 'S',
    }
}

/// Where a call goes, and what this PC's VerseLink plays and connects. Each is a mode of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Out {
    /// Only the player hears it.
    #[default]
    Me,
    /// Only Discord: the voice channel, through the player's own bot or the squad host's. No voices in VerseLink.
    Squad,
    /// The player's own microphone, as Discord hears it through a virtual cable.
    Mic,
    /// Only VerseLink: everybody in the squad session. No bot.
    App,
    /// VerseLink and Discord together: calls go to the session, and the host's station carries them to the
    /// voice channel in its own words, and back.
    Both,
}

impl Out {
    /// The player talks with the squad in VerseLink.
    pub fn in_app(self) -> bool {
        matches!(self, Self::App | Self::Both)
    }
}

/// The squad's voices in VerseLink itself, without Discord.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InApp {
    /// Squadmates' messages and the station are played here.
    pub hear: bool,
    /// Also what the bot says on Discord, on `Out::Both`: for a player who isn't in the channel.
    pub bot: Option<bool>,
    pub volume: f64,
    /// How loud two others are who talk with each other directly, as chatter far away. 0: not at all.
    pub far: f64,
    /// The station tells this player alone what is new in the squad, on this PC.
    pub news: bool,
    /// In the session this player hosts, the others hear a direct call as such chatter.
    pub overheard: bool,
    /// In a direct call the microphone stays open, for the other one alone. Else only while the talk key is down.
    pub open_mic: bool,
    /// Squadmates who aren't played here, by their name in the session.
    pub muted: Vec<String>,
}

impl Default for InApp {
    fn default() -> Self {
        Self { hear: true, bot: None, volume: 0.8, far: 0.45, news: true, overheard: true, open_mic: true, muted: Vec::new() }
    }
}

impl InApp {
    pub fn muted(&self, handle: &str) -> bool {
        self.muted.iter().any(|m| m.trim().eq_ignore_ascii_case(handle.trim()))
    }
}

/// Whose words a call uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Words {
    #[default]
    Ready,
    Own,
    Ai,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Call {
    pub id: u32,
    pub name: String,
    pub key: String,
    /// Not among the quick calls on the Squad page and the overlay.
    pub hidden: bool,
    /// Each press also counts a kill of the player's (kills.rs). Not chosen: only "Target down" does.
    pub kill: Option<bool>,
    /// A ready-made call, or "" for one of the player's own.
    pub kind: String,
    pub words: Words,
    /// The player's own lines; one is picked at each press.
    pub lines: Vec<String>,
    /// Lines the AI wrote when the player asked for them.
    pub ai: Vec<String>,
    /// Whose words the station answers this call with, the player's and the AI's.
    pub reply: Words,
    pub replies: Vec<String>,
    pub ai_replies: Vec<String>,
    /// How the AI wants its lines said, by the line.
    pub styles: std::collections::BTreeMap<String, Style>,
}

impl Call {
    pub fn counts(&self) -> bool {
        self.kill.unwrap_or(self.kind == "down")
    }
}

/// The player's microphone and their calls, together into a virtual cable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mic {
    /// Also while the calls go elsewhere: Discord hears the player only through the cable then.
    pub on: bool,
    /// Devices by Windows' id. Empty: the default microphone, the usual cable.
    pub input: String,
    pub output: String,
    /// How loud the calls are.
    pub level: f64,
    /// The player hears their own calls too.
    pub hear: bool,
}

impl Default for Mic {
    fn default() -> Self {
        Self { on: false, input: String::new(), output: String::new(), level: 0.5, hear: true }
    }
}

/// How the player shows on the radio overlay, next to their callsign.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Under the name, such as the player's organisation.
    pub line: String,
    /// The name of their own picture (portraits.rs). Empty: a voice wave instead.
    pub image: String,
}

impl Look {
    pub fn cleaned(self) -> Self {
        Self { line: tidy(&self.line, 32), image: if crate::portraits::is_name(&self.image) { self.image } else { String::new() } }
    }

    /// As others may see it. Without the player's yes, their picture never leaves this PC.
    pub fn for_others(&self, share: bool) -> Self {
        let l = self.clone().cleaned();
        if share { l } else { Self { image: String::new(), ..l } }
    }
}

/// Answering calls for support (hail.rs): the keys, and whether the player's own calls carry a position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hails {
    pub coming: String,
    pub hold: String,
    pub no: String,
    /// Accepts a direct call, asks for one, or hangs up.
    pub direct: String,
    /// While the player's own call is open, a /showlocation they type goes to those who come.
    pub spot: bool,
}

impl Default for Hails {
    fn default() -> Self {
        Self { coming: String::new(), hold: String::new(), no: String::new(), direct: String::new(), spot: true }
    }
}

/// The voice that answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Station {
    pub on: bool,
    pub name: String,
    /// "command" or "station".
    pub role: String,
    pub voice: String,
    /// It hears the channel, and passes on what begins with its name (ears.rs).
    pub listen: bool,
    /// While it listens: coordinates that people paste into the channel's chat go to the squad, once they said yes.
    pub chat: bool,
    /// How exactly its name has to be understood.
    pub heed: crate::ears::Heed,
    /// The local AI puts what it passes on in other words. Off: it says who said what.
    pub ai: bool,
    /// The player's own lines for what it says most, by their id in STATION_LINES. None: the ready ones.
    pub lines: std::collections::BTreeMap<String, Vec<String>>,
}

/// What a station says again and again: its id, when, and the ready lines. The first one comes first.
pub const STATION_LINES: [(&str, &str, &[&str]); 5] = [
    ("copy", "It got your message, and nothing else is to do", &["Copy that.", "Understood.", "Roger that.", "Acknowledged.", "Received.", "Copy, noted.", "Got it.", "Message received, carry on."]),
    ("alone", "The same, but nobody else is there. Said once, and again only after somebody came and everybody left", &["Nobody else is here.", "It's only the two of us for now.", "No other pilot is on this channel yet.", "You are the only one out there right now."]),
    ("go", "You said only its name. Your callsign comes after it", &["Go ahead", "Send your message", "Listening", "I'm here", "Go for it"]),
    ("check", "You asked whether it hears you", &["I read you loud and clear.", "You come in loud and clear.", "Your signal is loud and clear."]),
    ("nobody", "You ask for support and nobody can come. After the first time", &["I hear you. I can't send anybody yet.", "I hear you. There is still nobody I could send.", "Understood. I have nobody to send right now."]),
];

impl Default for Station {
    fn default() -> Self {
        Self { on: false, name: "Command".into(), role: "command".into(), voice: "bf_emma".into(), listen: false, chat: false, heed: Default::default(), ai: false, lines: Default::default() }
    }
}

impl Station {
    /// One of its lines for this, another one than last time.
    pub fn line(&self, id: &str, last: Option<&str>) -> String {
        let own = self.lines.get(id).filter(|l| !l.is_empty());
        let ready = || STATION_LINES.iter().find(|x| x.0 == id).map_or(&[][..], |x| x.2);
        match (own, last) {
            (Some(l), _) => one_of(l, last).unwrap_or_default(),
            (None, None) => ready().first().map(|t| t.to_string()).unwrap_or_default(),
            _ => one_of(&ready().iter().map(|t| t.to_string()).collect::<Vec<_>>(), last).unwrap_or_default(),
        }
    }

    /// How it opens what is for everybody: who is speaking, and what that is.
    pub fn to_all(&self) -> String {
        let n = self.name.to_lowercase();
        let is = |w: &str| n.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
        let me = match () {
            _ if n == "station" => "the station".to_owned(),
            _ if self.role == "station" && !["station", "control", "command", "tower", "traffic", "base", "outpost"].into_iter().any(is) => format!("{} station", self.name),
            _ => self.name.clone(),
        };
        format!("All wings, this is {me}:")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub callsign: String,
    /// Who the calls are for, such as "all wings". Empty: nobody by name.
    pub to: String,
    /// "All wings, this is Talon two." before each line.
    pub sign: bool,
    pub voice: String,
    pub speed: f64,
    /// Sounds like a radio.
    pub effect: bool,
    pub character: String,
    pub own: String,
    pub out: Out,
    pub guild: String,
    pub channel: String,
    /// Squadmates in the player's squad session may send their calls through this bot.
    pub squad: bool,
    pub mic: Mic,
    pub station: Station,
    /// Which voice engine speaks, and how (expressive.rs).
    pub voicing: Voicing,
    /// The radio effects and the sounds around the player, in a ship and on foot (radiofx.rs).
    pub places: Places,
    /// Held down: the player's own voice goes out instead of a line.
    pub talk_key: String,
    /// Counts a kill (kills.rs). Nobody else hears of it.
    pub kill_key: String,
    /// Says the roleplay card that is up in the player's chosen voice (roleplay.rs).
    pub card_key: String,
    /// The landing request (landing.rs).
    pub landing: crate::landing::Landing,
    pub hails: Hails,
    /// The player's name in Discord where it isn't their callsign: so that the station knows whose voice it is.
    pub discord_name: String,
    pub look: Look,
    /// Squadmates get the player's own picture.
    pub share_pic: bool,
    /// Squadmates' own pictures are fetched and shown here.
    pub mates_pics: bool,
    pub app: InApp,
    pub calls: Vec<Call>,
}

impl Default for Settings {
    fn default() -> Self {
        let calls = ["attack", "support", "omw", "copy", "clear", "home"];
        Self {
            callsign: String::new(),
            to: String::new(),
            sign: true,
            voice: "am_michael".into(),
            speed: 1.05,
            effect: true,
            character: "soldier".into(),
            own: String::new(),
            out: Out::Me,
            guild: String::new(),
            channel: String::new(),
            squad: false,
            mic: Mic::default(),
            station: Station::default(),
            voicing: Voicing::default(),
            places: Places::default(),
            talk_key: String::new(),
            kill_key: String::new(),
            card_key: String::new(),
            landing: Default::default(),
            hails: Hails::default(),
            discord_name: String::new(),
            look: Look::default(),
            share_pic: true,
            mates_pics: true,
            app: InApp::default(),
            calls: calls.iter().filter_map(|id| kind(id)).enumerate().map(|(i, k)| Call { id: i as u32 + 1, name: k.name.into(), kind: k.id.into(), ..Default::default() }).collect(),
        }
    }
}

/// One line, tidied: single spaces, no control characters, nothing that isn't meant to be spoken.
pub fn tidy(t: &str, max: usize) -> String {
    let t: String = t.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|c| !"{}<>*_`|\\".contains(*c)).collect();
    let t = t.replace("[quickbreath]", "[quick_breath]");
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect::<String>().trim().to_owned()
}

/// A Discord id: digits only.
pub fn snowflake(s: &str) -> bool {
    (15..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

impl Settings {
    pub fn cleaned(mut self) -> Result<Self, String> {
        self.callsign = tidy(&self.callsign, 24);
        self.to = tidy(&self.to, 24);
        self.discord_name = tidy(&self.discord_name, 40);
        self.own = tidy(&self.own, 200);
        if !scdash_tts::is_voice(&self.voice) {
            return Err("Pick a voice from the list.".into());
        }
        if !scdash_tts::is_voice(&self.station.voice) {
            return Err("Pick a voice for the station from the list.".into());
        }
        if !["command", "station"].contains(&self.station.role.as_str()) {
            return Err("Pick what the station is from the list.".into());
        }
        self.station.name = tidy(&self.station.name, 24);
        if self.station.name.is_empty() {
            self.station.name = Station::default().name;
        }
        self.station.lines = std::mem::take(&mut self.station.lines)
            .into_iter()
            .filter(|(id, _)| STATION_LINES.iter().any(|x| x.0 == id))
            .map(|(id, l)| (id, l.iter().map(|t| tidy(&strip(t), MAX_LINE)).filter(|t| !t.is_empty()).take(MAX_LINES).collect::<Vec<_>>()))
            .filter(|(_, l)| !l.is_empty())
            .collect();
        self.mic.level = if self.mic.level.is_finite() { self.mic.level.clamp(0.1, 1.0) } else { 0.5 };
        if [&self.mic.input, &self.mic.output].iter().any(|s| s.len() > 300 || s.chars().any(char::is_control)) {
            return Err("Pick your microphone and the cable from the lists.".into());
        }
        if self.character != OWN && !crate::roleplay::CHARACTERS.iter().any(|c| c.0 == self.character) {
            return Err("Pick a character from the list.".into());
        }
        self.speed = if self.speed.is_finite() { self.speed.clamp(0.7, 1.4) } else { 1.0 };
        if [&self.guild, &self.channel].iter().any(|s| !s.is_empty() && !snowflake(s)) {
            return Err("Pick a server and a voice channel from the lists.".into());
        }
        self.app.volume = if self.app.volume.is_finite() { self.app.volume.clamp(0.05, 1.0) } else { 0.8 };
        self.app.far = if self.app.far.is_finite() { self.app.far.clamp(0.0, 1.0) } else { 0.45 };
        self.app.muted = self.app.muted.iter().map(|m| crate::org::clip(m, 40)).filter(|m| !m.is_empty()).take(100).collect();
        self.places = self.places.cleaned();
        self.look = self.look.cleaned();
        self.voicing.url = self.voicing.url.trim().to_owned();
        if self.voicing.url.is_empty() {
            self.voicing.url = Voicing::default().url;
        }
        if self.voicing.url.len() > 200 {
            return Err("That address is too long.".into());
        }
        if self.calls.len() > MAX_CALLS {
            return Err(format!("You can have up to {MAX_CALLS} calls."));
        }
        let mut next = self.calls.iter().map(|c| c.id).max().unwrap_or(0);
        let mut seen = std::collections::HashSet::new();
        for c in &mut self.calls {
            if c.id == 0 || !seen.insert(c.id) {
                next += 1;
                c.id = next;
                seen.insert(next);
            }
            if !c.kind.is_empty() && kind(&c.kind).is_none() {
                return Err("Unknown ready-made call.".into());
            }
            c.name = tidy(&c.name, 40);
            if c.name.is_empty() {
                c.name = kind(&c.kind).map_or("My call", |k| k.name).into();
            }
            for l in [&mut c.lines, &mut c.ai, &mut c.replies, &mut c.ai_replies] {
                *l = l.iter().map(|t| tidy(t, MAX_LINE)).filter(|t| !strip(t).is_empty()).take(MAX_LINES).collect();
            }
            // Only for lines that are still there.
            c.styles = std::mem::take(&mut c.styles).into_iter().filter(|(l, _)| c.ai.contains(l) || c.ai_replies.contains(l)).map(|(l, s)| (l, s.cleaned())).collect();
            if c.words == Words::Ready && c.kind.is_empty() {
                c.words = Words::Own;
            }
        }
        Ok(self)
    }

    /// The character as the AI is told about it.
    fn style(&self) -> &str {
        if self.character == OWN && !self.own.is_empty() {
            return &self.own;
        }
        crate::roleplay::CHARACTERS.iter().find(|c| c.0 == self.character).map_or(crate::roleplay::CHARACTERS[0].2, |c| c.2)
    }

    /// The lines a press of this call can pick from.
    pub fn choices(&self, c: &Call) -> Result<Vec<String>, String> {
        let l: Vec<String> = match c.words {
            Words::Own => c.lines.clone(),
            Words::Ai => c.ai.clone(),
            Words::Ready => {
                let w = letter(&self.character);
                kind(&c.kind).map(|k| k.lines.iter().filter(|l| l.0 == w).map(|l| l.1.to_owned()).collect()).unwrap_or_default()
            }
        };
        if l.is_empty() {
            return Err(match c.words {
                Words::Ai => format!("The AI hasn't written lines for “{}” yet. Press “Write lines” first.", c.name),
                _ => format!("Write a line for “{}” first.", c.name),
            });
        }
        Ok(l)
    }

    /// What of the squad's voices is played on this PC.
    pub fn app_wants(&self) -> crate::squad::Wants {
        use crate::squad::Wants;
        match self.out {
            // Discord has the voices. The same ones here would come twice.
            Out::Squad | Out::Mic => Wants::Nothing,
            _ if !self.app.hear => Wants::Nothing,
            // Nothing of Discord reaches them otherwise.
            Out::App => Wants::All,
            Out::Both | Out::Me => if self.app.bot == Some(true) { Wants::All } else { Wants::App },
        }
    }

    /// The replies the station can pick from. Without any of the chosen kind it uses the ready ones.
    pub fn answers(&self, c: &Call) -> Vec<String> {
        let l = match c.reply {
            Words::Own => &c.replies,
            Words::Ai => &c.ai_replies,
            Words::Ready => return replies(&c.kind, &self.station.role),
        };
        if l.is_empty() { replies(&c.kind, &self.station.role) } else { l.clone() }
    }

    /// The station's one answer to a call from `who`, if the player wants a station.
    pub fn answer(&self, c: &Call, who: &str, last: Option<&str>) -> Option<Sent> {
        if !self.station.on {
            return None;
        }
        let l = self.answers(c);
        let line = one_of(&l, last)?;
        let who = tidy(who, 24);
        let me = &self.station.name;
        let text = if who.is_empty() { format!("{} here. {line}", up(me)) } else { format!("{}, {me}. {line}", up(&who)) };
        let mood = if ["attack", "support", "medic"].contains(&c.kind.as_str()) { Emotion::Tactical } else { Emotion::Calm };
        Sent { callsign: me.clone(), voice: self.station.voice.clone(), speed: 1.0, effect: self.effect, fx: self.places.station(), ..Default::default() }.acted(text, self.how(c, &line, mood)).checked().ok()
    }

    /// How a line is said: the player's preset, or what the AI chose with it. A line without that
    /// gets the mood of its call. Never anything from the game.
    fn how(&self, c: &Call, line: &str, mood: Emotion) -> Style {
        if !self.voicing.auto {
            return Style::preset(self.voicing.emotion);
        }
        c.styles.get(line).cloned().unwrap_or_else(|| Style::preset(mood))
    }

    /// One press of a call, ready to be spoken.
    pub fn sent(&self, c: &Call, line: &str) -> Result<Sent, String> {
        self.made(c, line, |l| self.spoken(l))
    }

    /// A roleplay card: its words say already who calls whom.
    pub fn card(&self, c: &Call, text: &str) -> Result<Sent, String> {
        self.made(c, text, str::to_owned)
    }

    fn made(&self, c: &Call, line: &str, words: impl Fn(&str) -> String) -> Result<Sent, String> {
        let mood = match c.kind.as_str() {
            "attack" | "support" | "break" | "contact" => Emotion::Urgent,
            "medic" => Emotion::Damaged,
            "clear" | "home" | "hello" | "nice" | "thanks" | "takeoff" | "landing" | "smalltalk" | "cargo" => Emotion::Calm,
            _ => Emotion::Tactical,
        };
        let how = self.how(c, line, mood);
        // The alarm follows what kind of call it is, also when one emotion is set for every line.
        let fx = self.places.now(Some(if self.voicing.auto { how.emotion } else { mood }));
        Sent { callsign: self.callsign.clone(), voice: self.voice.clone(), speed: self.speed, effect: self.effect, kind: c.kind.clone(), fx, look: self.look.clone(), ..Default::default() }.acted(words(line), how).checked()
    }

    /// The words of one press: a line other than the last one, if there is a choice.
    pub fn pick(&self, c: &Call, last: Option<&str>) -> Result<String, String> {
        one_of(&self.choices(c)?, last).ok_or_else(|| "There is nothing to say.".into())
    }

    /// Only the line of a call, without who calls whom.
    pub fn bare_line<'a>(who: &str, text: &'a str) -> &'a str {
        let low = text.to_ascii_lowercase();
        let who = who.to_ascii_lowercase();
        [format!("this is {who}. "), format!("{who} here. ")].iter().find_map(|m| low.find(m.as_str()).map(|i| i + m.len())).and_then(|i| text.get(i..)).filter(|t| !t.trim().is_empty()).unwrap_or(text)
    }

    /// The line as it is spoken, with who calls whom.
    pub fn spoken(&self, line: &str) -> String {
        match (self.sign, self.callsign.as_str(), self.to.as_str()) {
            (false, ..) | (_, "", "") => line.to_owned(),
            (_, me, "") => format!("{} here. {line}", up(me)),
            (_, "", to) => format!("{}, {}", up(to), line),
            (_, me, to) => format!("{}, this is {me}. {line}", up(to)),
        }
    }

    /// Asks the AI for ways to say a call. Only the character and the meaning are in it.
    /// `acted`: with how to say each line. Without, for a small AI that can't do both.
    pub fn prompt(&self, c: &Call, acted: bool) -> crate::ai::Prompt {
        let means = kind(&c.kind).map_or(c.name.as_str(), |k| k.means);
        let moods: &[&str] = match c.kind.as_str() {
            "" => &["calm", "tactical", "urgent", "damaged"],
            "attack" | "support" | "break" => &["urgent", "tactical", "damaged"],
            "medic" => &["damaged", "urgent"],
            _ => &["calm", "tactical"],
        };
        crate::ai::Prompt {
            system: "You write radio calls for an actor in a space game. Write six different ways the character says the same message on the radio, one on each line, 4 to 14 words each, in the character's own way of talking. Keep the meaning clear. No names, no numbers. ".to_owned() + if acted { ACTED } else { PLAIN },
            user: format!("The character: {}. The message: {means}.", self.style()),
            max_tokens: if acted { 520 } else { 170 },
            schema: acted.then(|| acted_form(moods)),
            loose: true,
        }
    }

    /// Asks the AI for the station's replies to a call.
    pub fn reply_prompt(&self, c: &Call, acted: bool) -> crate::ai::Prompt {
        let means = kind(&c.kind).map(|k| k.means.to_owned()).or_else(|| c.lines.first().cloned()).unwrap_or_else(|| c.name.clone());
        let who = if self.station.role == "station" { "the traffic controller of a space station" } else { "the calm officer of a mission command" };
        crate::ai::Prompt {
            system: "You write radio replies for an actor in a space game. Write six different short replies to a pilot's call, one on each line, 4 to 16 words each. The reply only confirms the call, passes it on or asks something. It never says what happens or that help is coming. No names, no numbers. ".to_owned() + if acted { ACTED } else { PLAIN },
            user: format!("The one who replies: {who}. The pilot's call: {means}."),
            max_tokens: if acted { 540 } else { 190 },
            schema: acted.then(|| acted_form(&["calm", "tactical"])),
            loose: true,
        }
    }
}

/// One of these, other than the last one if there is a choice.
fn one_of(l: &[String], last: Option<&str>) -> Option<String> {
    let fresh: Vec<&String> = l.iter().filter(|t| Some(t.as_str()) != last).collect();
    fresh.choose(&mut rand::rng()).map(|t| (*t).clone()).or_else(|| l.first().cloned())
}

pub(crate) fn up(t: &str) -> String {
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn usable(l: &str) -> bool {
    (2..=20).contains(&l.split_whitespace().count()) && !l.chars().any(|c| c.is_ascii_digit() || "{}*<>#_[]:".contains(c))
}

/// How the AI hands over its lines, with how to act them.
const ACTED: &str = "Answer only with a JSON list of six objects. In each: \"text\" is the spoken line; \"emotion\" fits the message, not each line anew; \"instruct_prompt\" says in four to eight words how the voice of this character sounds in that line, such as \"breathless rookie shouting over alarms\" or \"bored old smuggler, slow and dry\". In one or two of the six texts put one sound where a speaker would make it: [quick_breath], [sigh] or [cough].";

const PLAIN: &str = "No list marks, no explanations. Only the six lines.";

fn acted_form(moods: &[&str]) -> serde_json::Value {
    serde_json::json!({ "type": "array", "minItems": 6, "maxItems": 6, "items": {
        "type": "object", "required": ["text", "emotion", "instruct_prompt"], "additionalProperties": false,
        "properties": {
            "text": { "type": "string", "minLength": 6, "maxLength": MAX_LINE },
            "emotion": { "type": "string", "enum": moods },
            "instruct_prompt": { "type": "string", "minLength": 8, "maxLength": 80 },
        },
    } })
}

/// The AI's lines with their styles. An answer in another form counts as plain lines.
pub fn acted_lines(answer: &str) -> Vec<(String, Option<Style>)> {
    #[derive(Deserialize)]
    struct Line {
        text: String,
        #[serde(default)]
        emotion: String,
        // The AI's answers come without underscores (ai.rs takes them for markup).
        #[serde(default, alias = "instructprompt")]
        instruct_prompt: String,
    }
    let json = answer.find('[').and_then(|a| answer.rfind(']').and_then(|b| answer.get(a..=b)));
    let Some(l) = json.and_then(|j| serde_json::from_str::<Vec<Line>>(j).ok()) else {
        return ai_lines(answer).into_iter().map(|l| (l, None)).collect();
    };
    let mut out: Vec<(String, Option<Style>)> = Vec::new();
    for l in l {
        let text = crate::expressive::tagged(&tidy(&l.text, MAX_LINE));
        // The words themselves must be as good as those of a plain line.
        if !usable(&strip(&text)) {
            continue;
        }
        if out.len() < 6 && !out.iter().any(|(t, _)| strip(t) == strip(&text)) {
            out.push((text, Emotion::of(&l.emotion).map(|emotion| Style { emotion, instruct_prompt: l.instruct_prompt }.cleaned())));
        }
    }
    out
}

/// The usable lines of the AI's answer. Numbers go: the AI knows none, so they would be made up.
pub fn ai_lines(answer: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // An answer in one piece is cut into sentences.
    let whole: Vec<&str> = if answer.trim().lines().count() > 1 { answer.lines().collect() } else { answer.split_inclusive(['.', '!', '?']).collect() };
    for l in whole {
        let l = l.trim().trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches(['.', ')', '-', '•', ' ']).trim_matches(['"', '“', '”', ' ']);
        if !usable(l) {
            continue;
        }
        let l = tidy(l, MAX_LINE);
        let l = if l.ends_with(['.', '!', '?']) { l } else { format!("{l}.") };
        if !out.contains(&l) && out.len() < 6 {
            out.push(l);
        }
    }
    out
}

// ---------------------------------------------------------------- one call on its way

/// A call as it goes to the bot, also from a squadmate's VerseLink to the host's. Every word in it
/// was typed, picked or approved by the player who pressed the key.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sent {
    /// For the list on the page. The spoken text has it too, if the player wants that.
    pub callsign: String,
    pub text: String,
    pub voice: String,
    pub speed: f64,
    pub effect: bool,
    /// The ready-made call it is, so that a station knows what to answer.
    #[serde(default)]
    pub kind: String,
    /// Said already, over the player's own microphone: only the station's answer is wanted.
    #[serde(default)]
    pub said: bool,
    /// It asks for support or answers such a call, and the station deals with that by itself.
    #[serde(default)]
    pub hail: bool,
    /// The same text with its style tags, and how to say it, for a PC with an expressive voice.
    #[serde(default)]
    pub tagged: String,
    #[serde(default)]
    pub emotion: String,
    #[serde(default)]
    pub instruct_prompt: String,
    #[serde(default)]
    pub fx: Fx,
    #[serde(default)]
    pub look: Look,
    /// A voice without its effects yet: the host's station understands it, and the host adds them.
    #[serde(default)]
    pub raw: bool,
    /// Such a voice is for the host's station alone: nobody else hears it, and it needs no name at the start.
    #[serde(default)]
    pub only: bool,
    /// The player typed it: the station reads it like a message they said.
    #[serde(default)]
    pub typed: bool,
}

impl Sent {
    fn acted(mut self, line: String, s: Style) -> Self {
        (self.text, self.tagged) = (strip(&line), line);
        (self.emotion, self.instruct_prompt) = (s.emotion.id().into(), s.instruct_prompt);
        self
    }

    pub fn style(&self) -> Style {
        Style { emotion: Emotion::of(&self.emotion).unwrap_or_default(), instruct_prompt: self.instruct_prompt.clone() }.cleaned()
    }

    /// Checked again by the PC that speaks it, whoever sent it.
    pub fn checked(mut self) -> Result<Self, String> {
        self.callsign = tidy(&self.callsign, 24);
        self.text = strip(&tidy(&self.text, MAX_LINE + 60));
        // What is said is what is shown, whoever sent it.
        self.tagged = tidy(&self.tagged, MAX_LINE + 100);
        if strip(&self.tagged) != self.text {
            self.tagged = self.text.clone();
        }
        self.fx = self.fx.cleaned();
        self.look = self.look.cleaned();
        let s = self.style();
        (self.emotion, self.instruct_prompt) = (s.emotion.id().into(), s.instruct_prompt);
        if kind(&self.kind).is_none() {
            self.kind.clear();
        }
        if self.text.is_empty() {
            return Err("There is nothing to say.".into());
        }
        if !scdash_tts::is_voice(&self.voice) {
            self.voice = "am_michael".into();
        }
        self.speed = if self.speed.is_finite() { self.speed.clamp(0.7, 1.4) } else { 1.0 };
        Ok(self)
    }
}

/// The samples of our own 16-bit WAV files (voice.rs), one channel.
pub fn samples(wav: &[u8]) -> (Vec<f32>, u32) {
    if wav.len() < 44 {
        return (Vec::new(), scdash_tts::SAMPLE_RATE as u32);
    }
    let rate = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
    (wav[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect(), rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ready_call_has_lines_for_every_character() {
        assert!(kinds().len() >= 12);
        for k in kinds() {
            assert!(!k.name.is_empty() && !k.means.is_empty());
            for (id, _, _) in crate::roleplay::CHARACTERS {
                let n = k.lines.iter().filter(|l| l.0 == letter(id)).count();
                assert!(n >= 2, "{} {id}", k.id);
            }
            for (_, l) in &k.lines {
                assert!(!l.chars().any(|c| c.is_ascii_digit() || "{}[]|".contains(c)), "{l}");
                assert_eq!(tidy(l, MAX_LINE), *l);
            }
        }
    }

    /// Telemetry must never reach a call (SDK licence §5): neither file may even look at the game.
    #[test]
    fn calls_cannot_see_the_game() {
        for src in [include_str!("radio.rs"), include_str!("server/radio.rs"), include_str!("discord_voice.rs"), include_str!("ears.rs"), include_str!("expressive.rs"), include_str!("radiofx.rs"), include_str!("shipsound.rs"), include_str!("server/radio/listening.rs"), include_str!("server/radio/hails.rs"), include_str!("hail.rs"), include_str!("farradio.rs"), include_str!("server/radio/private.rs")] {
            let code = src.split("#[cfg(test)]").next().unwrap();
            for word in ["last_frame", "\"frame\"", "/vehicle", "/actor", "subscribe()", "app.nav", "app.source", "recap", "tray_lines"] {
                assert!(!code.contains(word), "{word}");
            }
        }
    }

    #[test]
    fn an_own_picture_is_shared_only_with_a_yes() {
        let mut s = Settings { look: Look { line: " Terran  Colonial Forces ".into(), image: "../../config".into() }, ..Default::default() };
        s.station.on = true;
        let mut s = s.cleaned().unwrap();
        assert_eq!(s.look, Look { line: "Terran Colonial Forces".into(), image: String::new() });
        s.look.image = "ab".repeat(16);
        let c = &s.calls[0];
        assert_eq!(s.sent(c, "Test.").unwrap().look, s.look);
        assert_eq!(s.answer(c, "Viper", None).unwrap().look, Look::default());
        assert_eq!(s.look.for_others(true), s.look);
        assert_eq!(s.look.for_others(false).image, "");
    }

    #[test]
    fn settings_are_cleaned() {
        let s = Settings::default().cleaned().unwrap();
        assert_eq!(s.out, Out::Me);
        assert!(s.calls.iter().all(|c| c.key.is_empty() && s.choices(c).unwrap().len() == 2));
        let mut s = Settings { callsign: "  Talon\n two {x} ".into(), ..Default::default() };
        s.calls = vec![Call { id: 1, lines: vec!["  hello   there ".into(), "".into()], ..Default::default() }, Call { id: 1, kind: "copy".into(), ..Default::default() }];
        let s = s.cleaned().unwrap();
        assert_eq!(s.callsign, "Talon two x");
        assert_eq!(s.calls[0].words, Words::Own);
        assert_eq!(s.calls[0].lines, ["hello there"]);
        assert_ne!(s.calls[0].id, s.calls[1].id);
        assert!(Settings { guild: "12/../x".into(), ..Default::default() }.cleaned().is_err());
        assert!(Settings { voice: "nobody".into(), ..Default::default() }.cleaned().is_err());
    }

    #[test]
    fn says_who_calls_whom() {
        let mut s = Settings { callsign: "Talon two".into(), to: "all wings".into(), ..Default::default() };
        assert_eq!(s.spoken("Copy that."), "All wings, this is Talon two. Copy that.");
        s.to.clear();
        assert_eq!(s.spoken("Copy that."), "Talon two here. Copy that.");
        s.sign = false;
        assert_eq!(s.spoken("Copy that."), "Copy that.");
    }

    #[test]
    fn the_station_answers_what_was_called() {
        let mut s = Settings { callsign: "Talon two".into(), ..Default::default() };
        for id in kinds().iter().map(|k| k.id).chain(["any"]) {
            for role in ["command", "station"] {
                assert!(REPLIES.contains(&format!("[{id}]")), "{id}");
                let l = replies(id, role);
                assert!(l.len() >= 2 && l.iter().all(|t| *t == tidy(t, MAX_LINE) && !t.chars().any(|c| c.is_ascii_digit())), "{id} {role}");
            }
        }
        assert_eq!(s.answer(&s.calls[1], "Talon two", None), None);
        s.station.on = true;
        let a = s.answer(&s.calls[1], "talon two", None).unwrap();
        let named = |name: &str, role: &str| Station { name: name.into(), role: role.into(), ..Default::default() }.to_all();
        assert_eq!(named("Command", "command"), "All wings, this is Command:");
        assert_eq!(named("Terra Gateway", "station"), "All wings, this is Terra Gateway station:");
        assert_eq!(named("Area18 Control", "station"), "All wings, this is Area18 Control:");
        assert_eq!(named("Station", "station"), "All wings, this is the station:");
        assert!(a.text.starts_with("Talon two, Command. ") && replies("support", "command").iter().any(|l| a.text.ends_with(l.as_str())), "{}", a.text);
        let mut c = Call { name: "Bar call".into(), words: Words::Own, lines: vec!["Drinks!".into()], ..Default::default() };
        assert!(s.answers(&c) == replies("any", "command"));
        (c.reply, c.replies) = (Words::Own, vec!["First round is on you.".into()]);
        assert_eq!(s.answer(&c, "", None).unwrap().text, "Command here. First round is on you.");
        assert!(s.reply_prompt(&c, true).user.contains("Drinks!"));
        // An older VerseLink sends neither of the new fields.
        let old: Sent = serde_json::from_str(r#"{"callsign":"a","text":"b","voice":"am_michael","speed":1,"effect":true}"#).unwrap();
        assert!(old.kind.is_empty() && !old.said);
    }

    #[test]
    fn does_not_repeat_the_last_line() {
        let s = Settings::default();
        let c = &s.calls[0];
        let mut last = s.pick(c, None).unwrap();
        for _ in 0..20 {
            let now = s.pick(c, Some(&last)).unwrap();
            assert_ne!(now, last);
            last = now;
        }
        let one = Call { words: Words::Own, lines: vec!["Only one.".into()], ..Default::default() };
        assert_eq!(s.pick(&one, Some("Only one.")).unwrap(), "Only one.");
        assert!(s.pick(&Call { words: Words::Ai, ..Default::default() }, None).is_err());
    }

    #[test]
    fn ai_answers_become_lines() {
        assert_eq!(ai_lines("1. \"Help me out here!\"\n- Hull at 40 percent, help!\nAnyone out there"), ["Help me out here!", "Anyone out there."]);
        assert_eq!(ai_lines("Get over here now. I need you all!").len(), 2);
        let s = Settings { character: "own".into(), own: "an old pirate".into(), ..Default::default() };
        assert!(s.prompt(&s.calls[1], true).user.contains("an old pirate"));
    }

    #[test]
    fn ai_lines_bring_their_style() {
        let a = r#"[{"emotion":"urgent","instruct_prompt":"pilot under fire!","text":"[quick_breath] They are all over me!"},{"emotion":"happy","text":"I need help here."},{"emotion":"calm","instruct_prompt":"x","text":"Hull at 40 percent."}]"#;
        let l = acted_lines(a);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], ("[quick_breath] They are all over me!".into(), Some(Style { emotion: Emotion::Urgent, instruct_prompt: "pilot under fire".into() })));
        assert_eq!(l[1], ("I need help here.".into(), None));
        assert_eq!(acted_lines("Get over here now.\nI need you all!").len(), 2);

        let mut s = Settings::default();
        s.sign = false;
        let c = &mut s.calls[1];
        (c.words, c.ai) = (Words::Ai, vec![l[0].0.clone()]);
        c.styles.insert(l[0].0.clone(), l[0].1.clone().unwrap());
        c.styles.insert("gone".into(), Style::default());
        let mut s = s.cleaned().unwrap();
        assert_eq!(s.calls[1].styles.len(), 1);
        // The preset, unless the player lets the AI direct.
        let line = s.pick(&s.calls[1], None).unwrap();
        let x = s.sent(&s.calls[1], &line).unwrap();
        assert_eq!((x.text.as_str(), x.tagged.as_str(), x.emotion.as_str()), ("They are all over me!", "[quick_breath] They are all over me!", "tactical"));
        s.voicing.auto = true;
        let x = s.sent(&s.calls[1], &line).unwrap();
        assert_eq!((x.emotion.as_str(), x.instruct_prompt.as_str()), ("urgent", "pilot under fire"));
        assert_eq!(s.sent(&s.calls[5], "Heading home.").unwrap().emotion, "calm");
        // Nobody can have other words said than those that are shown.
        let x = Sent { tagged: "Something else.".into(), emotion: "odd".into(), instruct_prompt: "<|x|>".into(), ..x }.checked().unwrap();
        assert_eq!((x.tagged, x.emotion.as_str(), x.instruct_prompt.as_str()), (x.text, "tactical", "x"));
    }
}
