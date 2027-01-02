//! Trading: the list of prices, what the player carries, where it sells best, runs worth flying, and
//! what the player says about it. The sums are done here, so that no AI can make up a price.
//!
//! Prices come from UEX as one whole list and are searched on this PC: UEX never learns which place,
//! ship or cargo it is about.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const DAY: i64 = 86_400;
/// Prices older than this don't decide where to go, in days: selling, and buying for a run.
const OLD_SELL: i64 = 14;
const OLD_RUN: i64 = 8;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Good {
    pub id: u32,
    pub name: String,
    pub kind: String,
    pub illegal: bool,
}

/// A place with one or more shops: a city, a station or an outpost.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub system: String,
    pub planet: String,
    pub moon: String,
    orbit: u32,
    pub gate: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Offer {
    good: u32,
    place: usize,
    /// The shop there, as UEX calls it.
    shop: String,
    /// 0: not for sale there, or not bought there.
    buy: f64,
    sell: f64,
    /// What players last saw on the shelf (buying), or what it would still take (selling). 0: not reported.
    stock: f64,
    wants: f64,
    usual: f64,
    /// When the price was seen, seconds since 1970.
    at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Market {
    pub goods: Vec<Good>,
    pub places: Vec<Place>,
    offers: Vec<Offer>,
    /// Between two orbits, in millions of kilometres.
    far: Vec<(u32, u32, f64)>,
    ships: Vec<(String, f64)>,
    pub at: i64,
}

fn text(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_owned()
}
fn number(v: &Value, k: &str) -> f64 {
    v[k].as_f64().or_else(|| v[k].as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0)
}
fn yes(v: &Value, k: &str) -> bool {
    number(v, k) > 0.0
}
/// Letters and digits only, to compare names.
pub fn key(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Something the player wants to get rid of: which good, and how many SCU.
pub type Load = (u32, f64);

impl Market {
    /// From UEX's own lists. `far`: orbits_distances of every star system.
    pub fn build(goods: &Value, terminals: &Value, prices: &Value, ships: &Value, far: &[Value], now: i64) -> Self {
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let mut m = Market { at: now, ..Default::default() };
        m.goods = list(goods).iter().filter(|g| yes(g, "is_buyable") || yes(g, "is_sellable")).map(|g| Good { id: number(g, "id") as u32, name: text(g, "name"), kind: text(g, "kind"), illegal: yes(g, "is_illegal") }).collect();
        m.goods.sort_by(|a, b| a.name.cmp(&b.name));
        let mut of: HashMap<u32, usize> = HashMap::new();
        let mut known: HashMap<(String, String), usize> = HashMap::new();
        for t in list(terminals) {
            if t["is_available_live"].as_i64() == Some(0) {
                continue;
            }
            let name = Some(text(&t, "displayname")).filter(|n| !n.is_empty()).unwrap_or_else(|| text(&t, "name"));
            let (system, orbit) = (text(&t, "star_system_name"), text(&t, "orbit_name"));
            let i = *known.entry((system.clone(), key(&name))).or_insert_with(|| {
                let planet = Some(text(&t, "planet_name")).filter(|p| !p.is_empty()).unwrap_or_else(|| if orbit == "Delamar" { orbit.clone() } else { String::new() });
                m.places.push(Place { name, system, planet: planet.replace("MicroTech", "microTech"), moon: text(&t, "moon_name"), orbit: number(&t, "id_orbit") as u32, gate: orbit.contains("Gateway") });
                m.places.len() - 1
            });
            of.insert(number(&t, "id") as u32, i);
        }
        for p in list(prices) {
            let Some(place) = of.get(&(number(&p, "id_terminal") as u32)) else { continue };
            let (buy, sell) = (number(&p, "price_buy"), number(&p, "price_sell"));
            if buy <= 0.0 && sell <= 0.0 {
                continue;
            }
            m.offers.push(Offer { good: number(&p, "id_commodity") as u32, place: *place, shop: text(&p, "terminal_name"), buy, sell, stock: number(&p, "scu_buy"), wants: number(&p, "scu_sell"), usual: number(&p, "scu_sell_avg"), at: number(&p, "date_modified") as i64 });
        }
        for d in far.iter().flat_map(list) {
            m.far.push((number(&d, "id_orbit_origin") as u32, number(&d, "id_orbit_destination") as u32, number(&d, "distance")));
        }
        m.ships = list(ships).iter().map(|s| (text(s, "name_full"), number(s, "scu"))).filter(|s| s.1 > 0.0).collect();
        m
    }

    pub fn good(&self, id: u32) -> Option<&Good> {
        self.goods.iter().find(|g| g.id == id)
    }
    fn name(&self, id: u32) -> &str {
        self.good(id).map_or("?", |g| &g.name)
    }
    fn far(&self, a: usize, b: usize) -> Option<f64> {
        let (a, b) = (self.places[a].orbit, self.places[b].orbit);
        if a == b && a != 0 {
            return Some(0.0);
        }
        self.far.iter().find(|f| (f.0, f.1) == (a, b) || (f.1, f.0) == (a, b)).map(|f| f.2)
    }
    pub fn place(&self, i: usize) -> Value {
        let p = &self.places[i];
        json!({ "i": i, "name": p.name, "system": p.system, "planet": p.planet, "moon": p.moon, "gate": p.gate })
    }
    pub fn systems(&self) -> Vec<&str> {
        let mut s: Vec<&str> = self.places.iter().map(|p| p.system.as_str()).collect();
        s.sort_unstable();
        s.dedup();
        s
    }

    /// One SCU of it at this place, to buy and to sell.
    pub fn cost(&self, place: usize, good: u32) -> Option<f64> {
        self.offers.iter().filter(|o| o.place == place && o.good == good && o.buy > 0.0).map(|o| o.buy).min_by(f64::total_cmp)
    }
    pub fn pays(&self, place: usize, good: u32) -> Option<f64> {
        self.offers.iter().filter(|o| o.place == place && o.good == good && o.sell > 0.0).map(|o| o.sell).max_by(f64::total_cmp)
    }

    /// The best offer for each place that takes this good.
    fn buyers(&self, good: u32, system: &str) -> Vec<&Offer> {
        let mut best: BTreeMap<usize, &Offer> = BTreeMap::new();
        for o in self.offers.iter().filter(|o| o.good == good && o.sell > 0.0 && (self.at - o.at) < OLD_SELL * DAY && (system.is_empty() || self.places[o.place].system == system)) {
            best.entry(o.place).and_modify(|b| if o.sell > b.sell { *b = o }).or_insert(o);
        }
        best.into_values().collect()
    }

    /// Places to sell `loads`, the one that pays the most for all of it first. A place takes no more than what
    /// players last saw it ask for, where that is known.
    pub fn stops(&self, loads: &[Load], system: &str) -> Vec<Stop> {
        let mut by: BTreeMap<usize, Stop> = BTreeMap::new();
        for (good, scu) in loads {
            for o in self.buyers(*good, system) {
                let takes = if o.wants > 0.0 { o.wants.min(*scu) } else { *scu };
                let s = by.entry(o.place).or_insert_with(|| Stop { place: o.place, ..Default::default() });
                s.get += takes * o.sell;
                s.items.push(Sale { good: *good, scu: takes, price: o.sell, shop: o.shop.clone(), short: takes < *scu, at: o.at });
            }
        }
        let mut v: Vec<Stop> = by.into_values().collect();
        v.sort_by(|a, b| b.get.total_cmp(&a.get));
        v
    }

    /// Each good at the place that pays the most for it, in as few stops as that takes.
    pub fn split(&self, loads: &[Load], system: &str) -> Vec<Stop> {
        let mut by: BTreeMap<usize, Stop> = BTreeMap::new();
        for (good, scu) in loads {
            let worth = |o: &Offer| (if o.wants > 0.0 { o.wants.min(*scu) } else { *scu }) * o.sell;
            let Some(o) = self.buyers(*good, system).into_iter().max_by(|a, b| worth(a).total_cmp(&worth(b))) else { continue };
            let takes = worth(o) / o.sell;
            let s = by.entry(o.place).or_insert_with(|| Stop { place: o.place, ..Default::default() });
            s.get += worth(o);
            s.items.push(Sale { good: *good, scu: takes, price: o.sell, shop: o.shop.clone(), short: takes < *scu, at: o.at });
        }
        let mut v: Vec<Stop> = by.into_values().collect();
        v.sort_by(|a, b| b.get.total_cmp(&a.get));
        v
    }

    /// The best run for each good, the one with the most profit first.
    pub fn runs(&self, w: &Wish) -> Vec<Run> {
        let fresh = |o: &&Offer| (self.at - o.at) < OLD_RUN * DAY;
        let mut best: HashMap<u32, Run> = HashMap::new();
        let mut sells: HashMap<u32, Vec<&Offer>> = HashMap::new();
        for o in self.offers.iter().filter(fresh).filter(|o| o.sell > 0.0) {
            sells.entry(o.good).or_default().push(o);
        }
        for b in self.offers.iter().filter(fresh).filter(|o| o.buy > 0.0 && o.stock > 0.0) {
            let from = &self.places[b.place];
            if (!w.system.is_empty() && from.system != w.system) || w.from.is_some_and(|p| p != b.place) || (w.legal && self.good(b.good).is_none_or(|g| g.illegal)) {
                continue;
            }
            for s in sells.get(&b.good).into_iter().flatten() {
                if (w.one && self.places[s.place].system != from.system) || s.place == b.place {
                    continue;
                }
                let margin = s.sell - b.buy;
                let wants = if s.wants > 0.0 { s.wants } else { s.usual };
                let money = w.money.map_or(f64::MAX, |m| (m / b.buy).floor());
                let scu = w.scu.min(b.stock).min(wants).min(money).floor();
                if margin <= 0.0 || scu < 1.0 {
                    continue;
                }
                let limit = if scu >= w.scu { "" } else if scu >= money { "money" } else if scu >= b.stock { "stock" } else { "wants" };
                let r = Run { good: b.good, from: b.place, to: s.place, scu, buy: b.buy, sell: s.sell, buy_shop: b.shop.clone(), sell_shop: s.shop.clone(), limit, at: b.at.min(s.at), at_new: b.at.max(s.at) };
                if best.get(&b.good).is_none_or(|o| r.profit() > o.profit()) {
                    best.insert(b.good, r);
                }
            }
        }
        let mut v: Vec<Run> = best.into_values().collect();
        v.sort_by(|a, b| b.profit().total_cmp(&a.profit()));
        v.truncate(30);
        v
    }

    /// How many SCU the ship holds, by the name the game gives it.
    pub fn hold_of(&self, ship: &str, maker: &str) -> Option<f64> {
        let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        let maker = words(maker);
        let want: Vec<String> = words(ship).into_iter().filter(|w| !maker.contains(w)).collect();
        if want.is_empty() {
            return None;
        }
        self.ships.iter().filter_map(|(n, scu)| {
            let have = words(n);
            want.iter().all(|w| have.contains(w)).then_some((have.len(), *scu))
        }).min_by_key(|s| s.0).map(|s| s.1)
    }

    /// The place the game says the player is at: `names` from the star system inwards.
    pub fn here(&self, names: &[String]) -> Option<usize> {
        let keys: Vec<String> = names.iter().map(|n| key(n)).filter(|k| k.len() > 3).collect();
        let fits = |a: &str, b: &str| a == b || (a.len() > 5 && b.contains(a)) || (b.len() > 5 && a.contains(b));
        keys.iter().rev().find_map(|k| {
            self.places.iter().position(|p| {
                let n = key(&p.name);
                // A station at a Lagrange point, by its short name: MIC-L1.
                let short = n.get(..5).filter(|s| s.as_bytes()[3] == b'l' && s.as_bytes()[4].is_ascii_digit());
                (fits(k, &n) || short.is_some_and(|s| k.starts_with(s))) && (!p.gate || keys.iter().any(|s| *s == key(&p.system)))
            })
        })
    }

    /// For the page: every good with its lowest price to buy and the highest to sell.
    pub fn list(&self, system: &str) -> Vec<Value> {
        let mut ends: HashMap<u32, (f64, f64)> = HashMap::new();
        for o in self.offers.iter().filter(|o| system.is_empty() || self.places[o.place].system == system) {
            let e = ends.entry(o.good).or_insert((0.0, 0.0));
            if o.buy > 0.0 && (e.0 == 0.0 || o.buy < e.0) {
                e.0 = o.buy;
            }
            e.1 = e.1.max(o.sell);
        }
        self.goods.iter().map(|g| {
            let e = ends.get(&g.id).copied().unwrap_or_default();
            json!({ "id": g.id, "name": g.name, "kind": g.kind, "illegal": g.illegal, "buy": e.0, "sell": e.1 })
        }).collect()
    }

    /// Every price of one good.
    pub fn prices(&self, good: u32, system: &str) -> Value {
        let row = |o: &Offer| {
            let mut p = self.place(o.place);
            p["shop"] = json!(o.shop);
            p["at"] = json!(o.at);
            p
        };
        let of = || self.offers.iter().filter(|o| o.good == good && (system.is_empty() || self.places[o.place].system == system));
        let mut buy: Vec<&Offer> = of().filter(|o| o.buy > 0.0).collect();
        buy.sort_by(|a, b| a.buy.total_cmp(&b.buy));
        let mut sell: Vec<&Offer> = of().filter(|o| o.sell > 0.0).collect();
        sell.sort_by(|a, b| b.sell.total_cmp(&a.sell));
        json!({
            "id": good, "name": self.name(good), "kind": self.good(good).map(|g| &g.kind), "illegal": self.good(good).is_some_and(|g| g.illegal),
            "buy": buy.iter().map(|o| { let mut v = row(o); v["price"] = json!(o.buy); v["stock"] = json!(o.stock); v }).collect::<Vec<_>>(),
            "sell": sell.iter().map(|o| { let mut v = row(o); v["price"] = json!(o.sell); v["wants"] = json!(o.wants); v["usual"] = json!(o.usual); v }).collect::<Vec<_>>(),
        })
    }

    pub fn stop_view(&self, s: &Stop) -> Value {
        let mut v = self.place(s.place);
        v["get"] = json!(s.get.round());
        v["items"] = s.items.iter().map(|i| json!({ "id": i.good, "name": self.name(i.good), "scu": i.scu, "price": i.price, "get": (i.scu * i.price).round(), "shop": i.shop, "short": i.short, "at": i.at })).collect();
        v
    }
    pub fn run_view(&self, r: &Run) -> Value {
        json!({ "id": r.good, "name": self.name(r.good), "scu": r.scu, "from": self.place(r.from), "to": self.place(r.to), "buy": r.buy, "sell": r.sell, "buy_shop": r.buy_shop, "sell_shop": r.sell_shop,
            "cost": (r.scu * r.buy).round(), "get": (r.scu * r.sell).round(), "profit": r.profit().round(), "far": self.far(r.from, r.to), "limit": r.limit, "at": r.at, "at_new": r.at_new })
    }

    /// What the player may have bought for `spent` at this place: the best guess first.
    pub fn bought(&self, place: usize, spent: f64, hold: f64, expect: Option<u32>) -> Vec<Load> {
        let mut v: Vec<(f64, Load)> = self.offers.iter().filter(|o| o.place == place && o.buy > 0.0).filter_map(|o| {
            let n = spent / o.buy;
            let scu = n.round();
            let off = (n - scu).abs();
            let planned = expect == Some(o.good);
            // A large load always comes out near a whole number, so only a close hit counts.
            (scu >= 1.0 && scu <= hold && (off < 0.02 || (planned && off < 0.2 + scu * 0.12))).then_some((if planned { -1.0 } else { off }, (o.good, scu)))
        }).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.dedup_by_key(|x| x.1.0);
        // What the trip says needs no other guesses.
        v.truncate(if v.first().is_some_and(|x| x.0 < 0.0) { 1 } else { 3 });
        v.into_iter().map(|x| x.1).collect()
    }

    /// Which of the goods on board were sold here for `got`, if that fits.
    pub fn sold(&self, place: usize, got: f64, hold: &[Load]) -> Option<Vec<Load>> {
        let here: Vec<(u32, f64, f64)> = hold.iter().filter_map(|(g, scu)| self.offers.iter().filter(|o| o.place == place && o.good == *g && o.sell > 0.0).map(|o| o.sell).max_by(f64::total_cmp).map(|p| (*g, *scu, p))).take(10).collect();
        // All or some of the goods, whole; the closest sum wins.
        let whole = (1u32..1 << here.len()).map(|m| {
            let of: Vec<_> = here.iter().enumerate().filter(|(i, _)| m & (1 << i) != 0).map(|(_, x)| *x).collect();
            let sum: f64 = of.iter().map(|x| x.1 * x.2).sum();
            ((got - sum).abs() / sum, of)
        }).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|b| b.0 < 0.06);
        if let Some((_, of)) = whole {
            return Some(of.into_iter().map(|x| (x.0, x.1)).collect());
        }
        // Or a part of one.
        here.iter().filter_map(|(g, scu, p)| {
            let n = got / p;
            (n.round() >= 1.0 && n.round() < *scu && (n - n.round()).abs() < 0.02).then_some(((n - n.round()).abs(), (*g, n.round())))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| vec![b.1])
    }
}

#[derive(Debug, Clone, Default)]
pub struct Sale {
    pub good: u32,
    pub scu: f64,
    pub price: f64,
    shop: String,
    /// It takes less than the player has.
    pub short: bool,
    at: i64,
}
#[derive(Debug, Clone, Default)]
pub struct Stop {
    pub place: usize,
    pub get: f64,
    pub items: Vec<Sale>,
}

/// What the player looks for.
#[derive(Debug, Clone)]
pub struct Wish {
    pub scu: f64,
    pub money: Option<f64>,
    /// Buys in this star system, or exactly here.
    pub system: String,
    pub from: Option<usize>,
    /// Stays in one star system.
    pub one: bool,
    pub legal: bool,
}
#[derive(Debug, Clone)]
pub struct Run {
    pub good: u32,
    pub from: usize,
    pub to: usize,
    pub scu: f64,
    pub buy: f64,
    pub sell: f64,
    buy_shop: String,
    sell_shop: String,
    /// Why it isn't a full hold: "", "money", "stock" or "wants".
    limit: &'static str,
    at: i64,
    at_new: i64,
}
impl Run {
    pub fn profit(&self) -> f64 {
        self.scu * (self.sell - self.buy)
    }
}

// ---- what the player says

/// What is on board, and how it got there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u32,
    pub name: String,
    pub scu: f64,
    /// Paid for all of it; None: found.
    pub paid: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// Found or bought: each good, with its SCU if it was said.
    Got { bought: bool, goods: Vec<(u32, Option<f64>)> },
    /// Sold or gone: these goods, or everything.
    Gone { sold: bool, goods: Vec<(u32, Option<f64>)> },
    /// Where to sell these, or what is on board.
    WhereSell(Vec<(u32, Option<f64>)>),
    WhereBuy(u32),
    Price(u32),
    Run,
    Hold,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    W(String),
    N(f64),
}

fn small(w: &str) -> Option<f64> {
    const ONES: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    ONES.iter().position(|x| *x == w).map(|n| n as f64).or_else(|| TENS.iter().position(|x| *x == w).map(|n| (n as f64 + 2.0) * 10.0))
}

/// Words and numbers: "thirty-two" and "1,200" become one number each.
fn tokens(said: &str) -> Vec<Tok> {
    let t: String = said.to_lowercase().replace(['\'', '’'], "");
    let b: Vec<char> = t.chars().collect();
    let mut clean = String::new();
    for (i, c) in b.iter().enumerate() {
        let between = i > 0 && i + 1 < b.len() && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit();
        match c {
            ',' if between => {}
            '.' if between => clean.push('.'),
            c if c.is_alphanumeric() => {
                // "32scu"
                if i > 0 && c.is_alphabetic() && b[i - 1].is_ascii_digit() {
                    clean.push(' ');
                }
                clean.push(*c);
            }
            _ => clean.push(' '),
        }
    }
    let mut out: Vec<Tok> = Vec::new();
    // The number being said: what it is so far.
    let mut n: Option<f64> = None;
    let words: Vec<&str> = clean.split_whitespace().collect();
    for (i, w) in words.iter().enumerate() {
        let next = words.get(i + 1).copied().unwrap_or("");
        if *w == "a" && (next == "hundred" || next == "thousand" || next == "dozen") {
            n = Some(1.0);
            continue;
        }
        if let Some(x) = small(w) {
            n = Some(match n {
                Some(o) if (o % 100.0 == 0.0 && o > 0.0) || (o % 10.0 == 0.0 && o % 100.0 >= 20.0 && x < 10.0) => o + x,
                Some(o) => { out.push(Tok::N(o)); x }
                None => x,
            });
            continue;
        }
        if let (Some(o), Some(f)) = (n, match *w { "hundred" => Some(100.0), "thousand" => Some(1000.0), "dozen" => Some(12.0), _ => None }) {
            n = Some(o * f);
            continue;
        }
        if *w == "and" && n.is_some_and(|o| o % 100.0 == 0.0) && small(next).is_some() {
            continue;
        }
        if let Some(o) = n.take() {
            out.push(Tok::N(o));
        }
        match w.parse::<f64>() {
            Ok(x) if matches!(next, "hundred" | "thousand") => n = Some(x),
            Ok(x) => out.push(Tok::N(x)),
            Err(_) => out.push(Tok::W((*w).to_owned())),
        }
    }
    out.extend(n.map(Tok::N));
    out
}

/// How a word sounds, roughly: the recogniser writes "lara night" for Laranite.
fn sound(s: &str) -> String {
    let mut t = key(s);
    for (a, b) in [("ght", "t"), ("igh", "i"), ("ph", "f"), ("ck", "k"), ("qu", "kw"), ("ee", "i"), ("ea", "i"), ("ie", "i"), ("ou", "u"), ("oo", "u"), ("y", "i"), ("z", "s"), ("c", "k"), ("x", "ks"), ("j", "g")] {
        t = t.replace(a, b);
    }
    let mut out = String::new();
    for c in t.chars() {
        if out.chars().last() != Some(c) {
            out.push(c);
        }
    }
    if out.len() > 3 && out.ends_with('e') {
        out.pop();
    }
    out
}

fn apart(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut was = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let new = (was + usize::from(a[i - 1] != b[j - 1])).min(row[j] + 1).min(row[j - 1] + 1);
            was = row[j];
            row[j] = new;
        }
    }
    row[b.len()]
}

