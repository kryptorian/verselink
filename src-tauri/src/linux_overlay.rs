//! Overlays over the game on Linux: see-through windows that let every click through to the game.
//!
//! Two ways, picked once at start by [`choose_backend`]:
//! * Wayland desktops with the layer-shell protocol (KDE Plasma, Hyprland, Sway, COSMIC, niri…):
//!   the windows go on the desktop's own "overlay" layer, which is drawn above fullscreen windows.
//! * X11 desktops, and Wayland ones without layer-shell (GNOME): X11 windows the window manager
//!   leaves alone ("override-redirect", what menus and tooltips use), kept at the top.
//!
//! Either way they are this app's own windows. Nothing is added to the game or to Wine.
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::CString,
    process::{Command, Stdio},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gtk::{
    cairo::{RectangleInt, Region},
    gdk,
    glib::{self, translate::ToGlibPtr},
    prelude::*,
};
use scdash_core::Running;
use serde_json::Value;
use webkit2gtk::{PolicyDecisionExt, WebViewExt};

/// The few gtk-layer-shell calls used here.
mod layer {
    use std::ffi::{c_char, c_int};

    use gtk::{ffi::GtkWindow, gdk::ffi::GdkMonitor};

    pub const OVERLAY: c_int = 3;
    pub const LEFT: c_int = 0;
    pub const TOP: c_int = 2;

    #[link(name = "gtk-layer-shell")]
    extern "C" {
        pub fn gtk_layer_is_supported() -> c_int;
        pub fn gtk_layer_init_for_window(w: *mut GtkWindow);
        pub fn gtk_layer_set_namespace(w: *mut GtkWindow, name: *const c_char);
        pub fn gtk_layer_set_layer(w: *mut GtkWindow, layer: c_int);
        pub fn gtk_layer_set_monitor(w: *mut GtkWindow, m: *mut GdkMonitor);
        pub fn gtk_layer_set_anchor(w: *mut GtkWindow, edge: c_int, on: c_int);
        pub fn gtk_layer_set_margin(w: *mut GtkWindow, edge: c_int, px: c_int);
        pub fn gtk_layer_set_exclusive_zone(w: *mut GtkWindow, zone: c_int);
    }
}

const PROBE: &str = "--probe-layer-shell";

/// Picks how windows are made, before GTK starts. Whether the desktop has layer-shell can only be
/// asked through a Wayland connection, so a short-lived copy of this program asks.
/// GDK_BACKEND set by the player wins.
pub fn choose_backend() {
    if std::env::args().any(|a| a == PROBE) {
        let yes = gtk::init().is_ok() && unsafe { layer::gtk_layer_is_supported() } != 0;
        std::process::exit(if yes { 0 } else { 1 });
    }
    // WebKit's fast path shows blank windows with NVIDIA's driver; its other path works.
    if std::path::Path::new("/proc/driver/nvidia/version").exists() && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    if std::env::var_os("GDK_BACKEND").is_some() {
        return;
    }
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let x11 = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
    if wayland && x11 && !probe() {
        std::env::set_var("GDK_BACKEND", "x11");
    }
}

