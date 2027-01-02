//! The Trade page and the copilot's part in trading: what is on board, where to sell it, runs, and a
//! question when the wallet changes at a shop. The sums are in trade.rs. Nothing of it leaves this PC:
//! UEX is asked for its whole lists, never for a place, a ship or a commodity.
use std::{sync::Arc, time::Duration};

use super::*;
use crate::trade::{self, Item, Load, Market, Said, Saved, Step, Trip, Wish};

/// Prices are asked for again after this long, in seconds.
const FRESH_S: i64 = 30 * 60;
const SYSTEMS: [&str; 3] = ["68", "64", "55"];
/// How long a question waits for its answer.
const ASK_MS: i64 = 3 * 60_000;
const NO_SHIP_SCU: f64 = 46.0;
/// Smaller changes of the wallet are snacks and fuel.
const SMALL: f64 = 1_000.0;

#[derive(Debug, Clone)]
enum What {
    /// A good without its SCU.
    Amount { goods: Vec<(u32, Option<f64>)>, bought: bool },
    Bought { options: Vec<Load>, paid: f64 },
    Sold { items: Vec<Load>, got: f64 },
}
#[derive(Debug, Clone)]
struct Ask {
    id: i64,
    what: What,
    text: String,
    options: Vec<String>,
    until: i64,
}

pub(super) struct Desk {
    dir: PathBuf,
    saved: std::sync::Mutex<Saved>,
    market: std::sync::RwLock<Option<Arc<Market>>>,
    loading: Mutex<()>,
    /// Why the last list of prices didn't come.
    fault: std::sync::Mutex<String>,
    ask: std::sync::Mutex<Option<Ask>>,
    /// The talk about trading, the newest last: who ("you", "copilot") and what.
    talk: std::sync::Mutex<std::collections::VecDeque<(&'static str, String)>>,
}

impl Desk {
    pub(super) fn load(dir: &std::path::Path) -> Self {
        let read = |n: &str| std::fs::read(dir.join(n)).ok();
        Self {
            dir: dir.to_owned(),
            saved: std::sync::Mutex::new(read("trade.json").and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()),
            market: std::sync::RwLock::new(read("prices.json").and_then(|b| serde_json::from_slice(&b).ok()).map(Arc::new)),
            loading: Mutex::new(()),
            fault: Default::default(),
            ask: Default::default(),
            talk: Default::default(),
        }
    }
    /// The list as it is, perhaps an old one.
    fn now(&self) -> Option<Arc<Market>> {
        self.market.read().unwrap().clone()
    }
    fn open(&self) -> Option<Ask> {
        self.ask.lock().unwrap().clone().filter(|a| a.until > wall_ms())
    }
    fn keep(&self, name: &str, bytes: Vec<u8>) {
        let (tmp, to) = (self.dir.join(format!("{name}.part")), self.dir.join(name));
        let _ = std::fs::create_dir_all(&self.dir);
        if let Err(e) = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, &to)) {
            eprintln!("[trade] {name}: {e}");
        }
    }
}

/// Changes what is kept, and tells the pages.
fn change<T>(app: &App, f: impl FnOnce(&mut Saved) -> T) -> T {
    let (r, bytes) = {
        let mut s = app.trade.saved.lock().unwrap();
        let r = f(&mut s);
        (r, serde_json::to_vec_pretty(&*s).unwrap_or_default())
    };
    app.trade.keep("trade.json", bytes);
    tell(app);
    r
}
fn tell(app: &App) {
    app.hub.send("trade", &view(app));
}