/// Words that never name a good, however close they sound.
const PLAIN: &[&str] = &["sell", "sold", "cell", "buy", "bought", "found", "have", "got", "where", "what", "cargo", "hold", "ship", "trade", "route", "price", "the", "some", "and", "units", "scu", "boxes", "crates", "containers", "my", "of", "for", "can", "in", "on", "it", "is", "to", "best", "good", "run", "place", "all", "just", "a", "i", "we", "me", "this", "that", "with"];

impl Market {
    /// The goods named in what was said: (first word, one past the last, which).
    fn named(&self, t: &[Tok]) -> Vec<(usize, usize, u32)> {
        // "medical supplies", "gold ore"; and short ways to say some.
        let mut names: Vec<(String, String, u32)> = self.goods.iter().map(|g| (key(&g.name), sound(&g.name), g.id)).collect();
        for (say, name) in [("medical", "medicalsupplies"), ("meds", "medicalsupplies"), ("medical supply", "medicalsupplies"), ("aluminium", "aluminum"), ("quantanium", "quantainium"), ("agricultural", "agriculturalsupplies"), ("construction", "constructionmaterials"), ("rmc", "recycledmaterialcomposite"), ("spirits", "distilledspirits"), ("waste", "waste"), ("cm", "constructionmaterials")] {
            if let Some(id) = names.iter().find(|n| n.0 == name).map(|n| n.2) {
                names.push((key(say), sound(say), id));
            }
        }
        let mut out = Vec::new();
        let mut i = 0;
        while i < t.len() {
            let mut best: Option<(f64, usize, u32)> = None;
            for len in 1..=4.min(t.len() - i) {
                let Some(words) = t[i..i + len].iter().map(|x| if let Tok::W(w) = x { Some(w.as_str()) } else { None }).collect::<Option<Vec<_>>>() else { break };
                if PLAIN.contains(&words[0]) || PLAIN.contains(&words[len - 1]) {
                    continue;
                }
                let (k, s) = (key(&words.concat()), sound(&words.concat()));
                for (nk, ns, id) in &names {
                    let like = if k == *nk || k.strip_suffix('s') == Some(nk) {
                        1.0 + len as f64 * 0.01
                    } else if k.len() > 5 && ns.len() > 4 {
                        1.0 - apart(&s, ns) as f64 / s.chars().count().max(ns.chars().count()) as f64
                    } else {
                        0.0
                    };
                    if like >= 0.8 && best.is_none_or(|b| like > b.0) {
                        best = Some((like, len, *id));
                    }
                }
            }
            match best {
                Some((_, len, id)) => {
                    out.push((i, i + len, id));
                    i += len;
                }
                None => i += 1,
            }
        }
        out
    }

