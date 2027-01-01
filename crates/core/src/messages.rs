//! What the copilot says for each alert, and the player's own wording for it. The player's texts
//! are only spoken and shown on this PC; a word in {curly brackets} is filled in when it's said.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicUsize, Ordering},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Longest text the player can enter for one alert.
pub const MAX_TEXT: usize = 300;

pub struct Message {
    pub id: &'static str,
    /// The alert switch it belongs to (a field of AlertSettings).
    pub group: &'static str,
    pub when: &'static str,
    /// Several wordings can stand side by side with | between them: they take turns.
    pub text: &'static str,
    /// Words that get filled in, with an example of each.
    pub vars: &'static [(&'static str, &'static str)],
}

const fn m(id: &'static str, group: &'static str, when: &'static str, text: &'static str, vars: &'static [(&'static str, &'static str)]) -> Message {
    Message { id, group, when, text, vars }
}

pub const MESSAGES: &[Message] = &[
    m("fire", "combat", "Your ship is hit, first time after a calm", "Taking fire.", &[]),
    m("fire_side", "combat", "The same, when one shield side shows where", "Taking fire from {side}.", &[("side", "the left")]),
    m("hit_foot", "combat", "You're hit on foot, first time after a calm", "You're taking damage. Health at {health}.", &[("health", "62 percent")]),
    m("missile", "combat", "Missile warning light", "Missile incoming. {countermeasures}", &[("countermeasures", "24 decoys and 16 noise left.")]),
    m("heal", "vitals", "Your health stopped dropping after a fight", "It's calm now. Your health is at {health}. Heal yourself.", &[("health", "35 percent")]),
    m("health_low", "vitals", "Health critical", "Health critical.", &[]),
    m("oxygen_low", "vitals", "Oxygen low", "Oxygen low.", &[]),
    m("food_low", "vitals", "Food low", "Food low. Eat something soon.", &[]),
    m("water_low", "vitals", "Water low", "Water low. Drink something soon.", &[]),
    m("downed", "vitals", "You go down", "You're down. Call for a medic.", &[]),
    m("respawn", "vitals", "You respawn", "Welcome back.", &[]),
    m("hull_low", "ship", "Hull low", "Hull at {hull}.", &[("hull", "48 percent")]),
    m("hull_critical", "ship", "Hull critical", "Hull critical, {hull}.", &[("hull", "21 percent")]),
    m("shields_down", "shieldAlerts", "All shields down", "Shields down.", &[]),
    m("shield_down", "shieldAlerts", "One shield side down", "{side} shield down.", &[("side", "Left")]),
    m("shields_low", "shieldAlerts", "All shields together low", "Shields at {shield}.", &[("shield", "38 percent")]),
    m("shields_back", "shieldAlerts", "Shields have recovered after a warning", "Shields back up.", &[]),
    m("shield_low", "shieldAlerts", "One shield side low", "{side} shield at {shield}.", &[("side", "Left"), ("shield", "20 percent")]),
    m("preflight", "preflight", "Takeoff with something not right", "Check before you go: {problems}.", &[("problems", "doors open, shields off")]),
    m("service", "service", "You land and the ship needs something", "While you're down: {needs}.", &[("needs", "repair the hull, it's at 71 percent, and restock decoys, 3 left")]),
    m("gear", "preflight", "Flying fast with the landing gear out", "Your landing gear is still down.", &[]),
    m("gforce", "gforce", "Very high G-force held, close to a blackout", "Ease off, {g} G. You may black out.", &[("g", "10")]),
    m("helmet", "helmet", "Nothing to breathe and oxygen dropping", "Check your helmet. You can't breathe here and your oxygen is dropping.", &[]),
    m("air_safe", "air", "The air is breathable and safe", "The air is breathable here, {temperature}. It's safe without a helmet.", &[("temperature", "18 degrees")]),
    m("air_careful", "air", "Breathable, but very cold, hot or radiation", "Be careful: the air is breathable, but {danger}.", &[("danger", "it's very cold, -40 degrees")]),
    m("air_none", "air", "You can't breathe here", "Be careful: you can't breathe here. Keep your helmet on.", &[]),
    m("air_none_careful", "air", "You can't breathe, and it's cold, hot or radiation", "Be careful: you can't breathe here, and {danger}. Keep your helmet on.", &[("danger", "there's radiation")]),
    m("quantum_start", "quantum", "Quantum travel starts", "Quantum travel to {place}. Arrival in {time}.", &[("place", "Daymar"), ("time", "2 minutes 10 seconds")]),
    m("quantum_start_no_time", "quantum", "The same, when the game gives no time", "Quantum travel to {place}.", &[("place", "Daymar")]),
    m("quantum_soon", "quantum", "Shortly before arrival", "{time} to arrival.", &[("time", "30 seconds")]),
    m("quantum_end", "quantum", "Quantum travel ends", "Arrived at {place}.", &[("place", "Daymar")]),
    m("new_place", "quantum", "You reach a place that isn't on your map yet", "New place: {place}. Type slash show location to put it on your map.", &[("place", "Everus Harbor")]),
    m("jump_height", "jumpHeight", "You climb past the height the quantum drive needs", "High enough to jump. {drive}", &[("drive", "The quantum drive is off.")]),
    m("cut_near", "approach", "Nearing your marker in space", "Nearing {place}. Cut the engines in {time}.", &[("place", "Rock field"), ("time", "10 seconds")]),
    m("cut_count", "approach", "The countdown, 5 to 1", "{n}", &[("n", "5")]),
    m("cut_now", "approach", "The moment to do it", "Cut engines now.", &[]),
    m("lag_server", "lag", "The server is slow", "The lag is the server, not your PC. It has run at about {updates} updates a second for {time}.", &[("updates", "6"), ("time", "5 minutes")]),
    m("lag_network", "lag", "Your connection is slow", "The lag is your connection, not your PC. It has been slow for {time}.", &[("time", "5 minutes")]),
    m("kill", "cheers", "A kill objective counts up", "Another one bites the dust! {done} of {total}. | Target down. {done} of {total}. | Splash one! {done} of {total}. | Scratch one. {done} of {total}. | Good kill. {done} of {total}. | That's one less. {done} of {total}.", &[("done", "3"), ("total", "5")]),
    m("kill_all", "cheers", "The last one of a kill objective", "That's all {total}. Objective clear, nice shooting!", &[("total", "5")]),
    m("kill_called", "killWords", "You call out a kill", "Nice one, keep it up. | Good work, keep going. | That's the way. | Clean work. | Nicely done. | Keep them coming.", &[]),
    m("clip_offer", "killWords", "Offering to save a clip", "To keep that on video, {how}.", &[("how", "say save clip")]),
    m("objective_done", "cheers", "Objectives are done (summary)", "{objectives} completed in {time}.", &[("objectives", "3 objectives"), ("time", "12 minutes")]),
    m("contract_done", "cheers", "A contract's objectives are all done", "Contract complete: {objectives} in {time}. Good work!", &[("objectives", "4 objectives"), ("time", "18 minutes")]),
    m("contracts_done", "cheers", "Several contracts are done (summary)", "{contracts} complete, {objectives} in {time}. Good work!", &[("contracts", "3 contracts"), ("objectives", "9 objectives"), ("time", "50 minutes")]),
    m("payment", "cheers", "Money comes in", "Payment received: plus {amount} aUEC.", &[("amount", "48000")]),
    m("objective_new", "contracts", "A new objective", "New objective: {objective}", &[("objective", "Go to Ruin Station")]),
];