/// The list of prices, at most half an hour old if UEX answers, else the last one.
async fn market(app: &App) -> Result<Arc<Market>, String> {
    let now = || wall_ms() / 1000;
    let fresh = || app.trade.now().filter(|m| now() - m.at < FRESH_S);
    if let Some(m) = fresh() {
        return Ok(m);
    }
    let _one = app.trade.loading.lock().await;
    if let Some(m) = fresh() {
        return Ok(m);
    }
    let none = std::collections::HashMap::new();
    let with = |k: &str, v: &str| std::collections::HashMap::from([(k.to_owned(), v.to_owned())]);
    let (shops, [a, b, c]) = (with("type", "commodity"), SYSTEMS.map(|s| with("id_star_system", s)));
    let got = tokio::try_join!(app.uex.get("commodities", &none), app.uex.get("terminals", &shops), app.uex.get("commodities_prices_all", &none));
    match got {
        Ok((goods, terminals, prices)) => {
            // Without these two it still works: no size of the hold, and no distances.
            let (ships, a, b, c) = tokio::join!(app.uex.get("vehicles", &none), app.uex.get("orbits_distances", &a), app.uex.get("orbits_distances", &b), app.uex.get("orbits_distances", &c));
            let m = Arc::new(Market::build(&goods, &terminals, &prices, &ships.unwrap_or_default(), &[a, b, c].map(Result::unwrap_or_default), now()));
            app.trade.fault.lock().unwrap().clear();
            app.trade.keep("prices.json", serde_json::to_vec(&*m).unwrap_or_default());
            *app.trade.market.write().unwrap() = Some(m.clone());
            Ok(m)
        }
        Err(e) => {
            *app.trade.fault.lock().unwrap() = e.clone();
            app.trade.now().ok_or(e)
        }
    }
}

// ---- what the game says

fn names(f: Option<&Value>) -> Vec<String> {
    f.and_then(|f| f.pointer("/actor/state/location/hierarchy")).and_then(Value::as_array).into_iter().flatten().filter_map(|l| l["display_name"].as_str()).map(str::to_owned).collect()
}
fn wallet(f: Option<&Value>) -> Option<f64> {
    f.and_then(|f| f.pointer("/actor/state/uec_balance")).and_then(Value::as_f64).filter(|b| *b > 0.0)
}
fn system(app: &App, m: &Market) -> String {
    let n = names(app.hub.last_frame_value().as_ref());
    m.systems().into_iter().find(|s| n.first().is_some_and(|f| f.to_lowercase().contains(&s.to_lowercase()))).unwrap_or("").to_owned()
}
/// The SCU of the ship sat in last, and whether the player typed it.
fn hold_scu(s: &Saved, m: Option<&Market>) -> Option<(f64, bool)> {
    s.own.get(&s.ship).map(|n| (*n, true)).or_else(|| m.and_then(|m| m.hold_of(&s.ship, &s.maker)).map(|n| (n, false)))
}

fn view(app: &App) -> Value {
    let (f, m) = (app.hub.last_frame_value(), app.trade.now());
    let s = app.trade.saved.lock().unwrap().clone();
    let hold = hold_scu(&s, m.as_deref());
    let at = names(f.as_ref());
    let here = m.as_deref().and_then(|m| m.here(&at).map(|i| m.place(i)));
    let talk: Vec<Value> = app.trade.talk.lock().unwrap().iter().map(|(w, t)| json!({ "who": w, "text": t })).collect();
    json!({
        "hold": s.hold, "used": s.used(), "trip": s.trip, "watch": s.watch, "ship": s.ship, "scu": hold.map(|h| h.0), "own": hold.is_some_and(|h| h.1),
        "wallet": wallet(f.as_ref()), "system": m.as_deref().map(|m| system(app, m)), "systems": m.as_deref().map(Market::systems), "here": here,
        "ask": app.trade.open().map(|a| json!({ "id": a.id, "text": a.text, "options": a.options })), "talk": talk, "ai": talks(app), "fault": *app.trade.fault.lock().unwrap(), "at": m.map(|m| m.at),
    })
}

/// For the AI: what is on board and what is worth doing with it. Nothing without prices.
pub(super) fn briefing(app: &App) -> String {
    let Some(m) = app.trade.now() else { return String::new() };
    let s = app.trade.saved.lock().unwrap().clone();
    let (sys, loads) = (system(app, &m), s.loads());
    let mut l = vec![if loads.is_empty() { "Cargo on board: none noted.".to_owned() } else { format!("Cargo on board: {}. {}", m.words(&loads), m.say_sell(&loads, &sys)) }];
    l.extend(m.runs(&wish(app, &m)).first().map(|r| format!("Best trade run now: {}", m.say_run(r))));
    format!("\nTrading (use only these places and prices):\n{}", l.join("\n"))
}
fn wish(app: &App, m: &Market) -> Wish {
    let s = app.trade.saved.lock().unwrap();
    let room = hold_scu(&s, Some(m)).map_or(NO_SHIP_SCU, |h| h.0);
    drop(s);
    Wish { scu: room, money: wallet(app.hub.last_frame_value().as_ref()), system: system(app, m), from: None, one: true, legal: true }
}