    /// Each good with the SCU said for it, before or after its name.
    fn loads(&self, t: &[Tok]) -> Vec<(u32, Option<f64>)> {
        let found = self.named(t);
        let amount = |part: &[Tok]| {
            let n: Vec<f64> = part.iter().filter_map(|x| if let Tok::N(n) = x { Some(*n) } else { None }).collect();
            let boxes = part.iter().any(|x| matches!(x, Tok::W(w) if w.starts_with("box") || w.starts_with("crate") || w.starts_with("container")));
            match n[..] {
                // "four boxes of eight SCU"
                [a, b] if boxes => Some(a * b),
                [.., x] => Some(x),
                [] => None,
            }.filter(|x| *x > 0.0 && *x < 100_000.0)
        };
        let first = found.first().is_some_and(|f| amount(&t[..f.0]).is_some());
        let mut out: Vec<(u32, Option<f64>)> = Vec::new();
        for (k, (a, b, id)) in found.iter().enumerate() {
            let part = if first { &t[if k == 0 { 0 } else { found[k - 1].1 }..*a] } else { &t[*b..found.get(k + 1).map_or(t.len(), |n| n.0)] };
            match out.iter_mut().find(|o| o.0 == *id) {
                Some(o) => o.1 = o.1.or(amount(part)),
                None => out.push((*id, amount(part))),
            }
        }
        out
    }