fn probe() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let child = Command::new(exe).arg(PROBE).env("GDK_BACKEND", "wayland").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        match child.try_wait() {
            Ok(Some(s)) => return s.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return false,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Place {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

const MIN: (i32, i32) = (60, 30);
/// How close to the right or bottom edge a drag resizes instead of moving.
const EDGE: f64 = 14.0;

struct Drag {
    /// Pointer at the press, and the place then.
    from: (f64, f64),
    start: Place,
    right: bool,
    bottom: bool,
}

struct Overlay {
    name: String,
    win: gtk::Window,
    /// Holds the page. A layered window covers its monitor while unlocked, because Wayland only
    /// tells the pointer's position relative to the window: the page then moves inside it.
    inside: gtk::Fixed,
    web: webkit2gtk::WebView,
    layered: bool,
    url: RefCell<String>,
    place: Cell<Place>,
    /// The monitor a layered window is on (its margins count from there).
    monitor: Cell<Place>,
    editing: Cell<bool>,
    drag: RefCell<Option<Drag>>,
}

thread_local! {
    // GTK's thread only.
    static OPEN: RefCell<HashMap<String, Rc<Overlay>>> = RefCell::new(HashMap::new());
}

/// Opens, closes, moves and locks overlay windows to match the Overlays page. Main thread only.
pub fn sync(running: &Arc<Running>, port: u16) {
    let v = running.ingame();
    let editing = v["editing"] == true;
    let items = if v["enabled"] == true { v["items"].as_array().cloned().unwrap_or_default() } else { Vec::new() };
    OPEN.with_borrow_mut(|open| {
        open.retain(|name, o| {
            let keep = items.iter().any(|i| i["w"] == name.as_str());
            if !keep {
                unsafe { o.win.destroy() };
            }
            keep
        });
        for it in &items {
            let Some(name) = it["w"].as_str() else { continue };
            let query = it["query"].as_str().unwrap_or("");
            let url = format!("http://localhost:{port}/overlay/view.html?{query}{}ingame=1", if query.is_empty() { "" } else { "&" });
            let o = open.entry(name.to_owned()).or_insert_with(|| Overlay::new(name, place_of(it), running.clone(), port));
            if *o.url.borrow() != url {
                o.web.load_uri(&url);
                o.url.replace(url);
            }
            if !editing && !o.editing.get() {
                o.set_place(place_of(it));
            }
            o.set_editing(editing, v["hotkey"].as_str().unwrap_or(""));
        }
    });
}

fn place_of(it: &Value) -> Place {
    let n = |k: &str, d: f64| it[k].as_f64().unwrap_or(d).round() as i32;
    Place { x: n("x", 40.0), y: n("y", 120.0), w: n("width", 620.0).max(MIN.0), h: n("height", 200.0).max(MIN.1) }
}

impl Overlay {
    fn new(name: &str, place: Place, running: Arc<Running>, port: u16) -> Rc<Self> {
        let layered = unsafe { layer::gtk_layer_is_supported() } != 0;
        // A "popup" is GTK's name for a window the X11 window manager leaves alone.
        let win = gtk::Window::new(if layered { gtk::WindowType::Toplevel } else { gtk::WindowType::Popup });
        win.set_title(&format!("SC overlay: {name}"));
        win.set_decorated(false);
        win.set_accept_focus(false);
        win.set_app_paintable(true);
        if let Some(visual) = GtkWindowExt::screen(&win).and_then(|s| s.rgba_visual()) {
            win.set_visual(Some(&visual));
        }
        if layered {
            let w: *mut gtk::ffi::GtkWindow = win.to_glib_none().0;
            let ns = CString::new("sc-telemetry-overlay").unwrap();
            unsafe {
                layer::gtk_layer_init_for_window(w);
                layer::gtk_layer_set_namespace(w, ns.as_ptr());
                layer::gtk_layer_set_layer(w, layer::OVERLAY);
                layer::gtk_layer_set_anchor(w, layer::LEFT, 1);
                layer::gtk_layer_set_anchor(w, layer::TOP, 1);
                // Count from the screen's edge, not from under the desktop's panels.
                layer::gtk_layer_set_exclusive_zone(w, -1);
            }
        } else {
            win.set_type_hint(gdk::WindowTypeHint::Notification);
            win.set_keep_above(true);
        }

        let web = webkit2gtk::WebView::new();
        web.set_background_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.0));
        // Only this app's own overlay page, no other address and no new windows.
        web.connect_decide_policy(|_, decision, kind| {
            use webkit2gtk::{NavigationPolicyDecision, NavigationPolicyDecisionExt, PolicyDecisionType, URIRequestExt};
            let allowed = match kind {
                PolicyDecisionType::NewWindowAction => false,
                PolicyDecisionType::NavigationAction => decision
                    .downcast_ref::<NavigationPolicyDecision>()
                    .and_then(|d| d.navigation_action())
                    .and_then(|a| a.request())
                    .and_then(|r| r.uri())
                    .is_some_and(|u| u.starts_with("http://localhost:") || u == "about:blank"),
                _ => return false,
            };
            if !allowed {
                decision.ignore();
            }
            !allowed
        });
        web.connect_context_menu(|_, _, _, _| true);
        let inside = gtk::Fixed::new();
        inside.put(&web, 0, 0);
        win.add(&inside);

        // The desktop closes layered windows when their monitor goes away: switched off, asleep,
        // or changed by a game that sets its own resolution. Open them again.
        {
            let (name, running) = (name.to_owned(), running.clone());
            win.connect_delete_event(move |_, _| {
                let (name, running) = (name.clone(), running.clone());
                glib::timeout_add_local_once(Duration::from_secs(1), move || {
                    if let Some(o) = OPEN.with_borrow_mut(|open| open.remove(&name)) {
                        unsafe { o.win.destroy() };
                    }
                    sync(&running, port);
                });
                glib::Propagation::Stop
            });
        }

        let o = Rc::new(Self {
            name: name.to_owned(),
            win,
            inside,
            web,
            layered,
            url: RefCell::default(),
            place: Cell::new(Place { x: i32::MIN, ..place }),
            monitor: Cell::new(Place { x: 0, y: 0, w: 0, h: 0 }),
            editing: Cell::new(false),
            drag: RefCell::default(),
        });
        o.watch_mouse(running);
        o.set_place(place);
        o.win.show_all();
        o.set_input();
        if !layered {
            // A game that goes fullscreen later can end up above windows opened before it.
            let weak = Rc::downgrade(&o);
            glib::timeout_add_local(Duration::from_secs(2), move || match weak.upgrade() {
                Some(o) => {
                    if let Some(w) = o.win.window() {
                        w.raise();
                    }
                    glib::ControlFlow::Continue
                }
                None => glib::ControlFlow::Break,
            });
        }
        o
    }

    fn set_place(&self, p: Place) {
        let old = self.place.replace(p);
        if old == p {
            return;
        }
        if (old.w, old.h) != (p.w, p.h) || old.x == i32::MIN {
            self.web.set_size_request(p.w, p.h);
        }
        if self.layered && !self.editing.get() {
            if let Some(m) = gdk::Display::default().and_then(|d| d.monitor_at_point(p.x + p.w / 2, p.y + p.h / 2)) {
                let g = m.geometry();
                let now = Place { x: g.x(), y: g.y(), w: g.width(), h: g.height() };
                if self.monitor.replace(now) != now {
                    unsafe { layer::gtk_layer_set_monitor(self.raw(), m.to_glib_none().0) };
                }
            }
        }
        self.arrange();
    }

    fn raw(&self) -> *mut gtk::ffi::GtkWindow {
        self.win.to_glib_none().0
    }

    /// Puts the window and the page in it where `place` says.
    fn arrange(&self) {
        let (p, m) = (self.place.get(), self.monitor.get());
        if !self.layered {
            self.win.resize(p.w, p.h);
            self.win.move_(p.x, p.y);
            return;
        }
        let whole = self.editing.get();
        let (margins, page, size) = if whole { ((0, 0), (p.x - m.x, p.y - m.y), (m.w, m.h)) } else { ((p.x - m.x, p.y - m.y), (0, 0), (p.w, p.h)) };
        self.inside.move_(&self.web, page.0, page.1);
        self.inside.set_size_request(size.0, size.1);
        self.win.resize(size.0, size.1);
        unsafe {
            layer::gtk_layer_set_margin(self.raw(), layer::LEFT, margins.0);
            layer::gtk_layer_set_margin(self.raw(), layer::TOP, margins.1);
        }
        self.win.queue_draw();
    }

    /// Locked: an empty input area, so the mouse goes to whatever is behind, the game.
    /// Unlocked: the page only.
    fn set_input(&self) {
        let p = self.place.get();
        let area = match (self.editing.get(), self.layered) {
            (false, _) => RectangleInt::new(0, 0, 0, 0),
            (true, false) => RectangleInt::new(0, 0, p.w, p.h),
            (true, true) => RectangleInt::new(p.x - self.monitor.get().x, p.y - self.monitor.get().y, p.w, p.h),
        };
        self.win.input_shape_combine_region(Some(&Region::create_rectangle(&area)));
        // Wayland takes the new area with the next drawn frame.
        self.win.queue_draw();
    }

    fn set_editing(&self, editing: bool, key: &str) {
        if self.editing.replace(editing) != editing {
            self.drag.replace(None);
            self.arrange();
            self.set_input();
        }
        let key = serde_json::to_string(key).unwrap_or_default();
        self.web.evaluate_javascript(&format!("window.scdashIngame && window.scdashIngame({editing}, {key})"), None, None, gtk::gio::Cancellable::NONE, |_| {});
    }

    /// While unlocked: drag to move, drag the right or bottom edge to resize.
    fn watch_mouse(self: &Rc<Self>, running: Arc<Running>) {
        self.web.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::BUTTON_RELEASE_MASK | gdk::EventMask::POINTER_MOTION_MASK);
        let me = Rc::downgrade(self);
        self.web.connect_button_press_event(move |_, e| {
            let Some(o) = me.upgrade().filter(|o| o.editing.get()) else { return glib::Propagation::Stop };
            if e.button() == 1 {
                let (p, (x, y)) = (o.place.get(), e.position());
                let (right, bottom) = (x > p.w as f64 - EDGE, y > p.h as f64 - EDGE);
                o.drag.replace(Some(Drag { from: e.root(), start: p, right, bottom }));
            }
            glib::Propagation::Stop
        });
        let me = Rc::downgrade(self);
        self.web.connect_motion_notify_event(move |_, e| {
            if let Some(o) = me.upgrade() {
                o.dragged(e.root());
            }
            glib::Propagation::Stop
        });
        let me = Rc::downgrade(self);
        self.web.connect_button_release_event(move |_, _| {
            if let Some(o) = me.upgrade() {
                if o.drag.take().is_some() {
                    o.set_input();
                    let p = o.place.get();
                    running.ingame_place(&o.name, p.x as f64, p.y as f64, p.w as f64, p.h as f64);
                }
            }
            glib::Propagation::Stop
        });
    }

    fn dragged(&self, at: (f64, f64)) {
        let Some(mut p) = self.drag.borrow().as_ref().map(|d| {
            let (dx, dy) = ((at.0 - d.from.0).round() as i32, (at.1 - d.from.1).round() as i32);
            let mut p = d.start;
            if d.right || d.bottom {
                p.w += if d.right { dx } else { 0 };
                p.h += if d.bottom { dy } else { 0 };
            } else {
                (p.x, p.y) = (p.x + dx, p.y + dy);
            }
            p
        }) else {
            return;
        };
        (p.w, p.h) = (p.w.max(MIN.0), p.h.max(MIN.1));
        if self.layered {
            // Some of it always stays on the monitor, to grab it again.
            let m = self.monitor.get();
            p.x = p.x.clamp(m.x + MIN.0 - p.w, m.x + m.w - MIN.0);
            p.y = p.y.clamp(m.y + MIN.1 - p.h, m.y + m.h - MIN.1);
        }
        self.set_place(p);
    }
}