// ---- what the player says

/// Whether these words should go to trading first.
pub(super) fn wants(app: &App, said: &str) -> bool {
    app.trade.open().is_some() || (trade::about(said) && crate::listen::match_said(said, true, &app.listen.learned()).is_none())
}

fn note(app: &App, who: &'static str, text: &str) {
    let mut t = app.trade.talk.lock().unwrap();
    t.push_back((who, text.to_owned()));
    while t.len() > 30 {
        t.pop_front();
    }
}
fn put(app: &App, what: What, text: &str, options: Vec<String>) {
    let now = wall_ms();
    *app.trade.ask.lock().unwrap() = Some(Ask { id: now, what, text: text.to_owned(), options, until: now + ASK_MS });
}

/// The answer to what was said about trading, or None if it is about something else. Never presses anything in the game.
pub(super) async fn said(app: &App, words: &str) -> Option<String> {
    let open = app.trade.open();
    let m = match market(app).await {
        Ok(m) => m,
        Err(e) if open.is_some() || trade::about(words) => return Some(format!("I have no prices right now. {e}")),
        Err(_) => return None,
    };
    let line = match open.and_then(|a| answer(app, &m, &a, words)) {
        Some(l) => l,
        None => reply(app, &m, m.hear(words)?),
    };
    note(app, "you", words.trim());
    note(app, "copilot", &line);
    tell(app);
    Some(line)
}

fn answer(app: &App, m: &Market, a: &Ask, words: &str) -> Option<String> {
    let w = crate::copilot::normalize(words);
    let first = w.split(' ').next().unwrap_or("");
    let no = matches!(first, "no" | "nope" | "cancel" | "nothing" | "neither" | "none");
    let yes = matches!(first, "yes" | "yeah" | "yep" | "correct" | "right" | "sure" | "exactly");
    let n = trade::amount(words);
    if let What::Amount { goods, bought } = &a.what {
        if no {
            return pick(app, m, a, None);
        }
        let n = n.filter(|_| m.hear(words).is_none())?;
        app.trade.ask.lock().unwrap().take();
        return Some(got(app, m, *bought, goods.iter().map(|g| (g.0, g.1.unwrap_or(n))).collect()));
    }
    let n = n.filter(|n| *n >= 1.0 && *n <= a.options.len() as f64 && w.split(' ').count() <= 2).map(|n| n as usize - 1);
    if no { pick(app, m, a, None) } else if yes { pick(app, m, a, Some(0)) } else if n.is_some() { pick(app, m, a, n) } else { None }
}

/// The player picked an answer: which one, or none of them.
fn pick(app: &App, m: &Market, a: &Ask, n: Option<usize>) -> Option<String> {
    app.trade.ask.lock().unwrap().take();
    let Some(n) = n else { return Some("OK, I leave your cargo as it is.".into()) };
    Some(match &a.what {
        What::Amount { .. } => return None,
        What::Bought { options, paid } => {
            let (id, scu) = *options.get(n)?;
            change(app, |s| {
                s.add(Item { id, name: m.good(id).map_or_else(String::new, |g| g.name.clone()), scu, paid: Some(*paid) });
                done(s, "buy", &[id]);
            });
            let trip = app.trade.saved.lock().unwrap().trip.clone();
            match trip.as_ref().and_then(|t| t.steps.get(t.at)) {
                Some(s) => format!("Noted: {}. Next, sell at {}.", m.words(&[(id, scu)]), s.place["name"].as_str().unwrap_or("")),
                None => format!("Noted: {}. {}", m.words(&[(id, scu)]), m.say_sell(&[(id, scu)], &system(app, m))),
            }
        }
        What::Sold { items, got } => {
            let paid = change(app, |s| {
                let paid: Option<f64> = s.hold.iter().filter(|h| items.iter().any(|i| i.0 == h.id)).map(|h| h.paid).sum::<Option<f64>>();
                for (id, scu) in items {
                    s.take(*id, Some(*scu));
                }
                done(s, "sell", &items.iter().map(|i| i.0).collect::<Vec<_>>());
                paid
            });
            match paid.filter(|p| *p > 0.0 && p < got && items.len() == 1) {
                Some(p) => format!("Sold for {}. That's {} profit.", trade::about_money(*got), trade::about_money(got - p)),
                None => format!("Noted: sold for {}.", trade::about_money(*got)),
            }
        }
    })
}