    /// What is said about trading, or None if it's about something else.
    pub fn hear(&self, said: &str) -> Option<Said> {
        let t = tokens(said);
        let words: Vec<&str> = t.iter().filter_map(|x| if let Tok::W(w) = x { Some(w.as_str()) } else { None }).collect();
        let line = format!(" {} ", words.join(" "));
        let has = |l: &[&str]| l.iter().any(|w| line.contains(&format!(" {w} ")));
        let goods = self.loads(&t);
        let asking = has(&["where", "wheres", "who", "what", "whats", "which", "how much"]) || said.trim_end().ends_with('?');
        let cargo = has(&["cargo", "hold", "load", "loot", "stuff", "goods"]);
        let first = words.iter().find(|w| !matches!(**w, "copilot" | "hey" | "ok" | "okay" | "computer" | "please" | "so" | "and" | "well")).copied().unwrap_or("");
        let unsure = matches!(first, "do" | "does" | "did" | "have" | "has" | "is" | "should" | "if");
        let got = has(&["found", "find", "picked up", "looted", "salvaged", "stole", "carrying", "carry", "loaded", "have", "got", "ive", "grabbed", "collected", "mined"]);
        let bought = has(&["bought", "purchased", "buying"]);
        // "I found 32 medical supplies, where can I sell them?" is both; told first, the answer says where.
        if !goods.is_empty() && !unsure && (bought || got) && (goods.iter().any(|g| g.1.is_some()) || !asking) && !has(&["where can i buy", "where do i buy", "want", "need"]) && !(has(&["sold"])) {
            return Some(Said::Got { bought, goods });
        }
        if has(&["i sold", "we sold", "just sold", "ive sold", "sold"]) && !asking && !unsure && (!goods.is_empty() || cargo || has(&["everything", "it", "all", "that", "them"])) {
            return Some(Said::Gone { sold: true, goods });
        }
        if !asking && ((has(&["clear", "empty", "reset"]) && has(&["cargo", "my hold", "the hold", "cargo list"])) || (has(&["lost", "dropped", "dumped", "remove", "delete", "jettisoned"]) && (!goods.is_empty() || has(&["cargo"])))) {
            return Some(Said::Gone { sold: false, goods });
        }
        if has(&["sell", "selling", "sells", "get rid of", "offload", "buys", "cell"]) && (!goods.is_empty() || cargo || has(&["it", "this", "that", "them", "these"])) && (asking || has(&["sell my", "best place", "find"])) {
            return Some(Said::WhereSell(goods));
        }
        if let [(g, _)] = goods[..] {
            if has(&["buy", "get", "cheapest"]) && asking {
                return Some(Said::WhereBuy(g));
            }
            if has(&["price", "prices", "cost", "worth", "how much"]) {
                return Some(Said::Price(g));
            }
        }
        if has(&["trade route", "trade routes", "trade run", "trading route", "trading routes", "trading run", "cargo run", "cargo route", "good run", "best run", "hauling route", "what should i buy", "what should i trade", "what can i trade", "what to buy", "what to trade", "best trade", "good trade", "make money"]) {
            return Some(Said::Run);
        }
        if goods.is_empty() && cargo && (asking || has(&["check", "read", "list", "tell me"])) && has(&["my cargo", "my hold", "the hold", "cargo hold", "my load", "what cargo", "cargo do i", "cargo have i"]) {
            return Some(Said::Hold);
        }
        None
    }
}