fn find(id: &str) -> Option<&'static Message> {
    MESSAGES.iter().find(|x| x.id == id)
}

/// The player's changes. Alerts that aren't in here speak the standard text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wording {
    pub texts: BTreeMap<String, String>,
    /// Alerts the player silenced one by one.
    pub muted: BTreeSet<String>,
}

impl Wording {
    /// The words for this alert, or None when it's silenced.
    pub fn line(&self, id: &str, vars: &[(&str, &str)]) -> Option<String> {
        static TURN: AtomicUsize = AtomicUsize::new(0);
        if self.muted.contains(id) {
            return None;
        }
        let standard = find(id)?.text;
        let text = self.texts.get(id).map(String::as_str).unwrap_or(standard);
        let ways: Vec<&str> = text.split('|').map(str::trim).filter(|w| !w.is_empty()).collect();
        let way = match ways.len() {
            0 => return None,
            1 => ways[0],
            n => ways[TURN.fetch_add(1, Ordering::Relaxed) % n],
        };
        Some(fill(way, vars)).filter(|l| !l.is_empty())
    }

    pub fn say(&self, out: &mut Vec<String>, id: &str, vars: &[(&str, &str)]) {
        out.extend(self.line(id, vars));
    }

    /// What may be saved: known alerts only, one line each, and nothing that equals the standard text.
    pub fn cleaned(&self) -> Result<Wording, String> {
        let mut texts = BTreeMap::new();
        for (id, t) in &self.texts {
            let Some(m) = find(id) else { continue };
            let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
            if t.chars().count() > MAX_TEXT {
                return Err(format!("That text is too long ({MAX_TEXT} characters at most)."));
            }
            if t.split('|').any(|w| !w.trim().is_empty()) && t != m.text {
                texts.insert(id.clone(), t);
            }
        }
        Ok(Wording { texts, muted: self.muted.iter().filter(|id| find(id).is_some()).cloned().collect() })
    }
}