/// A step of the trip is over once its goods were bought or sold.
fn done(s: &mut Saved, act: &str, goods: &[u32]) {
    let held: Vec<u32> = s.hold.iter().map(|h| h.id).collect();
    let Some(t) = &mut s.trip else { return };
    let Some(step) = t.steps.get(t.at) else { return };
    let over = if act == "buy" { step.items.iter().any(|i| goods.contains(&i.id)) } else { step.items.iter().all(|i| goods.contains(&i.id) || !held.contains(&i.id)) };
    if step.act == act && over {
        (t.at, t.told) = (t.at + 1, false);
        if t.at >= t.steps.len() {
            s.trip = None;
        }
    }
}

fn got(app: &App, m: &Market, bought: bool, items: Vec<Load>) -> String {
    let (at, sys) = (m.here(&names(app.hub.last_frame_value().as_ref())), system(app, m));
    let had = change(app, |s| {
        let had = !s.hold.is_empty();
        for (id, scu) in &items {
            // What it costs here, if it is sold here.
            let paid = bought.then(|| at.and_then(|p| m.cost(p, *id)).unwrap_or(0.0) * scu);
            s.add(Item { id: *id, name: m.good(*id).map_or_else(String::new, |g| g.name.clone()), scu: *scu, paid });
        }
        if bought {
            done(s, "buy", &items.iter().map(|i| i.0).collect::<Vec<_>>());
        }
        had
    });
    let all = app.trade.saved.lock().unwrap().loads();
    format!("Added {}. {}{}", m.words(&items), if had { "For your whole hold, " } else { "" }, if had { m.say_sell(&all, &sys).replacen("Best is", "best is", 1) } else { m.say_sell(&all, &sys) })
}

fn reply(app: &App, m: &Market, what: Said) -> String {
    let sys = system(app, m);
    let loads = app.trade.saved.lock().unwrap().loads();
    match what {
        Said::Got { bought, goods } => match goods.iter().find(|g| g.1.is_none()) {
            None => {
                app.trade.ask.lock().unwrap().take();
                got(app, m, bought, goods.iter().map(|g| (g.0, g.1.unwrap_or(0.0))).collect())
            }
            Some(g) => {
                let text = format!("How many SCU of {}?", m.good(g.0).map_or("it".into(), |g| g.name.to_lowercase()));
                put(app, What::Amount { goods, bought }, &text, Vec::new());
                text
            }
        },
        Said::Gone { sold, goods } => {
            change(app, |s| {
                if goods.is_empty() {
                    s.hold.clear();
                }
                for (id, scu) in &goods {
                    s.take(*id, *scu);
                }
                if sold {
                    let ids: Vec<u32> = if goods.is_empty() { loads.iter().map(|l| l.0).collect() } else { goods.iter().map(|g| g.0).collect() };
                    done(s, "sell", &ids);
                }
            });
            let left = app.trade.saved.lock().unwrap().loads();
            if left.is_empty() { "Your hold is empty now.".into() } else { format!("OK. Still on board: {}.", m.words(&left)) }
        }
        Said::WhereSell(goods) => {
            let want: Vec<Load> = if goods.is_empty() { loads } else { goods.iter().map(|g| (g.0, g.1.or_else(|| loads.iter().find(|l| l.0 == g.0).map(|l| l.1)).unwrap_or(1.0))).collect() };
            if want.is_empty() {
                return "I don't know what you carry. Tell me, for example: I found 32 medical supplies and 24 gold.".into();
            }
            m.say_sell(&want, &sys)
        }
        Said::WhereBuy(g) => m.say_buy(g, &sys),
        Said::Price(g) => m.say_price(g, &sys),
        Said::Run => match m.runs(&wish(app, m)).first() {
            Some(r) => m.say_run(r),
            None => "I find no run with a profit for your ship and your money right now.".into(),
        },
        Said::Hold if loads.is_empty() => "Nothing that I know of. Tell me what you load, and I keep count.".into(),
        Said::Hold => format!("You carry {}.", m.words(&loads)),
    }
}