/// Whether it may be about trading at all, before the price list is asked for.
pub fn about(said: &str) -> bool {
    let line = format!(" {} ", tokens(said).iter().map(|t| if let Tok::W(w) = t { w.as_str() } else { "#" }).collect::<Vec<_>>().join(" "));
    let any = |l: &[&str]| l.iter().any(|w| line.contains(&format!(" {w} ")));
    any(&["sell", "sells", "sold", "selling", "bought", "buy", "buys", "cargo", "scu", "trade", "trading", "my hold", "the hold", "hauling route", "make money", "good run", "best run", "salvaged", "looted", "price", "prices", "worth"])
        || (any(&["found", "have", "got", "ive", "carrying", "carry", "loaded", "picked", "grabbed", "lost", "dropped", "mined", "collected"]) && line.split(' ').count() > 4)
}

/// A number alone, such as the answer to "How many SCU?".
pub fn amount(said: &str) -> Option<f64> {
    let t = tokens(said);
    let n: Vec<f64> = t.iter().filter_map(|x| if let Tok::N(n) = x { Some(*n) } else { None }).collect();
    match n[..] {
        [a, b] if t.len() > 3 => Some(a * b),
        [a] if t.len() <= 5 => Some(a),
        _ => None,
    }.filter(|x| *x > 0.0 && *x < 100_000.0)
}

