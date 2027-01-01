//! What is it called? After a spot is saved by voice or by key, the player says its name: the app repeats what it
//! understood, and only a yes keeps it. The words stay on this PC and only name the player's own spot.
use super::*;

/// How long each step waits for an answer.
const WAIT_MS: i64 = 60_000;

#[derive(Debug, Clone)]
pub(super) struct Naming {
    id: u64,
    /// What it is called now.
    was: String,
    /// The name as understood, waiting for a yes.
    heard: Option<String>,
    /// Understood before, and it was wrong.
    wrong: Vec<String>,
    until: i64,
}

/// What an answer means.
#[derive(Debug, PartialEq)]
enum Answer {
    /// It stays as it is called.
    Keep,
    /// Not that name: once more.
    Again,
    /// The name is right.
    Yes,
    Name(String),
    /// Something else, such as a command.
    Other,
}

fn answer(said: &str, asked: bool, learned: &crate::listen::Learned, name: impl Fn(&str) -> Option<String>) -> Answer {
    // "No, it is ..." says the right name at once.
    let rest = said.trim().get(..3).filter(|t| t.eq_ignore_ascii_case("no,") || t.eq_ignore_ascii_case("no ")).map(|_| said.trim()[3..].trim());
    match crate::listen::match_said(said, true, learned).as_deref() {
        Some("yes") if asked => Answer::Yes,
        Some("yes") => Answer::Other,
        Some("cancel") if asked => Answer::Again,
        Some("cancel") => Answer::Keep,
        Some(_) => Answer::Other,
        None => name(rest.filter(|r| asked && !r.is_empty()).unwrap_or(said)).map_or(Answer::Other, Answer::Name),
    }
}

fn now(app: &App) -> Option<Naming> {
    app.naming.lock().unwrap().clone().filter(|n| wall_ms() < n.until)
}

/// Whether a name can be said now.
pub(super) fn open(app: &App) -> bool {
    now(app).is_some()
}

fn view(n: Option<&Naming>) -> Value {
    n.map_or(Value::Null, |n| json!({ "id": n.id, "was": n.was, "heard": n.heard, "left_ms": n.until - wall_ms() }))
}

pub(super) async fn info(State(app): State<St>) -> Json<Value> {
    Json(view(now(&app).as_ref()))
}

fn set(app: &App, n: Option<Naming>) {
    let v = view(n.as_ref());
    *app.naming.lock().unwrap() = n;
    app.hub.send("naming", &v);
}

/// Only the built-in recogniser writes down any word; Windows knows the commands alone.
fn can_hear(app: &App) -> bool {
    (app.hub.settings.read().unwrap().listen_engine == "builtin" || cfg!(target_os = "linux")) && app.listen.ready()
}

/// A spot was saved by voice or by key: asks for its name.
pub(super) fn ask(app: &App, id: u64) {
    if !marks::wants_name(app) {
        return;
    }
    let Some(was) = app.nav.lock().unwrap().spot_name(id) else { return };
    let hear = can_hear(app);
    set(app, Some(Naming { id, was: was.clone(), heard: None, wrong: Vec::new(), until: wall_ms() + WAIT_MS }));
    if hear {
        marks::card(app, &format!("Saved as {was}"), "What is it called? Press push-to-talk and say the name, or say no to leave it.");
        app.hub.say("What is it called? Press push-to-talk and say the name, or say no.", "voice");
    }
}

/// Renamed or deleted elsewhere, or the player typed it.
pub(super) fn done(app: &App, id: u64) {
    if now(app).is_some_and(|n| n.id == id) {
        set(app, None);
    }
}

pub(super) fn drop_it(app: &App) {
    if now(app).is_some() {
        set(app, None);
    }
}

/// Words said while a name is asked for; the line that answers them, or None if they are something else.
pub(super) fn said(app: &App, said: &str) -> Option<String> {
    let mut n = now(app)?;
    let what = answer(said, n.heard.is_some(), &app.listen.learned(), |t| app.nav.lock().unwrap().said_name(t, &n.wrong.iter().chain(&n.heard).cloned().collect::<Vec<_>>()));
    let (title, line) = match what {
        Answer::Other => return None,
        Answer::Keep => {
            set(app, None);
            (n.was.clone(), format!("It stays {}.", n.was))
        }
        Answer::Yes => {
            let name = n.heard.take().unwrap_or_default();
            set(app, None);
            let r = app.nav.lock().unwrap().rename(n.id, &name);
            marks::renamed(app, n.id);
            app.hub.send("nav", &app.nav.lock().unwrap().view(wall_ms()));
            match r {
                Ok(()) => (name.clone(), format!("Saved as {name}.")),
                Err(e) => ("Not saved".into(), e),
            }
        }
        Answer::Again => {
            n.wrong.extend(n.heard.take());
            n.until = wall_ms() + WAIT_MS;
            set(app, Some(n));
            ("Say it again".into(), "Say the name again, or say no to leave it.".into())
        }
        Answer::Name(name) => {
            n.wrong.extend(n.heard.replace(name.clone()).filter(|w| *w != name));
            n.until = wall_ms() + WAIT_MS;
            set(app, Some(n));
            (format!("{name}?"), format!("I understood: {name}. Is that right? Say yes, or say the name again."))
        }
    };
    marks::card(app, &title, &line);
    app.hub.say(&line, "voice");
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_only_kept_after_a_yes() {
        let l = crate::listen::Learned::default();
        let a = |said: &str, asked: bool| answer(said, asked, &l, |t| (t.len() > 1).then(|| t.to_owned()));
        assert_eq!(a("Burchards Main Site", false), Answer::Name("Burchards Main Site".into()));
        assert_eq!((a("Yes.", true), a("Yes.", false)), (Answer::Yes, Answer::Other));
        assert_eq!((a("No.", true), a("No.", false)), (Answer::Again, Answer::Keep));
        assert_eq!(a("No, Main Site", true), Answer::Name("Main Site".into()));
        assert_eq!(a("Northern Camp", true), Answer::Name("Northern Camp".into()));
        assert_eq!(a("Save base.", false), Answer::Other, "a command stays one");
        assert_eq!(a(".", false), Answer::Other);
    }
}