// ---- the wallet and the trip

/// Watches for a purchase or a sale at a shop, and for the arrival at a stop. It only asks: what was bought is the
/// player's to say.
pub(super) fn begin(app: &St) {
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        let (mut had, mut was): (Option<f64>, Option<(Option<usize>, String)>) = (None, None);
        loop {
            tokio::time::sleep(Duration::from_millis(1_500)).await;
            let Some(app) = weak.upgrade() else { break };
            let Some(f) = app.hub.last_frame_value() else { continue };
            let str_at = |p: &str| f.pointer(p).and_then(Value::as_str).unwrap_or("").to_owned();
            let (ship, maker) = (str_at("/vehicle/state/name"), str_at("/vehicle/state/manufacturer"));
            let new = !ship.is_empty() && app.trade.saved.lock().unwrap().ship != ship;
            if new {
                change(&app, |s| (s.ship, s.maker) = (ship.clone(), maker));
            }
            let Some(b) = wallet(Some(&f)) else { continue };
            let Some(m) = app.trade.now() else { had = Some(b); continue };
            let place = m.here(&names(Some(&f)));
            let now = (place, system(&app, &m));
            if was.as_ref() != Some(&now) {
                was = Some(now);
                arrive(&app, &m, place);
                tell(&app);
            }
            let Some(old) = had.replace(b) else { continue };
            if (b - old).abs() >= 1.0 {
                if let Some(p) = place.filter(|_| (b - old).abs() >= SMALL) {
                    moved(&app, &m, p, b - old);
                }
                tell(&app);
            }
        }
    });
}

fn arrive(app: &App, m: &Market, place: Option<usize>) {
    let Some(p) = place.map(|p| m.place(p)) else { return };
    let line = {
        let mut s = app.trade.saved.lock().unwrap();
        let Some(t) = &mut s.trip else { return };
        let Some(step) = t.steps.get(t.at).filter(|_| !t.told) else { return };
        if step.place["name"] != p["name"] || step.place["system"] != p["system"] {
            return;
        }
        t.told = true;
        let what = m.words(&step.items.iter().map(|i| (i.id, i.scu)).collect::<Vec<_>>());
        format!("This is {}. {} {what} here.", p["name"].as_str().unwrap_or(""), if step.act == "buy" { "Buy" } else { "Sell" })
    };
    note(app, "copilot", &line);
    app.hub.say(&line, "voice");
}

fn moved(app: &App, m: &Market, place: usize, by: f64) {
    let s = app.trade.saved.lock().unwrap().clone();
    if !s.watch {
        return;
    }
    let step = s.trip.as_ref().and_then(|t| t.steps.get(t.at)).filter(|s| s.place["name"] == m.places[place].name.as_str());
    if by < 0.0 {
        let room = hold_scu(&s, Some(m)).map_or(f64::MAX, |h| (h.0 - s.used()).max(1.0));
        let options = m.bought(place, -by, room, step.filter(|s| s.act == "buy").and_then(|s| s.items.first()).map(|i| i.id));
        if options.is_empty() {
            return;
        }
        let names: Vec<String> = options.iter().map(|o| m.words(&[*o])).collect();
        let text = if names.len() == 1 { format!("You spent {}. Did you buy {}?", trade::money(-by), names[0]) } else { format!("You spent {}. What did you buy?", trade::money(-by)) };
        let aloud = format!("{text}{}", if names.len() == 1 { String::new() } else { format!(" {}?", names.iter().enumerate().map(|(i, n)| format!("{}: {n}", NUMBERS[i])).collect::<Vec<_>>().join(", ")) });
        put(app, What::Bought { options, paid: -by }, &text, names);
        note(app, "copilot", &text);
        app.hub.say(&aloud, "voice");
    } else if let Some(items) = m.sold(place, by, &s.loads()) {
        let text = format!("You got {}. Did you sell {}?", trade::money(by), m.words(&items));
        put(app, What::Sold { items, got: by }, &text, vec!["Yes, sold".into()]);
        note(app, "copilot", &text);
        app.hub.say(&text, "voice");
    }
}

// ---- for the page

type Query = axum::extract::Query<std::collections::HashMap<String, String>>;