// ---- what is kept

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    /// "buy" or "sell".
    pub act: String,
    pub place: Value,
    pub items: Vec<Item>,
    /// What it costs or brings.
    pub sum: f64,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trip {
    pub steps: Vec<Step>,
    pub at: usize,
    /// The arrival at this step was told.
    pub told: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub hold: Vec<Item>,
    pub trip: Option<Trip>,
    /// The ship sat in last, and holds the player typed themselves, by ship.
    pub ship: String,
    pub maker: String,
    pub own: BTreeMap<String, f64>,
    /// Asks after a change of the wallet at a shop.
    pub watch: bool,
}
impl Default for Saved {
    fn default() -> Self {
        Self { hold: Vec::new(), trip: None, ship: String::new(), maker: String::new(), own: BTreeMap::new(), watch: true }
    }
}

impl Saved {
    pub fn loads(&self) -> Vec<Load> {
        self.hold.iter().map(|i| (i.id, i.scu)).collect()
    }
    pub fn used(&self) -> f64 {
        self.hold.iter().map(|i| i.scu).sum()
    }
    /// More of a good; found and bought lots stay apart.
    pub fn add(&mut self, i: Item) {
        match self.hold.iter_mut().find(|h| h.id == i.id && h.paid.is_some() == i.paid.is_some()) {
            Some(h) => {
                h.scu += i.scu;
                h.paid = h.paid.zip(i.paid).map(|(a, b)| a + b);
            }
            None => self.hold.push(i),
        }
    }
    /// Takes `scu` of a good off, or all of it.
    pub fn take(&mut self, good: u32, scu: Option<f64>) {
        let mut left = scu.unwrap_or(f64::MAX);
        for h in self.hold.iter_mut().filter(|h| h.id == good) {
            let n = h.scu.min(left);
            h.paid = h.paid.map(|p| p * (h.scu - n) / h.scu.max(1e-9));
            h.scu -= n;
            left -= n;
        }
        self.hold.retain(|h| h.scu > 0.01);
    }
}

// ---- what is said back