/// Puts the values in. A value the game didn't give leaves no gap (", {temperature}" goes away),
/// and brackets that mean nothing are dropped instead of read aloud.
fn fill(text: &str, vars: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len() + 24);
    let mut rest = text;
    while let Some(a) = rest.find('{') {
        out.push_str(&rest[..a]);
        rest = &rest[a + 1..];
        let Some(b) = rest.find('}') else { break };
        let name = rest[..b].trim().to_lowercase();
        rest = &rest[b + 1..];
        match vars.iter().find(|(k, v)| *k == name && !v.is_empty()) {
            Some((_, v)) => out.push_str(v),
            None => out.truncate(out.trim_end_matches([' ', ',']).len()),
        }
    }
    out.push_str(rest);
    out.trim().to_owned()
}

/// The list the Copilot page edits.
pub fn catalog() -> Value {
    MESSAGES
        .iter()
        .map(|m| json!({ "id": m.id, "group": m.group, "when": m.when, "text": m.text, "vars": m.vars.iter().map(|(k, v)| json!({ "name": k, "example": v })).collect::<Vec<_>>() }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_words_take_the_place_of_the_standard_ones() {
        let mut w = Wording::default();
        assert_eq!(w.line("hull_low", &[("hull", "48 percent")]).unwrap(), "Hull at 48 percent.");
        w.texts.insert("hull_low".into(), "Pilot, only {HULL} hull {nonsense} left!".into());
        assert_eq!(w.line("hull_low", &[("hull", "48 percent")]).unwrap(), "Pilot, only 48 percent hull left!");
        w.muted.insert("hull_low".into());
        assert_eq!(w.line("hull_low", &[("hull", "48 percent")]), None);
        assert_eq!(w.line("air_safe", &[("temperature", "")]).unwrap(), "The air is breathable here. It's safe without a helmet.");
        w.texts.insert("missile".into(), "Break! | Missile!".into());
        let said: BTreeSet<String> = (0..40).filter_map(|_| w.line("missile", &[])).collect();
        assert!(said.contains("Break!") && said.contains("Missile!") && said.len() == 2, "{said:?}");
    }

    #[test]
    fn only_real_changes_are_saved() {
        let mut w = Wording::default();
        for (id, t) in [("missile", " Missile   incoming.  {countermeasures} "), ("gear", "  "), ("made_up", "x"), ("fire", "We're\nhit!")] {
            w.texts.insert(id.into(), t.into());
        }
        w.muted.extend(["gear".to_owned(), "made_up".to_owned()]);
        let c = w.cleaned().unwrap();
        assert_eq!(c.texts, BTreeMap::from([("fire".to_owned(), "We're hit!".to_owned())]));
        assert_eq!(c.muted, BTreeSet::from(["gear".to_owned()]));
        w.texts.insert("fire".into(), "a".repeat(MAX_TEXT + 1));
        assert!(w.cleaned().is_err());
    }

    #[test]
    fn every_bracket_in_a_standard_text_is_known() {
        for m in MESSAGES {
            let ex: Vec<(&str, &str)> = m.vars.to_vec();
            assert!(m.text.chars().count() <= MAX_TEXT, "{}", m.id);
            for w in m.text.split('|') {
                assert_eq!(w.matches('{').count(), m.vars.len(), "{}", m.id);
                assert!(ex.iter().all(|(k, _)| w.contains(&format!("{{{k}}}"))), "{}", m.id);
            }
        }
    }
}