pub(super) async fn info(State(app): State<St>) -> Json<Value> {
    Json(view(&app))
}

pub(super) async fn get_list(State(app): State<St>, Path(what): Path<String>, q: Query) -> Response {
    let m = match market(&app).await {
        Ok(m) => m,
        Err(e) => return error(StatusCode::BAD_GATEWAY, e),
    };
    let text = |k: &str| q.get(k).map_or("", String::as_str);
    let num = |k: &str| q.get(k).and_then(|v| v.parse::<f64>().ok()).filter(|n| n.is_finite() && *n > 0.0);
    let sys = Some(text("system")).filter(|s| m.systems().contains(s)).unwrap_or("");
    Json(match what.as_str() {
        "sell" => {
            let loads = app.trade.saved.lock().unwrap().loads();
            json!({ "stops": m.stops(&loads, sys).iter().take(12).map(|s| m.stop_view(s)).collect::<Vec<_>>(), "split": m.split(&loads, sys).iter().map(|s| m.stop_view(s)).collect::<Vec<_>>() })
        }
        "runs" => {
            let w = Wish { scu: num("scu").unwrap_or(NO_SHIP_SCU), money: num("money"), system: sys.into(), from: q.get("from").and_then(|v| v.parse().ok()).filter(|i| *i < m.places.len()), one: text("one") == "1", legal: text("legal") == "1" };
            json!({ "runs": m.runs(&w).iter().map(|r| m.run_view(r)).collect::<Vec<_>>() })
        }
        "goods" => json!({ "goods": m.list(sys) }),
        "places" => json!({ "places": (0..m.places.len()).map(|i| m.place(i)).collect::<Vec<_>>() }),
        "prices" => m.prices(num("id").unwrap_or(0.0) as u32, sys),
        _ => return error(StatusCode::NOT_FOUND, "Not found"),
    })
    .into_response()
}