/// 1234567 as "1,234,567".
pub fn money(n: f64) -> String {
    let s = format!("{}", n.round().abs() as i64);
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
/// To say aloud: three figures are enough.
pub fn about_money(n: f64) -> String {
    let p = 10f64.powi((n.abs().max(1.0).log10().floor() as i32 - 2).max(0));
    money((n / p).round() * p)
}
pub fn scu(n: f64) -> String {
    format!("{}", (n * 100.0).round() / 100.0)
}
/// "a, b and c"
pub fn and(l: &[String]) -> String {
    match l {
        [] => String::new(),
        [a] => a.clone(),
        [a @ .., z] => format!("{} and {z}", a.join(", ")),
    }
}
fn low(n: &str) -> String {
    n.to_lowercase()
}

impl Market {
    pub fn words(&self, l: &[Load]) -> String {
        and(&l.iter().map(|(g, n)| format!("{} {}", scu(*n), low(self.name(*g)))).collect::<Vec<_>>())
    }
    pub fn where_is(&self, i: usize) -> String {
        let p = &self.places[i];
        let on = if p.moon.is_empty() { &p.planet } else { &p.moon };
        if on.is_empty() || p.name.contains(on.as_str()) { p.name.clone() } else { format!("{}, {on}", p.name) }
    }

    /// "Lorville buys all of it, for about 1,680,000."
    pub fn say_sell(&self, loads: &[Load], system: &str) -> String {
        let mut stops = self.stops(loads, system);
        let mut lead = String::new();
        if stops.is_empty() && !system.is_empty() {
            stops = self.stops(loads, "");
            lead = format!("Nobody in {system} is known to buy it. ");
        }
        let Some(s) = stops.first() else { return format!("I know of no place that buys {} right now.", self.words(loads)) };
        let all = s.items.len() == loads.len() && s.items.iter().all(|i| !i.short);
        let what = match loads {
            _ if all && loads.len() == 1 => "it".to_owned(),
            _ if all => "all of it".to_owned(),
            _ => self.words(&s.items.iter().map(|i| (i.good, i.scu)).collect::<Vec<_>>()),
        };
        let system_too = if system.is_empty() || !lead.is_empty() { format!(", {}", self.places[s.place].system) } else { String::new() };
        let mut t = format!("{lead}Best is {}{system_too}: it buys {what} for about {} aUEC.", self.where_is(s.place), about_money(s.get));
        let split = self.split(loads, system);
        let more = split.iter().map(|x| x.get).sum::<f64>() - s.get;
        if split.len() > 1 && more > s.get * 0.03 {
            t += &format!(" {} stops would bring {} more.", split.len(), about_money(more));
        }
        t
    }
    pub fn say_run(&self, r: &Run) -> String {
        format!("Buy {} {} at {}, for about {}, and sell it at {}. That makes about {} profit.", scu(r.scu), low(self.name(r.good)), self.where_is(r.from), about_money(r.scu * r.buy), self.where_is(r.to), about_money(r.profit()))
    }
    pub fn say_buy(&self, good: u32, system: &str) -> String {
        let v = self.prices(good, system);
        let n = low(self.name(good));
        match v["buy"].get(0) {
            Some(b) => format!("The cheapest {n} is at {}, {} each.", self.where_is(b["i"].as_u64().unwrap_or(0) as usize), money(number(b, "price"))),
            None => format!("No shop {} is known to sell {n}.", if system.is_empty() { "anywhere".into() } else { format!("in {system}") }),
        }
    }
    pub fn say_price(&self, good: u32, system: &str) -> String {
        let v = self.prices(good, system);
        let n = low(self.name(good));
        let at = |k: &str| v[k].get(0).map(|b| (money(number(b, "price")), self.where_is(b["i"].as_u64().unwrap_or(0) as usize)));
        match (at("buy"), at("sell")) {
            (Some(b), Some(s)) => format!("One SCU of {n} costs from {} at {}, and sells for up to {} at {}.", b.0, b.1, s.0, s.1),
            (None, Some(s)) => format!("One SCU of {n} sells for up to {} at {}.", s.0, s.1),
            (Some(b), None) => format!("One SCU of {n} costs from {} at {}.", b.0, b.1),
            _ => format!("I have no price for {n}."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn market() -> Market {
        let g = |id: u32, n: &str, ill: i32| json!({ "id": id, "name": n, "kind": "Metal", "is_buyable": 1, "is_sellable": 1, "is_illegal": ill });
        let t = |id: u32, n: &str, sys: &str, planet: &str, orbit: u32, orb: &str| json!({ "id": id, "displayname": n, "star_system_name": sys, "planet_name": planet, "id_orbit": orbit, "orbit_name": orb, "is_available_live": 1 });
        let p = |g: u32, t: u32, buy: i64, sell: i64, stock: i64, wants: i64, avg: i64, days: i64| json!({ "id_commodity": g, "id_terminal": t, "terminal_name": format!("T{t}"), "price_buy": buy, "price_sell": sell, "scu_buy": stock, "scu_sell": wants, "scu_sell_avg": avg, "scu_sell_stock": 0, "date_modified": NOW - days * DAY });
        Market::build(
            &json!([g(1, "Gold", 0), g(2, "Medical Supplies", 0), g(3, "Laranite", 0), g(4, "Gold (Ore)", 0), g(5, "Neon", 1), g(6, "Tungsten", 0), g(7, "Agricultural Supplies", 0), g(8, "Quantainium (Raw)", 0), g(9, "Tin", 0)]),
            &json!([t(1, "Lorville", "Stanton", "Hurston", 1, "Hurston"), t(2, "Area18", "Stanton", "ArcCorp", 2, "ArcCorp"), t(3, "Area18", "Stanton", "ArcCorp", 2, "ArcCorp"), t(4, "MIC-L1 Shallow Frontier Station", "Stanton", "MicroTech", 3, "microTech Lagrange Point 1"), t(5, "Nyx Gateway", "Stanton", "", 4, "Nyx Gateway (Stanton system)"), t(6, "Nyx Gateway", "Pyro", "", 5, "Nyx Gateway (Pyro system)")]),
            &json!([p(1, 1, 0, 30_000, 0, 0, 40, 0), p(2, 1, 0, 5_500, 0, 0, 90, 1), p(1, 2, 0, 31_000, 0, 7, 9, 2), p(2, 3, 0, 5_000, 0, 0, 0, 1), p(1, 4, 24_000, 0, 50, 0, 0, 1), p(2, 4, 3_343, 0, 400, 0, 0, 1), p(5, 4, 1_000, 0, 400, 0, 0, 1), p(5, 1, 0, 9_000, 0, 500, 0, 1), p(3, 6, 0, 9_000, 0, 500, 0, 1), p(3, 4, 7_000, 0, 500, 0, 0, 30)]),
            &json!([{ "name_full": "RSI Constellation Mk IV Taurus", "scu": 174 }, { "name_full": "Drake Cutlass Black", "scu": 46 }, { "name_full": "Drake Cutlass Black Best In Show Edition", "scu": 46 }, { "name_full": "Drake Cutlass Red", "scu": 12 }]),
            &[json!([{ "id_orbit_origin": 3, "id_orbit_destination": 1, "distance": "42" }])],
            NOW,
        )
    }

    #[test]
    fn the_best_stop_counts_what_a_shop_still_takes() {
        let m = market();
        let s = m.stops(&[(1, 24.0), (2, 32.0)], "Stanton");
        assert_eq!((m.places[s[0].place].name.as_str(), s[0].get), ("Lorville", 24.0 * 30_000.0 + 32.0 * 5_500.0));
        // Two shops of one city are one stop; of the gold it takes 7.
        assert_eq!((m.places[s[1].place].name.as_str(), s[1].get, s[1].items[0].short), ("Area18", 7.0 * 31_000.0 + 32.0 * 5_000.0, true));
        assert_eq!(m.split(&[(1, 5.0), (2, 32.0)], "Stanton").len(), 2);
        assert!(m.say_sell(&[(1, 24.0), (2, 32.0)], "Stanton").starts_with("Best is Lorville, Hurston: it buys all of it for about 896,000 aUEC."));
        assert!(m.say_sell(&[(3, 4.0)], "Stanton").starts_with("Nobody in Stanton is known to buy it. Best is Nyx Gateway, Pyro"));
    }

    #[test]
    fn runs_stay_within_hold_stock_money_and_law() {
        let m = market();
        let w = Wish { scu: 174.0, money: None, system: "Stanton".into(), from: None, one: true, legal: true };
        let r = m.runs(&w);
        assert_eq!(r.iter().map(|r| (r.good, r.scu, r.limit)).collect::<Vec<_>>(), [(1, 40.0, "wants"), (2, 90.0, "wants")]);
        assert_eq!((m.run_view(&r[0])["profit"].as_f64(), m.run_view(&r[0])["far"].as_f64()), (Some(240_000.0), Some(42.0)));
        assert_eq!(m.runs(&Wish { legal: false, ..w.clone() })[0].good, 5);
        let poor = m.runs(&Wish { money: Some(100_000.0), ..w.clone() });
        assert!(poor.iter().all(|r| r.scu * r.buy <= 100_000.0) && poor.iter().any(|r| r.limit == "money"));
        // A price from a month ago starts no run.
        assert!(!m.runs(&Wish { one: false, ..w }).iter().any(|r| r.good == 3));
    }

    #[test]
    fn understands_what_was_found_and_asked() {
        let m = market();
        let h = |s: &str| m.hear(s);
        let got = |bought, g: &[(u32, Option<f64>)]| Some(Said::Got { bought, goods: g.to_vec() });
        assert_eq!(h("I found 32 SCU of medical supplies and 24 gold"), got(false, &[(2, Some(32.0)), (1, Some(24.0))]));
        assert_eq!(h("Copilot, I found thirty-two medical supplies, where can I sell them?"), got(false, &[(2, Some(32.0))]));
        assert_eq!(h("I picked up four boxes of eight SCU lara night."), got(false, &[(3, Some(32.0))]));
        assert_eq!(h("I have gold 24, tungsten 16 scu"), got(false, &[(1, Some(24.0)), (6, Some(16.0))]));
        assert_eq!(h("I bought a hundred and twenty SCU of gold ore"), got(true, &[(4, Some(120.0))]));
        assert_eq!(h("I found some gold"), got(false, &[(1, None)]));
        assert_eq!(h("Where can I sell my cargo?"), Some(Said::WhereSell(vec![])));
        assert_eq!(h("where can i sell this"), Some(Said::WhereSell(vec![])));
        assert_eq!(h("Who buys laranite?"), Some(Said::WhereSell(vec![(3, None)])));
        assert_eq!(h("Where can I buy gold?"), Some(Said::WhereBuy(1)));
        assert_eq!(h("What's the price of tungsten"), Some(Said::Price(6)));
        assert_eq!(h("suggest me a good trade route"), Some(Said::Run));
        assert_eq!(h("What's in my hold?"), Some(Said::Hold));
        assert_eq!(h("I sold everything"), Some(Said::Gone { sold: true, goods: vec![] }));
        assert_eq!(h("I sold the gold"), Some(Said::Gone { sold: true, goods: vec![(1, None)] }));
        assert_eq!(h("clear my cargo"), Some(Said::Gone { sold: false, goods: vec![] }));
        for other in ["gear down", "I have to go", "I got two kills", "open the cargo bay", "I found a cave", "where am I", "hold position", "have we got enough fuel", "what is my shield strength", "save location", "I have a bad feeling about this", "what should I do now"] {
            assert_eq!(h(other), None, "{other}");
        }
        assert!(about("I found 32 gold") && about("where can I sell it") && !about("gear down") && !about("what's my fuel"));
        assert_eq!((amount("thirty two"), amount("32 SCU"), amount("gear down")), (Some(32.0), Some(32.0), None));
    }

    #[test]
    fn a_change_of_the_wallet_is_only_a_guess() {
        let m = market();
        assert_eq!(m.bought(2, 3_343.0 * 32.0, 174.0, None)[0], (2, 32.0));
        assert!(m.bought(2, 1_234.0, 174.0, None).is_empty());
        // Planned: also when the price moved a little.
        assert_eq!(m.bought(2, 24_500.0 * 10.0, 174.0, Some(1))[0].0, 1);
        let hold = [(1, 24.0), (2, 32.0)];
        assert_eq!(m.sold(0, 720_000.0, &hold), Some(vec![(1, 24.0)]));
        assert_eq!(m.sold(0, 896_000.0, &hold), Some(hold.to_vec()));
        assert_eq!(m.sold(0, 5_500.0 * 8.0, &hold), Some(vec![(2, 8.0)]));
        assert_eq!(m.sold(0, 48_123.0, &hold), None, "a reward");
    }

    #[test]
    fn finds_the_ship_and_the_place_by_the_games_names() {
        let m = market();
        assert_eq!(m.hold_of("Constellation Taurus", "Roberts Space Industries"), Some(174.0));
        assert_eq!(m.hold_of("Drake Cutlass Black", "Drake Interplanetary"), Some(46.0));
        assert_eq!(m.hold_of("Gladius", "Aegis"), None);
        let at = |l: &[&str]| m.here(&l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()).map(|i| (m.places[i].name.as_str(), m.places[i].system.as_str()));
        assert_eq!(at(&["Stanton", "Hurston", "Lorville"]), Some(("Lorville", "Stanton")));
        assert_eq!(at(&["Stanton", "ArcCorp", "Area 18"]), Some(("Area18", "Stanton")));
        assert_eq!(at(&["Stanton", "MIC-L1"]).map(|a| a.1), Some("Stanton"));
        assert_eq!(at(&["Pyro", "Nyx Gateway"]), Some(("Nyx Gateway", "Pyro")));
        assert_eq!(at(&["Stanton", "Hurston"]), None);
    }

    #[test]
    fn the_hold_adds_up_and_empties() {
        let mut s = Saved::default();
        let i = |id, scu, paid| Item { id, name: "x".into(), scu, paid };
        s.add(i(1, 10.0, Some(1000.0)));
        s.add(i(1, 10.0, Some(2000.0)));
        s.add(i(1, 5.0, None));
        assert_eq!((s.hold.len(), s.used(), s.hold[0].paid), (2, 25.0, Some(3000.0)));
        s.take(1, Some(5.0));
        assert_eq!((s.used(), s.hold[0].paid), (20.0, Some(2250.0)));
        s.take(1, None);
        assert!(s.hold.is_empty());
        assert_eq!((money(1_234_567.0), about_money(1_681_600.0), about_money(950.0)), ("1,234,567".into(), "1,680,000".into(), "950".into()));
    }
}