pub(super) async fn act(State(app): State<St>, Path(what): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: Value = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let m = match market(&app).await {
        Ok(m) => m,
        Err(e) => return error(StatusCode::BAD_GATEWAY, e),
    };
    let scu = b["scu"].as_f64().filter(|n| n.is_finite() && *n > 0.0 && *n < 100_000.0);
    let id = b["id"].as_u64().map(|i| i as u32);
    let good = id.and_then(|i| m.good(i));
    match what.as_str() {
        // Sets one line of the hold: 0 SCU takes it off.
        "set" => {
            let Some(g) = good else { return error(StatusCode::BAD_REQUEST, "Pick a commodity from the list.") };
            let paid = b["paid"].as_f64().filter(|p| p.is_finite() && *p >= 0.0);
            let found = b["found"] == true;
            if scu.is_none() && b["scu"] != 0 {
                return error(StatusCode::BAD_REQUEST, "How many SCU?");
            }
            change(&app, |s| {
                let old = b["was"].as_bool();
                match s.hold.iter().position(|h| h.id == g.id && old.is_some_and(|f| f == h.paid.is_none())) {
                    Some(i) => match scu {
                        Some(n) => {
                            let h = &mut s.hold[i];
                            h.paid = if found { None } else { Some(paid.unwrap_or_else(|| h.paid.unwrap_or(0.0) * n / h.scu)) };
                            h.scu = n;
                        }
                        None => drop(s.hold.remove(i)),
                    },
                    None => s.add(Item { id: g.id, name: g.name.clone(), scu: scu.unwrap_or(0.0), paid: if found { None } else { Some(paid.unwrap_or(0.0)) } }),
                }
                s.hold.retain(|h| h.scu > 0.0);
            });
        }
        // "I sold it here": what that place takes.
        "sold" => {
            let items: Vec<Load> = b["items"].as_array().into_iter().flatten().filter_map(|i| Some((i["id"].as_u64()? as u32, i["scu"].as_f64()?))).collect();
            change(&app, |s| {
                for (id, n) in &items {
                    s.take(*id, Some(*n));
                }
                done(s, "sell", &items.iter().map(|i| i.0).collect::<Vec<_>>());
            });
        }
        "clear" => change(&app, |s| s.hold.clear()),
        "ship" => change(&app, |s| {
            let ship = s.ship.clone();
            match scu {
                Some(n) => drop(s.own.insert(ship, n)),
                None => drop(s.own.remove(&ship)),
            }
        }),
        "watch" => change(&app, |s| s.watch = b["on"] == true),
        "trip" => {
            let steps = match steps(&app, &m, &b) {
                Ok(s) => s,
                Err(e) => return error(StatusCode::CONFLICT, e),
            };
            change(&app, |s| s.trip = Some(Trip { steps, ..Default::default() }));
            arrive(&app, &m, m.here(&names(app.hub.last_frame_value().as_ref())));
        }
        // This step is done: what it says is on board now, or gone.
        "step" => change(&app, |s| {
            let Some(step) = s.trip.as_ref().and_then(|t| t.steps.get(t.at)).cloned() else { return };
            for i in &step.items {
                if step.act == "buy" { s.add(i.clone()) } else { s.take(i.id, Some(i.scu)) }
            }
            if let Some(t) = &mut s.trip {
                (t.at, t.told) = (t.at + 1, false);
                if t.at >= t.steps.len() {
                    s.trip = None;
                }
            }
        }),
        "stop" => change(&app, |s| s.trip = None),
        "answer" => {
            let Some(a) = app.trade.open().filter(|a| b["ask"].as_i64() == Some(a.id)) else { return error(StatusCode::CONFLICT, "That question is over.") };
            if let Some(l) = pick(&app, &m, &a, b["n"].as_u64().map(|n| n as usize)) {
                note(&app, "copilot", &l);
            }
            tell(&app);
        }
        "say" => {
            let words: String = b["text"].as_str().unwrap_or("").trim().chars().take(300).collect();
            if words.is_empty() {
                return error(StatusCode::BAD_REQUEST, "Nothing said.");
            }
            if said(&app, &words).await.is_none() {
                note(&app, "you", &words);
                tell(&app);
                let line = if talks(&app) {
                    let s = app.hub.settings.read().unwrap().clone();
                    match ask_text(&app, &s, &words).await {
                        Ok(a) => a,
                        Err(e) => format!("The AI on this PC didn't answer: {e}"),
                    }
                } else {
                    "I didn't get that. Say what you found or bought, such as \u{201c}I found 32 medical supplies\u{201d}, or ask \u{201c}Where can I sell it?\u{201d} or \u{201c}What is a good run?\u{201d}".to_owned()
                };
                note(&app, "copilot", &line);
                tell(&app);
            }
        }
        _ => return error(StatusCode::NOT_FOUND, "Not found"),
    }
    Json(view(&app)).into_response()
}

fn steps(app: &App, m: &Market, b: &Value) -> Result<Vec<Step>, String> {
    let at = |k: &str| b[k].as_u64().map(|i| i as usize).filter(|i| *i < m.places.len());
    if b["kind"] == "run" {
        let (Some(from), Some(to), Some(id), Some(scu)) = (at("from"), at("to"), b["id"].as_u64().map(|i| i as u32), b["scu"].as_f64().filter(|n| *n > 0.0)) else { return Err("Pick a run first.".into()) };
        let (Some(buy), Some(sell), Some(g)) = (m.cost(from, id), m.pays(to, id), m.good(id)) else { return Err("The prices changed. Look at the runs again.".into()) };
        let item = |paid| vec![Item { id, name: g.name.clone(), scu, paid }];
        return Ok(vec![
            Step { act: "buy".into(), place: m.place(from), items: item(Some(buy * scu)), sum: buy * scu },
            Step { act: "sell".into(), place: m.place(to), items: item(Some(buy * scu)), sum: sell * scu },
        ]);
    }
    let loads = app.trade.saved.lock().unwrap().loads();
    let sys = b["system"].as_str().unwrap_or("");
    let stops = if b["split"] == true { m.split(&loads, sys) } else { m.stops(&loads, sys).into_iter().filter(|s| Some(s.place) == at("to")).collect() };
    if stops.is_empty() {
        return Err("Nobody buys that there.".into());
    }
    Ok(stops.iter().map(|s| Step { act: "sell".into(), place: m.place(s.place), items: s.items.iter().map(|i| Item { id: i.good, name: m.good(i.good).map_or_else(String::new, |g| g.name.clone()), scu: i.scu, paid: None }).collect(), sum: s.get }).collect())
}
