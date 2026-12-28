// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The browser's state and every decision it makes.
use crate::brand;
use crate::{
    engine::{self, *},
    import,
    policy::{self, Act, Probe},
    post,
    safeurl::{self, SafeUrl},
    store::{now, Mark, Saved, Store},
    view,
    win::{self, *},
    *,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::{Duration, Instant},
};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{w, Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::UI::Controls::Dialogs::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    New,
    Close,
    Reopen,
    Address,
    Next(i32),
    Nth(usize),
    Pin,
    List,
    History,
    Search,
    Back,
    Fwd,
    Reload,
    Full,
    Downloads,
    Clear,
    Zoom(i32),
    Print,
    Keep,
    Outside,
    Engine(usize),
    Import(usize),
    ImportFile,
    Passwords,
    Blocking,
    Card,
    Update,
    Check,
    Daily,
    About,
    Menu,
    ClosePage(i64),
    PinPage(i64),
    KeepPage(i64),
    ForgetMark(usize),
}
#[derive(Clone, PartialEq, Debug)]
pub enum RowKind {
    New,
    Gap,
    Header(bool, &'static str),
    Page(i64),
    Folder(String, bool),
    Mark(String, String),
}
#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub kind: RowKind,
    pub text: String,
    pub host: String,
    pub indent: i32,
    pub selected: bool,
    pub asleep: bool,
    pub closable: bool,
    pub badge: Option<&'static str>,
}
#[derive(Clone)]
enum Pick {
    Go(SafeUrl, bool),
    Page(i64),
}
enum Bar {
    None,
    Slow(i64),
    Http(i64, SafeUrl),
    Perm(i64, PermReq, Instant),
    Crash(i64),
    Held(i64, DlReq, Instant),
    Form(i64, String),
    Update,
    /// A newer Igris is ready to download.
    Newer,
    Card(PathBuf),
    Info,
}
#[cfg(feature = "testing")]
thread_local! { static TICKS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }
/// Waits of many minutes, shortened only in test builds.
fn long(s: u64) -> Duration {
    if cfg!(feature = "testing") && std::env::var_os("IGRIS_FAST").is_some() {
        Duration::from_secs(s / 150)
    } else {
        Duration::from_secs(s)
    }
}
/// Why a page is being asked what it would lose.
#[derive(Clone, Copy, PartialEq)]
enum Why {
    /// It has been hidden for a while.
    Probe,
    /// It is about to be put to sleep: last chance to object.
    Final,
    /// The person is closing it.
    User,
    /// Only noting where it is, in case of a crash.
    Peek,
}

struct Live {
    gen: u32,
    ctl: Option<ICoreWebView2Controller>,
    web: Option<ICoreWebView2>,
    frames: Vec<ICoreWebView2Frame>,
    loading: bool,
    back: bool,
    fwd: bool,
    audio: bool,
    quiet_at: Option<Instant>,
    capture: bool,
    downloads: i32,
    popup: bool,
    pair: Option<i64>,
    post: bool,
    doc_post: bool,
    probe: Probe,
    tries: u8,
    snap: (Vec<String>, Vec<String>, (f64, f64)),
    hidden: Option<Instant>,
    suspended: bool,
    scroll: Option<(f64, f64)>,
    first: bool,
    crashed: bool,
    typed: bool,
    target: Option<SafeUrl>,
    newwin: Option<NewWin>,
    https: Option<SafeUrl>,
    pending: Option<SafeUrl>,
    mb: usize,
    lean: bool,
    upgrade: Option<Instant>,
    began: Option<Instant>,
    shown: bool,
    child: bool,
    /// The address of what is really on screen, straight from the engine. Everything that names a site uses this, never the address that was asked for.
    at: String,
    held: Option<SafeUrl>,
    plain: bool,
    paired: Option<Instant>,
    file: bool,
    asked: Option<Instant>,
    noted: bool,
    from: Option<i64>,
}
struct Page {
    id: i64,
    url: Option<SafeUrl>,
    title: String,
    pinned: bool,
    keep: bool,
    last: i64,
    scroll: (f64, f64),
    back: Vec<String>,
    fwd: Vec<String>,
    live: Option<Live>,
    seen: Vec<Instant>,
    /** Last measured memory in MB that no other page shares, so it is really freed. Kept while the page sleeps. */
    mb: usize,
}
struct Asking {
    page: i64,
    gen: u32,
    left: usize,
    n: u64,
    unknown: bool,
    scroll: (f64, f64),
    hist: (Vec<String>, Vec<String>),
    until: Instant,
    why: Why,
}

pub struct App {
    store: Store,
    dir: PathBuf,
    env: Option<ICoreWebView2Environment>,
    env_failed: bool,
    crashes: Vec<Instant>,
    pages: Vec<Page>,
    active: i64,
    next_id: i64,
    gen: u32,
    closed: Vec<Saved>,
    marks: Vec<Mark>,
    open: HashSet<String>,
    exempt: HashSet<String>,
    blocking: Option<bool>,
    shield: Option<ICoreWebView2BrowserExtension>,
    shield_state: u8,
    settling: bool,
    spare: Option<(u32, Option<ICoreWebView2Controller>)>,
    asks: HashMap<u64, Asking>,
    next_ask: u64,
    quitting: bool,
    away: bool,
    mini: bool,
    shown: (i64, String),
    placed: Option<(i32, i32, i32, u32, bool, bool, Option<String>)>,
    dirty: bool,
    bar: Bar,
    picks: Vec<Pick>,
    history_mode: bool,
    engine: usize,
    budget: usize,
    passwords: bool,
    importing: bool,
    limits: policy::Limits,
    pub after: Option<Box<dyn FnOnce()>>,
    last_mem: (usize, i32),
    placement: WINDOWPLACEMENT,
    save_at: Option<Instant>,
    save_failed: bool,
    plain: bool,
    risks: Vec<(String, &'static str)>,
    born: Instant,
    newer: Option<update::Version>,
    /// Looking for, or downloading, an update right now.
    updating: bool,
    /// The new Igris is in place and starts with the next restart.
    swapped: bool,
    settled: bool,
}
/// Once a day.
const DAY: i64 = 24 * 3600;

pub fn log(_s: &str) {
    #[cfg(feature = "testing")]
    if let Some(p) = std::env::var_os("IGRIS_LOG") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{_s}");
            let _ = writeln!(f, "@{} {_s}", T0.get_or_init(Instant::now).elapsed().as_millis());
        }
    }
}
#[cfg(feature = "testing")]
pub static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
fn timer(id: usize, ms: u32) {
    unsafe {
        SetTimer(Some(WND.get().0), id, ms, None);
    }
}
fn stop(id: usize) {
    unsafe {
        let _ = KillTimer(Some(WND.get().0), id);
    }
}
fn button(id: i32) -> HWND {
    unsafe { GetDlgItem(Some(WND.get().0), id).unwrap_or_default() }
}
fn repaint() {
    unsafe {
        let _ = InvalidateRect(Some(WND.get().0), None, false);
    }
}
/// Toolbar and page list only, so the start page isn't drawn again for a small change beside it.
fn repaint_edges(v: &View) {
    if !v.brand {
        return repaint();
    }
    for r in [rc(0, 0, 32000, v.px(40)), rc(0, 0, v.list_w, 32000)] {
        unsafe {
            let _ = InvalidateRect(Some(WND.get().0), Some(&r), false);
        }
    }
}
fn set_text(h: HWND, s: &str) {
    if window_text(h) != s {
        QUIET.set(true);
        unsafe {
            let _ = SetWindowTextW(h, &HSTRING::from(s));
        }
        QUIET.set(false);
    }
}
fn parse_hist(s: &str) -> Option<(Vec<String>, Vec<String>)> {
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let i = v["currentIndex"].as_u64()? as usize;
    let e: Vec<String> = v["entries"].as_array()?.iter().map(|e| e["url"].as_str().unwrap_or("").to_string()).collect();
    let ok = |s: &[String]| s.iter().filter(|u| SafeUrl::parse(u).is_some()).cloned().collect::<Vec<_>>();
    Some((ok(e.get(..i)?), ok(e.get(i + 1..)?)))
}

impl App {
    pub fn new(store: Store, dir: PathBuf) -> App {
        let _ = std::fs::remove_dir_all(dir.join("import-tmp")); // leftovers if we were killed mid-import
        let saved = store.load_session().unwrap_or_default();
        let active = saved.iter().find(|p| p.active).map(|p| p.id).unwrap_or(0);
        let pages: Vec<Page> = saved
            .into_iter()
            .filter(|p| p.url.is_some())
            .map(|p| Page {
                id: p.id,
                url: p.url,
                title: p.title,
                pinned: p.pinned,
                keep: p.keep,
                last: p.last,
                scroll: p.scroll,
                back: p.back,
                fwd: p.fwd,
                live: None,
                seen: vec![],
                mb: 0,
            })
            .collect();
        let fast = cfg!(feature = "testing") && std::env::var_os("IGRIS_FAST").is_some();
        let num = |k: &str, d: usize| store.get(k).and_then(|s| s.parse().ok()).unwrap_or(d);
        let mut a = App {
            next_id: pages.iter().map(|p| p.id).max().unwrap_or(0) + 1,
            marks: store.bookmarks(),
            exempt: store.get("exempt").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(),
            engine: num("engine", 0).min(1),
            budget: 0,
            passwords: num("passwords", 0) == 1,
            env: None,
            env_failed: false,
            crashes: vec![],
            pages,
            active,
            gen: 0,
            closed: vec![],
            open: Default::default(),
            blocking: None,
            shield: None,
            shield_state: 0,
            settling: false,
            spare: None,
            asks: Default::default(),
            next_ask: 0,
            quitting: false,
            away: false,
            mini: false,
            shown: (0, String::new()),
            placed: None,
            dirty: false,
            bar: Bar::None,
            picks: vec![],
            history_mode: false,
            importing: false,
            after: None,
            last_mem: (0, 0),
            placement: Default::default(),
            save_at: None,
            save_failed: false,
            plain: false,
            risks: vec![],
            born: Instant::now(),
            newer: None,
            updating: false,
            swapped: false,
            settled: false,
            limits: if fast {
                policy::Limits { budget: 4, grace: 1, suspend: 3, close: 9, nap: 3, tight: false }
            } else {
                policy::Limits { budget: 4, grace: 10, suspend: 60, close: 600, nap: 60, tight: false }
            },
            store,
            dir,
        };
        engine::EXEMPT.set(a.exempt.clone());
        view(|v| v.list_w = if a.store.get("list").as_deref() == Some("0") { 0 } else { v.px(232) });
        if a.page(active).is_none() {
            a.active = 0;
            a.blank();
        }
        a.start_engine();
        if let Some(v) = a.store.get("updated").filter(|v| !v.is_empty()) {
            a.store.set("updated", "");
            if v == env!("CARGO_PKG_VERSION") {
                a.show_bar(Bar::Info, &format!("Igris was updated to {v}."), "OK", "");
            }
        }
        timer(T_TICK, if fast { 500 } else { 5000 });
        a
    }
    fn start_engine(&mut self) {
        if engine::create_env(&self.dir.join("Engine")).is_err() {
            self.env_failed = true;
        }
    }
    fn page(&mut self, id: i64) -> Option<&mut Page> {
        self.pages.iter_mut().find(|p| p.id == id)
    }
    fn live(&mut self, id: i64, gen: u32) -> Option<&mut Live> {
        self.page(id)?.live.as_mut().filter(|l| l.gen == gen)
    }
    fn web(&mut self, id: i64) -> Option<ICoreWebView2> {
        self.page(id)?.live.as_ref()?.web.clone()
    }
    fn blank(&mut self) {
        if let Some(i) = self.pages.iter().find(|p| p.url.is_none() && p.live.is_none()).map(|p| p.id) {
            self.select(i);
            return;
        }
        let id = self.add(None, String::new());
        self.select(id);
    }
    fn add(&mut self, url: Option<SafeUrl>, title: String) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        self.pages.push(Page {
            id,
            url,
            title,
            pinned: false,
            keep: false,
            last: now(),
            scroll: (0.0, 0.0),
            back: vec![],
            fwd: vec![],
            live: None,
            seen: vec![],
            mb: 0,
        });
        self.touch();
        id
    }
    fn touch(&mut self) {
        self.save_in(1000)
    }
    fn save_in(&mut self, ms: u64) {
        let at = Instant::now() + Duration::from_millis(ms);
        if self.dirty && self.save_at.is_some_and(|t| t <= at) {
            return;
        }
        self.dirty = true;
        self.save_at = Some(at);
        timer(T_SAVE, ms as u32);
    }
    /// The address of what is on screen. A window opened by another page can put its own content there before, or instead of, the address it was given.
    fn addr(p: &Page) -> String {
        match &p.live {
            Some(l) if !l.at.is_empty() => l.at.clone(),
            Some(l) if l.child => "about:blank".into(),
            _ => p.url.as_ref().map(|u| u.as_str().to_string()).unwrap_or_default(),
        }
    }
    fn site(p: &Page) -> String {
        safeurl::host(&App::addr(p))
    }

    // ---- running and closing pages
    /// With no page left the engine shuts itself down, and its ad-list handle dies with it. The next page starts a new one, so fetch the handle again.
    fn fresh(&mut self) {
        if self.spare.is_none() && !self.pages.iter().any(|p| p.live.is_some()) {
            self.shield = None;
            self.shield_state = 0;
            {
                self.blocking = None;
                engine::BLOCKING.set(None);
            }
            self.settling = false;
        }
    }
    fn wake(&mut self, id: i64) {
        self.fresh();
        self.gen += 1;
        let gen = self.gen;
        let Some(env) = self.env.clone() else { return };
        let act = self.active;
        let Some(p) = self.page(id) else { return };
        if p.live.is_some() || p.url.is_none() {
            return;
        }
        p.live = Some(Live {
            gen,
            ctl: None,
            web: None,
            frames: vec![],
            loading: true,
            back: false,
            fwd: false,
            audio: false,
            quiet_at: None,
            capture: false,
            downloads: 0,
            popup: false,
            pair: None,
            post: false,
            doc_post: false,
            probe: Probe::None,
            tries: 0,
            snap: Default::default(),
            hidden: (id != act).then(Instant::now),
            suspended: false,
            scroll: (p.scroll.1 > 0.0 || p.scroll.0 > 0.0).then_some(p.scroll),
            first: true,
            crashed: false,
            typed: false,
            target: p.url.clone(),
            newwin: None,
            https: None,
            pending: None,
            mb: 0,
            lean: false,
            upgrade: None,
            began: None,
            shown: false,
            child: false,
            at: String::new(),
            held: None,
            plain: false,
            paired: None,
            file: false,
            asked: None,
            noted: false,
            from: None,
        });
        log(&format!("wake {id}"));
        match self.spare.take() {
            Some((g, Some(c))) => {
                if let Some(l) = self.page(id).and_then(|p| p.live.as_mut()) {
                    l.gen = g;
                }
                self.ready(id, g, Some(c));
                return;
            }
            Some((g, None)) => {
                if let Some(l) = self.page(id).and_then(|p| p.live.as_mut()) {
                    l.gen = g;
                }
                return;
            }
            None => {}
        }
        if engine::create_view(&env, WND.get().0, id, gen).is_err() {
            if let Some(p) = self.page(id) {
                p.live = None;
            }
        }
    }
    fn warm(&mut self) {
        let a = self.active;
        if self.spare.is_some() || self.page(a).is_none_or(|p| p.live.is_some()) {
            return;
        }
        let Some(env) = self.env.clone() else { return };
        self.fresh();
        self.gen += 1;
        if engine::create_view(&env, WND.get().0, 0, self.gen).is_ok() {
            log("warm");
            self.spare = Some((self.gen, None));
        }
    }
    fn drop_spare(&mut self) {
        if let Some((_, Some(c))) = self.spare.take() {
            unsafe {
                let _ = c.Close();
            }
        }
    }
    fn sleep(&mut self, id: i64) {
        let Some(p) = self.page(id) else { return };
        let Some(l) = p.live.take() else { return };
        let (b, f, s) = l.snap.clone();
        p.back.extend(b);
        if !f.is_empty() {
            p.fwd = f;
        }
        let n = p.back.len();
        if n > 30 {
            p.back.drain(..n - 30);
        }
        p.scroll = s;
        if let Some(c) = l.ctl {
            unsafe {
                let _ = c.Close();
            }
        }
        log(&format!("sleep {id}"));
        self.touch();
    }
    fn drop_view(&mut self, id: i64) {
        if let Some(l) = self.page(id).and_then(|p| p.live.take()) {
            if let Some(c) = l.ctl {
                unsafe {
                    let _ = c.Close();
                }
            }
        }
        if matches!(&self.bar, Bar::Perm(i, ..) | Bar::Crash(i) | Bar::Http(i, _) | Bar::Held(i, ..) | Bar::Form(i, _) | Bar::Slow(i) if *i == id)
        {
            self.clear_bar();
        }
    }
    fn select(&mut self, id: i64) {
        if self.active != id {
            let old = self.active;
            if matches!(
                self.bar,
                Bar::Perm(..) | Bar::Crash(_) | Bar::Http(..) | Bar::Held(..) | Bar::Form(..) | Bar::Slow(_)
            ) {
                self.clear_bar();
            }
            if let Some(p) = self.page(old) {
                p.last = now();
                if let Some(l) = &mut p.live {
                    l.hidden = Some(Instant::now());
                    if let Some(c) = &l.ctl {
                        unsafe {
                            let _ = c.SetIsVisible(false);
                        }
                    }
                } else if p.url.is_none() {
                    self.pages.retain(|p| p.id != old);
                }
            }
        }
        let new = self.active != id;
        self.active = id;
        engine::SHOWN.set(id);
        let Some(p) = self.page(id) else { return };
        p.last = now();
        if new {
            p.seen.retain(|t| t.elapsed() < Duration::from_secs(1800));
            p.seen.push(Instant::now());
        }
        let url = p.url.clone();
        if let Some(l) = &mut p.live {
            l.hidden = None;
            l.probe = Probe::None;
            l.tries = 0;
            l.suspended = false;
            if std::mem::take(&mut l.lean) {
                if let Some(w) = &l.web {
                    engine::lean(w, false);
                }
            }
        } else if url.is_some() {
            self.wake(id);
        }
        self.protect();
        let c = self.page(id).and_then(|p| p.live.as_ref()).and_then(|l| l.ctl.clone());
        self.place();
        if let Some(c) = c {
            unsafe {
                let _ = c.SetIsVisible(true);
                let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
        if self.page(id).and_then(|p| p.live.as_ref()).is_some_and(|l| l.crashed) {
            self.show_bar(Bar::Crash(id), "This page stopped working.", "Reload", "");
        }
        if let Some(u) = self.page(id).and_then(|p| p.live.as_ref()).and_then(|l| l.held.clone()) {
            self.ask_http(id, u);
        }
        self.show_address();
        self.touch();
        if url.is_none() {
            unsafe {
                let _ = SetFocus(Some(WND.get().1));
            }
        }
    }
    /// Blocking is a setting of the whole engine profile, so it follows the page on screen.
    /// True when the ad list is being switched. The engine drops pages that are loading at that moment, so loads wait for `ShieldSet`.
    fn protect(&mut self) -> bool {
        let id = self.active;
        let Some(p) = self.page(id) else { return false };
        let h = p
            .live
            .as_ref()
            .and_then(|l| l.target.as_ref())
            .or(p.url.as_ref())
            .map(|u| safeurl::host(u.as_str()))
            .unwrap_or_default();
        let on = !self.exempt.contains(&h);
        if self.blocking != Some(on) {
            if let Some(w) = self.pages.iter().find_map(|p| p.live.as_ref()?.web.clone()) {
                engine::set_blocking(&w, on);
                if let Some(e) = &self.shield {
                    self.settling = true;
                    engine::shield_on(e, on);
                }
                self.blocking = Some(on);
                engine::BLOCKING.set(Some(on));
                return self.settling;
            }
        }
        false
    }
    fn load(&mut self, id: i64, u: SafeUrl) {
        let wait = self.settling;
        if let Some(l) = self.page(id).and_then(|p| p.live.as_mut()) {
            if wait {
                l.pending = Some(u);
            } else if let Some(w) = &l.web {
                unsafe {
                    let _ = w.Navigate(&HSTRING::from(u.as_str()));
                }
            }
        }
    }
    /// The page on screen moved to a site with a different setting: switch, then load it again under that setting. Never resends a form.
    fn resync(&mut self, id: i64) {
        if id != self.active || self.page(id).and_then(|p| p.live.as_ref()).is_none_or(|l| l.doc_post) {
            return;
        }
        if self.protect() {
            if let Some(p) = self.page(id) {
                let u = p.url.clone();
                if let Some(l) = &mut p.live {
                    l.pending = l.target.clone().or(u);
                }
            }
        }
    }
    fn go(&mut self, id: i64, u: SafeUrl, typed: bool) {
        let Some(p) = self.page(id) else { return };
        p.last = now();
        if let Some(l) = &mut p.live {
            l.held = None;
            l.https = None;
            l.typed = typed;
            l.target = Some(u.clone());
            if l.web.is_some() {
                self.protect();
                self.load(id, u);
            } else {
                p.url = Some(u);
            }
        } else {
            p.url = Some(u);
            p.scroll = (0.0, 0.0);
            self.wake(id);
            if let Some(l) = self.page(id).and_then(|p| p.live.as_mut()) {
                l.typed = typed;
            }
        }
        // Typed without https://: if there is no secure site, the plain one can be offered.
        if std::mem::take(&mut self.plain) && typed {
            if let Some(l) = self.page(id).and_then(|p| p.live.as_mut()) {
                l.https = l
                    .target
                    .as_ref()
                    .filter(|u| !safeurl::ENGINES.iter().any(|e| u.as_str().starts_with(e.1)))
                    .and_then(safeurl::plain);
                l.plain = l.https.is_some();
            }
        }
        if id == self.active {
            self.focus_page();
            self.show_address();
        }
        self.touch();
    }
    fn open_page(&mut self, u: SafeUrl, title: String) {
        if let Some(i) = self.pages.iter().find(|p| p.url.as_ref() == Some(&u)).map(|p| p.id) {
            self.select(i);
            return;
        }
        let id = self.add(Some(u), title);
        self.select(id);
    }
    fn focus_page(&mut self) {
        let a = self.active;
        match self.page(a).and_then(|p| p.live.as_ref()).and_then(|l| l.ctl.clone()) {
            Some(c) => unsafe {
                let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            },
            None => unsafe {
                let _ = SetFocus(Some(WND.get().0));
            },
        }
    }
    /// Ask a page (and every frame in it) whether closing it would lose anything.
    fn ask(&mut self, id: i64, why: Why) {
        self.next_ask += 1;
        let k = self.next_ask;
        let Some(l) = self.page(id).and_then(|p| p.live.as_mut()) else { return };
        let (gen, Some(w)) = (l.gen, l.web.clone()) else { return };
        let leaving = matches!(why, Why::Final | Why::User);
        if leaving && std::mem::take(&mut l.suspended) {
            engine::resume(&w);
        }
        l.frames.retain(engine::alive);
        let fr = if why == Why::Peek { vec![] } else { l.frames.clone() };
        if matches!(why, Why::Probe | Why::Final) {
            l.probe = Probe::Running;
        }
        let mut left = 2;
        let q = move |kind| move |reply| post(Ev::Asked { id: k, kind, reply });
        let mut bad = !engine::exec(&w, &engine::ask_main(leaving), q(0));
        bad |= !engine::nav_history(&w, q(1));
        for f in &fr {
            if engine::exec_frame(f, &engine::ask_frame(leaving), q(2)) {
                left += 1;
            } else {
                bad |= engine::alive(f);
            }
        }
        self.asks.insert(
            k,
            Asking {
                page: id,
                gen,
                left,
                n: 0,
                unknown: bad,
                scroll: (0.0, 0.0),
                hist: Default::default(),
                until: Instant::now() + Duration::from_millis(if why == Why::User { 1500 } else { 500 }),
                why,
            },
        );
        timer(T_ASK, 50);
    }
    fn asked(&mut self, k: u64, kind: u8, reply: String) {
        let Some(a) = self.asks.get_mut(&k) else { return };
        a.left -= 1;
        let v: serde_json::Value = serde_json::from_str(&reply).unwrap_or_default();
        match kind {
            0 => {
                a.scroll = (v["x"].as_f64().unwrap_or(0.0), v["y"].as_f64().unwrap_or(0.0));
                match v["k"].as_u64() {
                    Some(n) => a.n |= n,
                    None => a.unknown = true,
                }
            }
            1 => match parse_hist(&reply) {
                Some(h) => a.hist = h,
                None => a.unknown = true,
            },
            _ => match v.as_u64() {
                Some(n) => a.n |= n,
                None => a.unknown |= reply.is_empty(),
            },
        }
        if a.left == 0 {
            self.answered(k);
        }
    }
    fn answered(&mut self, k: u64) {
        let Some(a) = self.asks.remove(&k) else { return };
        let late = a.left > 0;
        if self.asks.is_empty() {
            stop(T_ASK);
        }
        let (unsaved, recent, file) = (a.n & 9 != 0, a.n & 2 != 0, a.n & 4 != 0);
        let mut moved = false;
        let mut sleep = false;
        let mut was_kept = false;
        if let Some(l) = self.live(a.page, a.gen) {
            was_kept = l.probe == Probe::Keep;
            if !late {
                let s = (a.hist.0, a.hist.1, a.scroll);
                moved = l.snap != s || !l.noted;
                l.snap = s;
                l.noted = true;
            }
            if a.why != Why::Peek && !late {
                l.file = file;
            }
            if l.hidden.is_some() && matches!(a.why, Why::Probe | Why::Final) {
                l.tries = l.tries.saturating_add(1);
                l.asked = Some(Instant::now());
                // No answer in time usually means a busy moment: ask again on the next tick, and only then assume there is something to lose.
                l.probe = if a.n & 1 != 0 || l.doc_post {
                    Probe::Keep
                } else if a.n != 0 {
                    Probe::Recent
                } else if a.unknown || late {
                    if l.tries < 4 {
                        Probe::None
                    } else {
                        Probe::Keep
                    }
                } else {
                    sleep = a.why == Why::Final;
                    Probe::Safe
                };
            }
            if a.why != Why::Peek {
                log(&format!(
                    "asked {} edited={unsaved} recent={recent} file={file} unknown={} late={late} post={}",
                    a.page, a.unknown, l.doc_post
                ));
            }
        }
        if a.why == Why::Peek {
            if moved {
                self.touch();
            }
            return;
        }
        if sleep {
            let p = self.page(a.page).is_some_and(|p| !App::protected(p));
            if p {
                self.sleep(a.page);
            }
        }
        if a.why == Why::User {
            let id = a.page;
            let Some(p) = self.page(id) else { return };
            let name = if p.title.is_empty() { App::site(p) } else { p.title.clone() };
            let busy = p.live.as_ref().is_some_and(|l| l.downloads > 0);
            let what = if busy {
                "is still downloading. Closing it will cancel the download."
            } else if unsaved {
                "has something you typed or changed that isn't sent or saved."
            } else if file {
                "may still be sending a file you gave it."
            } else if late || a.unknown && was_kept {
                "isn't answering, so anything unsaved in it would be lost."
            } else {
                ""
            };
            if self.quitting {
                if !what.is_empty() {
                    self.risks.push((name, what));
                }
            } else if what.is_empty() {
                self.close_now(id);
            } else {
                self.after = Some(Box::new(move || {
                    if win::ask(WND.get().0, "Close this page?", &format!("“{name}” {what}")) {
                        post(Ev::Cmd(Cmd::ClosePage(-id)))
                    }
                }));
            }
        }
        if self.quitting && !self.asks.values().any(|x| x.why == Why::User) {
            self.leave();
        }
    }
    /// Every page has answered: go, or say once what would be lost, naming how many pages it concerns.
    /// Closes the normal way (it saves, and asks about unsent text), then opens again.
    fn restart(&mut self) {
        self.save();
        RESTART.set(true);
        post(Ev::CloseWindow)
    }
    /// Looks for a newer Igris on another thread. It only asks for the newest version; nothing is downloaded yet.
    fn look(&mut self, asked: bool) {
        if std::mem::replace(&mut self.updating, true) {
            return;
        }
        let h = WND.get().0 .0 as isize;
        std::thread::spawn(move || mail(h, Mail::Checked(update::check(), asked)));
    }
    fn look_daily(&mut self) {
        if self.born.elapsed() < long(60) || self.swapped || !update::ready() {
            return;
        }
        if !std::mem::replace(&mut self.settled, true) {
            update::tidy();
            crate::setup::refresh(&crate::setup::Place::new(&crate::base()));
        }
        if self.store.get("updates").as_deref() == Some("0") || self.updating || !matches!(self.bar, Bar::None) {
            return;
        }
        let since = crate::store::now() - self.store.get("update_at").and_then(|s| s.parse().ok()).unwrap_or(0);
        if !(0..DAY).contains(&since) {
            self.look(false)
        }
    }
    fn leave(&mut self) {
        let v = std::mem::take(&mut self.risks);
        let Some((name, what)) = v.first() else {
            self.quit();
            return;
        };
        self.quitting = false;
        LEAVING.set(false);
        let more = match v.len() - 1 {
            0 => String::new(),
            1 => "\n\n1 other page would lose something too.".into(),
            n => format!("\n\n{n} other pages would lose something too."),
        };
        let s = format!("“{name}” {what}{more}");
        self.after = Some(Box::new(move || {
            if win::ask(WND.get().0, "Close Igris?", &s) {
                post(Ev::ReallyQuit)
            } else {
                RESTART.set(false)
            }
        }));
    }
    fn close_page(&mut self, id: i64) {
        if self
            .page(id)
            .and_then(|p| p.live.as_ref())
            .is_some_and(|l| l.web.is_some() && !l.crashed && !(l.suspended && l.probe == Probe::Safe))
        {
            self.ask(id, Why::User)
        } else {
            self.close_now(id)
        }
    }
    fn close_now(&mut self, id: i64) {
        let Some(i) = self.pages.iter().position(|p| p.id == id) else { return };
        self.sleep(id);
        if matches!(&self.bar, Bar::Perm(x, ..) | Bar::Crash(x) | Bar::Http(x, _) | Bar::Held(x, ..) | Bar::Form(x, _) | Bar::Slow(x) if *x == id)
        {
            self.clear_bar();
        }
        let Some(i) = self.pages.iter().position(|p| p.id == id).or(Some(i)).filter(|i| *i < self.pages.len()) else {
            return;
        };
        let p = self.pages.remove(i);
        if p.url.is_some() {
            self.closed.push(Saved {
                id: 0,
                url: p.url,
                title: p.title,
                pinned: p.pinned,
                keep: p.keep,
                active: false,
                last: p.last,
                scroll: p.scroll,
                back: p.back,
                fwd: p.fwd,
            });
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        if self.active == id {
            match self.pages.iter().max_by_key(|p| (p.live.is_some(), p.last)).map(|p| p.id) {
                Some(n) if self.pages.iter().any(|p| p.live.is_some()) || self.pages.iter().any(|p| !p.pinned) => {
                    self.select(n)
                }
                _ => {
                    self.active = 0;
                    self.blank()
                }
            }
        }
        self.touch();
    }
    fn protected(p: &Page) -> bool {
        let Some(l) = &p.live else { return false };
        p.keep
            || l.web.is_none()
            || l.audio
            || l.quiet_at.is_some_and(|t| t.elapsed() < Duration::from_secs(600))
            || l.capture
            || l.downloads > 0
            || l.file
            || l.popup
            || App::paired(l)
            || l.doc_post
            || l.loading && l.hidden.is_some_and(|t| t.elapsed() < Duration::from_secs(30))
    }
    /// A window and the page that opened it (sign-in, payment) talk to each other: neither sleeps while that may still be going on.
    fn paired(l: &Live) -> bool {
        l.pair.is_some() && (l.popup || l.paired.is_some_and(|t| t.elapsed() < long(900)))
    }
    fn tick(&mut self) {
        #[cfg(feature = "testing")]
        TICKS.set(TICKS.get() + 1);
        engine::check_downloads();
        self.look_daily();
        let mut li = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        unsafe {
            let _ = GetLastInputInfo(&mut li);
        }
        let idle = unsafe { windows::Win32::System::SystemInformation::GetTickCount() }.wrapping_sub(li.dwTime);
        if !self.mini && (idle < 15000 || cfg!(feature = "testing")) {
            let a = self.active;
            if self.page(a).and_then(|p| p.live.as_ref()).is_some_and(|l| l.shown && !l.loading && !l.crashed) {
                self.ask(a, Why::Peek);
            }
        }
        for l in self.pages.iter_mut().filter_map(|p| p.live.as_mut()) {
            if l.probe == Probe::Recent && l.asked.is_none_or(|t| t.elapsed() > long(600)) {
                l.probe = Probe::None;
                l.tries = 0;
            }
        }
        let gb = win::free_ram() >> 30;
        let act = self.active;
        let mut lim = self.limits;
        lim.budget = if self.budget > 0 {
            self.budget
        } else {
            match gb {
                0..=1 => 3,
                2..=7 => 4,
                _ => 6,
            }
        };
        lim.tight = lim.nap == 60 && gb < 2;
        let mini = self.mini;
        let ids: HashSet<i64> = self.pages.iter().filter(|p| p.live.is_some()).map(|p| p.id).collect();
        for p in &mut self.pages {
            if let Some(l) = &mut p.live {
                if l.pair.is_some_and(|i| !ids.contains(&i)) {
                    l.pair = None;
                }
            }
        }
        let v: Vec<policy::P> = self
            .pages
            .iter()
            .filter_map(|p| {
                let l = p.live.as_ref()?;
                Some(policy::P {
                    id: p.id,
                    visible: p.id == act && !mini,
                    protected: Self::protected(p) || p.id == act && l.hidden.is_none_or(|t| t.elapsed() < long(1800)),
                    busy: l.audio || l.capture || l.downloads > 0 || l.file || Self::paired(l) || p.keep,
                    hidden: l.hidden.map(|t| t.elapsed().as_secs()).unwrap_or(0),
                    probe: l.probe,
                    suspended: l.suspended || l.crashed,
                    mb: l.mb,
                    returns: p.seen.len().saturating_sub(1),
                })
            })
            .collect();
        for a in policy::plan(&v, lim) {
            log(&format!("plan {a:?}"));
            match a {
                Act::Probe(i) => self.ask(i, Why::Probe),
                Act::Close(i) => self.ask(i, Why::Final),
                Act::Suspend(i) => {
                    if let Some(w) = self.web(i) {
                        let gen = self.page(i).and_then(|p| p.live.as_ref()).map_or(0, |l| l.gen);
                        engine::suspend(&w, move || post(Ev::Web { page: i, gen, ev: WebEv::Awake }));
                        if let Some(l) = self.page(i).and_then(|p| p.live.as_mut()) {
                            l.suspended = true;
                        }
                    }
                }
            }
        }
        for l in self.pages.iter_mut().filter(|p| p.id != act || mini).filter_map(|p| p.live.as_mut()) {
            if !l.lean && !l.audio && !l.capture && l.hidden.is_none_or(|t| t.elapsed().as_secs() >= lim.grace) {
                if let Some(w) = &l.web {
                    engine::lean(w, true);
                    l.lean = true;
                }
            }
        }
        if let (Some(e), true) = (&self.env, self.pages.iter().any(|p| p.id != act && p.live.is_some())) {
            engine::weigh(e);
        }
        self.measure();
    }
    fn measure(&mut self) {
        if unsafe { IsIconic(WND.get().0) }.as_bool() {
            return;
        }
        self.last_mem = self.env.as_ref().map(engine::memory).unwrap_or((win::private_bytes(None), 0));
    }

    // ---- what the window shows
    /// The address box always names the page on screen. Only text the person is still typing, on that same page, is left alone.
    fn show_address(&mut self) {
        let a = self.active;
        let h = WND.get().1;
        let typing = self.away || unsafe { GetFocus() } == h;
        let now = window_text(h);
        if typing && self.shown.0 == a && now != self.shown.1 {
            return;
        }
        if self.shown.0 != a {
            self.away = false;
        }
        let u = self.page(a).map(|p| App::addr(p)).unwrap_or_default();
        let t = if typing { u } else { safeurl::display(&u) };
        if t != now {
            set_text(h, &t);
            if typing {
                unsafe {
                    SendMessageW(h, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
            }
        }
        self.shown = (a, t);
    }
    /// A question nobody answered counts as no.
    fn drop_bar(b: Bar) {
        match b {
            Bar::Perm(_, r, _) => r.answer(false),
            Bar::Held(_, r, _) => r.answer(false),
            _ => {}
        }
    }
    fn show_bar(&mut self, b: Bar, text: &str, yes: &str, no: &str) {
        RISKY.set(matches!(b, Bar::Held(..) | Bar::Form(..) | Bar::Http(..)));
        for id in [B_YES, B_NO] {
            unsafe {
                let _ = InvalidateRect(Some(button(id)), None, false);
            }
        }
        App::drop_bar(std::mem::replace(&mut self.bar, b));
        view(|v| v.bar = Some(text.into()));
        for (id, t) in [(B_YES, yes), (B_NO, no)] {
            unsafe {
                let _ = SetWindowTextW(button(id), &HSTRING::from(t));
                let _ = ShowWindow(button(id), if t.is_empty() { SW_HIDE } else { SW_SHOWNA });
            }
        }
        self.place();
    }
    fn clear_bar(&mut self) {
        App::drop_bar(std::mem::replace(&mut self.bar, Bar::None));
        view(|v| v.bar = None);
        for id in [B_YES, B_NO] {
            unsafe {
                let _ = ShowWindow(button(id), SW_HIDE);
            }
        }
        self.place();
    }
    fn place(&mut self) {
        unsafe {
            let (h, addr, list, _) = WND.get();
            let mut c = RECT::default();
            let _ = GetClientRect(h, &mut c);
            if c.right == 0 {
                return;
            }
            let (l, px, ins, full, home) =
                view(|v| (layout(v, c.right, c.bottom), v.dpi as i32, v.insecure, v.full, v.brand));
            let p = |x: i32| x * px / 96;
            let mv = |w: HWND, r: RECT, show: bool| {
                let _ = SetWindowPos(
                    w,
                    None,
                    r.left,
                    r.top,
                    (r.right - r.left).max(0),
                    (r.bottom - r.top).max(0),
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW },
                );
            };
            let mut a = l.addr;
            a.left += p(if ins { 86 } else { 16 });
            a.right -= p(16);
            a.top += p(8);
            a.bottom -= p(4);
            if home && !full {
                a = l.addr;
                let y = (a.top + a.bottom) / 2;
                a = rc(a.left + p(56), y - p(11), a.right - p(28), y + p(13));
            }
            SendMessageW(
                addr,
                WM_SETFONT,
                Some(WPARAM(view(|v| if home { v.find } else { v.ui }).0 as usize)),
                Some(LPARAM(0)),
            );
            mv(addr, a, !full);
            mv(list, l.list, l.list.right > 0);
            let b = l.bar;
            if b.bottom > b.top {
                let y = b.top + p(8);
                let w = p(96);
                let two = IsWindowVisible(button(B_NO)).as_bool()
                    || matches!(
                        self.bar,
                        Bar::Perm(..)
                            | Bar::Update
                            | Bar::Newer
                            | Bar::Card(_)
                            | Bar::Http(..)
                            | Bar::Held(..)
                            | Bar::Form(..)
                            | Bar::Slow(_)
                    );
                if two {
                    mv(button(B_NO), rc(b.right - p(12) - w, y, b.right - p(12), y + p(28)), true);
                }
                let r = b.right - p(12) - if two { w + p(8) } else { 0 };
                mv(button(B_YES), rc(r - w, y, r, y + p(28)), true);
            }
            let act = self.active;
            if let Some(k) =
                self.page(act).and_then(|p| p.live.as_ref()).filter(|l| !l.crashed).and_then(|l| l.ctl.as_ref())
            {
                engine::bounds(k, l.content);
                let _ = k.NotifyParentWindowPositionChanged();
            }
            view(|v| {
                let k = (c.right, c.bottom, v.list_w, v.dpi, v.full, v.brand, v.bar.clone());
                if self.placed.as_ref() == Some(&k) {
                    repaint_edges(v)
                } else {
                    repaint();
                    self.placed = Some(k);
                }
            });
        }
    }
    fn icon(&self, h: &str) {
        if !h.is_empty() && !icon_known(h) {
            let b = self.store.icon(h);
            icon_set(h, b.as_deref());
        }
    }
    fn rows(&self) -> Vec<Row> {
        let mut r = vec![];
        let week = now() - 7 * 86400;
        let row = |kind, text: &str| Row {
            kind,
            text: text.into(),
            host: String::new(),
            indent: 0,
            selected: false,
            asleep: false,
            closable: false,
            badge: None,
        };
        r.push(row(RowKind::New, "New page"));
        let pr = |p: &Page, r: &mut Vec<Row>| {
            let host = App::site(p);
            self.icon(&host);
            let l = p.live.as_ref();
            let t = if !p.title.is_empty() {
                p.title.clone()
            } else if p.url.is_some() {
                host.clone()
            } else {
                "New page".into()
            };
            r.push(Row {
                selected: p.id == self.active,
                asleep: l.is_none() && p.url.is_some(),
                closable: true,
                badge: if l.is_some_and(|l| l.capture) {
                    Some(brand::CAMERA)
                } else if l.is_some_and(|l| l.audio) {
                    Some(brand::SOUND)
                } else if p.keep {
                    Some(brand::PIN)
                } else {
                    None
                },
                host,
                ..row(RowKind::Page(p.id), &t)
            });
        };
        let sect = |name: &'static str, open: bool, f: &dyn Fn(&Page) -> bool, r: &mut Vec<Row>| {
            let v: Vec<&Page> = self.pages.iter().filter(|p| f(p)).collect();
            if v.is_empty() {
                return;
            }
            r.push(row(
                RowKind::Header(open, name),
                &if open { name.to_string() } else { format!("{name} ({})", v.len()) },
            ));
            if open {
                for p in v {
                    pr(p, r);
                }
            }
        };
        let old = |p: &Page| !p.pinned && !p.keep && p.last < week && p.live.is_none() && p.id != self.active;
        sect("Pinned", !self.open.contains("-Pinned"), &|p| p.pinned, &mut r);
        sect("Open", !self.open.contains("-Open"), &|p| !p.pinned && !old(p), &mut r);
        sect("Earlier", self.open.contains("Earlier"), &old, &mut r);
        let n = self.marks.iter().filter(|m| m.url.is_some()).count();
        if n > 0 {
            let o = self.open.contains("Bookmarks");
            r.push(row(
                RowKind::Header(o, "Bookmarks"),
                &if o { "Bookmarks".into() } else { format!("Bookmarks ({n})") },
            ));
            if o {
                let mut kids: HashMap<&str, Vec<&Mark>> = HashMap::new();
                for m in &self.marks {
                    kids.entry(&m.parent).or_default().push(m);
                }
                self.mark_rows(&kids, "", 0, &mut r);
            }
        }
        r
    }
    fn mark_rows(&self, kids: &HashMap<&str, Vec<&Mark>>, parent: &str, depth: i32, r: &mut Vec<Row>) {
        if depth > 20 {
            return;
        }
        for m in kids.get(parent).into_iter().flatten() {
            let base = Row {
                kind: RowKind::Gap,
                text: m.title.clone(),
                host: String::new(),
                indent: depth.min(6),
                selected: false,
                asleep: false,
                closable: false,
                badge: None,
            };
            match &m.url {
                None => {
                    let o = self.open.contains(&m.guid);
                    r.push(Row { kind: RowKind::Folder(m.guid.clone(), o), ..base });
                    if o {
                        self.mark_rows(kids, &m.guid, depth + 1, r);
                    }
                }
                Some(u) => {
                    let host = safeurl::host(u);
                    self.icon(&host);
                    r.push(Row {
                        kind: RowKind::Mark(m.guid.clone(), u.clone()),
                        text: if m.title.is_empty() { host.clone() } else { m.title.clone() },
                        host,
                        ..base
                    })
                }
            }
        }
    }
    /// Percent of memory the sleeping pages give back. Counts only pages that were measured while they ran, so it can be too low but not made up.
    fn saving(&self) -> usize {
        policy::saving(self.last_mem.0 >> 20, self.pages.iter().filter(|p| p.live.is_none()).map(|p| p.mb).sum())
    }
    fn refresh(&mut self) {
        let rows = self.rows();
        let act = self.active;
        let n = self.pages.iter().filter(|p| p.live.as_ref().is_some_and(|l| !l.crashed)).count();
        let mem = self.last_mem.0 >> 20;
        let (imp, failed, engine_ready) = (self.importing, self.env_failed, self.env.is_some());
        let ex = self.exempt.clone();
        let Some(p) = self.page(act) else { return };
        let l = p.live.as_ref();
        let u = Some(App::addr(p)).filter(|a| a.starts_with("http"));
        let host = u.as_deref().map(safeurl::host).unwrap_or_default();
        let showing = l.is_some_and(|l| l.web.is_some() && !l.crashed);
        let brand0 = p.url.is_none() && l.is_none();
        let blank = if failed {
            (
                "Igris needs the WebView2 Runtime".to_string(),
                "It is a free part of Windows. Get it from Microsoft, then open Igris again.".to_string(),
            )
        } else if showing {
            Default::default()
        } else if brand0 {
            (
                "New page".to_string(),
                if imp {
                    "Bringing your things over from Chrome…".into()
                } else {
                    "Light on memory. Tough on ads and trackers.".into()
                },
            )
        } else if l.is_some_and(|l| l.crashed) {
            ("This page stopped".into(), String::new())
        } else {
            (p.title.clone(), if engine_ready { "Opening…".into() } else { "Starting…".into() })
        };
        let brand = p.url.is_none() && l.is_none() && !failed;
        let ins = u.as_deref().is_some_and(|u| {
            u.starts_with("http://") && !matches!(host.as_str(), "localhost" | "127.0.0.1")
                || u.starts_with("https://") && engine::BAD_CERT.with_borrow(|b| b.contains(&host))
        });
        let (b, f) = (l.is_some_and(|l| l.back) || !p.back.is_empty(), l.is_some_and(|l| l.fwd) || !p.fwd.is_empty());
        let loading = l.is_some_and(|l| l.loading && !l.crashed);
        let title = if p.title.is_empty() { "Igris".to_string() } else { format!("{} - Igris", p.title) };
        let z = self.pages.iter().filter(|p| p.live.is_none() && p.url.is_some()).count();
        let save = self.saving();
        let mut status = if n == 0 {
            if z > 0 {
                format!("{z} asleep")
            } else {
                String::new()
            }
        } else if mem == 0 {
            format!("{n} running")
        } else {
            format!("{n} running · {mem} MB")
        };
        if save > 0 {
            status.push_str(&format!(" · saving {save}%"));
        } else if n > 0 && z > 0 {
            status.push_str(&format!(" · {z} asleep"));
        }
        let (changed, same_shape, re) = view(|v| {
            let ch = v.rows != rows;
            let same = v.rows.len() == rows.len()
                && v.rows.iter().zip(&rows).all(|(a, b)| a.text == b.text && a.asleep == b.asleep);
            let re = v.brand != brand || v.insecure != ins;
            let top = (v.back, v.fwd, v.loading, v.shield, v.page)
                != (b, f, loading, u.as_ref().map(|_| !ex.contains(&host)), u.is_some())
                || v.status != status;
            let page = v.blank != blank || v.brand != brand;
            v.rows = rows;
            v.back = b;
            v.fwd = f;
            v.loading = loading;
            v.page = u.is_some();
            v.shield = u.as_ref().map(|_| !ex.contains(&host));
            v.insecure = ins;
            v.status = status;
            v.blank = blank;
            v.brand = brand;
            if page {
                repaint();
            } else if top {
                repaint_edges(v);
            }
            (ch, same, re)
        });
        let (h, _, list, _) = WND.get();
        unsafe {
            if window_text(h) != title {
                let _ = SetWindowTextW(h, &HSTRING::from(title));
            }
            if changed {
                if !same_shape {
                    let s = |m, w: usize, l: isize| SendMessageW(list, m, Some(WPARAM(w)), Some(LPARAM(l)));
                    let top = s(LB_GETTOPINDEX, 0, 0).0;
                    let t: Vec<HSTRING> = view(|v| {
                        v.rows
                            .iter()
                            .map(|r| {
                                HSTRING::from(if r.asleep {
                                    format!("{}, not running", r.text)
                                } else {
                                    r.text.clone()
                                })
                            })
                            .collect()
                    });
                    s(WM_SETREDRAW, 0, 0);
                    s(LB_RESETCONTENT, 0, 0);
                    for x in &t {
                        s(LB_ADDSTRING, 0, x.as_ptr() as isize);
                    }
                    s(LB_SETTOPINDEX, top.max(0) as usize, 0);
                    s(WM_SETREDRAW, 1, 0);
                }
                if let Some(i) = view(|v| v.rows.iter().position(|r| r.selected)) {
                    if GetFocus() != list {
                        SendMessageW(list, LB_SETCURSEL, Some(WPARAM(i)), None);
                    }
                }
                let _ = InvalidateRect(Some(list), None, true);
            }
        }
        if re {
            self.place();
        }
    }

    // ---- address box
    fn suggest(&mut self) {
        let text = window_text(WND.get().1);
        let t = text.trim().to_string();
        let mut v = vec![];
        let mut picks = vec![];
        if !self.history_mode {
            if let Some(u) = safeurl::from_input(&t, self.engine) {
                let search = u.as_str().starts_with(safeurl::ENGINES[self.engine].1);
                v.push(if search {
                    (brand::SEARCH, t.clone(), format!("Search {}", safeurl::ENGINES[self.engine].0))
                } else {
                    (brand::GLOBE, safeurl::display(u.as_str()), "Go to this address".into())
                });
                picks.push(Pick::Go(u, true));
            }
        }
        let low = t.to_lowercase();
        let words: Vec<&str> = low.split_whitespace().collect();
        if !words.is_empty() {
            for p in self
                .pages
                .iter()
                .filter(|p| p.id != self.active && p.url.is_some())
                .filter(|p| {
                    let s = format!("{} {}", p.title, p.url.as_ref().unwrap().as_str()).to_lowercase();
                    words.iter().all(|w| s.contains(w))
                })
                .take(3)
            {
                v.push((brand::PAGE, p.title.clone(), "Already open".into()));
                picks.push(Pick::Page(p.id));
            }
        }
        let hits = if !t.is_empty() || self.history_mode {
            self.store.suggest(&t, if self.history_mode { 12 } else { 6 })
        } else {
            vec![]
        };
        let top = hits.first().map(|h| h.url.split('/').nth(2).unwrap_or("").trim_start_matches("www.").to_string());
        for h in hits {
            if let Some(u) = SafeUrl::parse(&h.url) {
                let d = safeurl::display(&h.url);
                v.push((
                    if h.bookmarked { brand::STAR } else { brand::CLOCK },
                    if h.title.is_empty() { d.clone() } else { h.title },
                    d,
                ));
                picks.push(Pick::Go(u, false));
            }
        }
        // Finish a site name you visit often, the way Chrome does.
        if TYPING.get() && !t.is_empty() && !t.contains([' ', '/', ':']) && !self.history_mode {
            if let Some(h) = top {
                if h.len() > low.len() && h.starts_with(&low) && text == t {
                    let a = WND.get().1;
                    set_text(a, &format!("{t}{}", &h[low.len()..]));
                    unsafe {
                        SendMessageW(a, EM_SETSEL, Some(WPARAM(t.encode_utf16().count())), Some(LPARAM(-1)));
                    }
                    if let Some(u) = safeurl::from_input(&h, self.engine) {
                        v[0] = (brand::GLOBE, h.clone(), "Go to this address".into());
                        picks[0] = Pick::Go(u, true);
                    }
                }
            }
        }
        TYPING.set(false);
        self.picks = picks;
        self.popup(v);
    }
    fn popup(&mut self, v: Vec<(&'static str, String, String)>) {
        unsafe {
            let (h, _, _, pop) = WND.get();
            if v.is_empty() {
                let _ = ShowWindow(pop, SW_HIDE);
                view(|x| x.sugg.clear());
                return;
            }
            let n = v.len() as i32;
            let mut c = RECT::default();
            let _ = GetClientRect(h, &mut c);
            let hm = self.history_mode;
            let (a, hh) = view(|x| {
                x.sugg = v;
                x.sel = if hm { -1 } else { 0 };
                (layout(x, c.right, c.bottom).addr, x.px(32) * n + x.px(10))
            });
            let mut p = POINT { x: a.left, y: a.bottom + 3 };
            let _ = ClientToScreen(h, &mut p);
            let _ = SetWindowPos(pop, Some(HWND_TOP), p.x, p.y, a.right - a.left, hh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let _ = InvalidateRect(Some(pop), None, false);
        }
    }
    fn pick(&mut self, i: usize) {
        let Some(p) = self.picks.get(i).cloned() else { return };
        self.popup(vec![]);
        self.history_mode = false;
        match p {
            Pick::Page(id) => {
                self.leave_address();
                self.select(id)
            }
            Pick::Go(u, t) => {
                self.plain = t && !window_text(WND.get().1).trim().to_ascii_lowercase().starts_with("http");
                self.leave_address();
                let a = self.active;
                self.go(a, u, t)
            }
        }
    }
    fn leave_address(&mut self) {
        self.away = false;
        self.popup(vec![]);
        unsafe {
            let _ = SetFocus(Some(WND.get().0));
        }
        self.show_address();
    }

    pub fn save(&mut self) {
        self.dirty = false;
        self.save_at = None;
        stop(T_SAVE);
        let act = self.active;
        let v: Vec<Saved> = self
            .pages
            .iter()
            .map(|p| {
                let mut s = Saved {
                    id: p.id,
                    url: p.url.clone(),
                    title: p.title.clone(),
                    pinned: p.pinned,
                    keep: p.keep,
                    active: p.id == act,
                    last: p.last,
                    scroll: p.scroll,
                    back: p.back.clone(),
                    fwd: p.fwd.clone(),
                };
                if let Some(l) = &p.live {
                    s.back.extend(l.snap.0.clone());
                    if !l.snap.1.is_empty() {
                        s.fwd = l.snap.1.clone();
                    }
                    if l.noted {
                        s.scroll = l.snap.2;
                    } else if l.shown && l.scroll.is_none() {
                        s.scroll = (0.0, 0.0);
                    }
                }
                s
            })
            .collect();
        match self.store.save_session(&v) {
            Ok(()) => self.save_failed = false,
            Err(e) => {
                log(&format!("save failed {e}"));
                self.save_in(5000);
                if !std::mem::replace(&mut self.save_failed, true) && matches!(self.bar, Bar::None) && !self.quitting {
                    self.show_bar(
                        Bar::Info,
                        "Your pages can't be saved right now. The disk may be full. Igris will keep trying.",
                        "OK",
                        "",
                    );
                }
            }
        }
    }
    fn quit(&mut self) {
        LEAVING.set(true);
        unsafe {
            let h = WND.get().0;
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            if view(|v| v.full) {
                p = self.placement;
            } else {
                let _ = GetWindowPlacement(h, &mut p);
            }
            let r = p.rcNormalPosition;
            self.store.set(
                "window",
                &format!(
                    "{},{},{},{},{}",
                    r.left,
                    r.top,
                    r.right,
                    r.bottom,
                    (p.showCmd == SW_SHOWMAXIMIZED.0 as u32) as i32
                ),
            );
            self.save();
            if RESTART.get() {
                if let Ok(x) = std::env::current_exe() {
                    let _ = std::process::Command::new(x)
                        .arg("--data")
                        .arg(&self.dir)
                        .arg("--after")
                        .arg(std::process::id().to_string())
                        .spawn();
                }
            }
            let _ = ShowWindow(h, SW_HIDE);
            self.drop_spare();
            for p in &mut self.pages {
                if let Some(c) = p.live.take().and_then(|l| l.ctl) {
                    let _ = c.Close();
                }
            }
            let _ = DestroyWindow(h);
        }
    }
    fn fullscreen(&mut self, on: bool, site: bool) {
        if view(|v| v.full) == on {
            return;
        }
        unsafe {
            let h = WND.get().0;
            if on {
                self.placement.length = size_of::<WINDOWPLACEMENT>() as u32;
                let _ = GetWindowPlacement(h, &mut self.placement);
                let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
                let a = self.active;
                let host = Some(self.page(a).map(|p| App::site(p)).unwrap_or_default())
                    .filter(|h| !h.is_empty())
                    .unwrap_or("This page".into());
                view(|v| {
                    v.full = true;
                    v.bars = true;
                    v.full_hint = format!(
                        "{} full screen. Press {} to leave.",
                        if site { format!("{host} is") } else { "Igris is".into() },
                        if site { "Esc" } else { "F11" }
                    );
                });
                let s = GetWindowLongPtrW(h, GWL_STYLE);
                SetWindowLongPtrW(h, GWL_STYLE, s & !(WS_OVERLAPPEDWINDOW.0 as isize));
                let r = m.rcMonitor;
                let _ = SetWindowPos(
                    h,
                    Some(HWND_TOP),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_FRAMECHANGED,
                );
                timer(T_FULL, 2500);
            } else {
                view(|v| v.full = false);
                stop(T_FULL);
                let s = GetWindowLongPtrW(h, GWL_STYLE);
                SetWindowLongPtrW(h, GWL_STYLE, s | WS_OVERLAPPEDWINDOW.0 as isize);
                let _ = SetWindowPlacement(h, &self.placement);
                let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
            }
        }
        self.place();
    }

    pub fn handle(&mut self, e: Ev) {
        match e {
            Ev::Layout => {
                self.popup(vec![]);
                self.place();
                let m = unsafe { IsIconic(WND.get().0) }.as_bool();
                if m != self.mini {
                    self.mini = m;
                    let a = self.active;
                    if !m && self.page(a).is_some_and(|p| p.live.is_none() && p.url.is_some()) {
                        self.wake(a);
                    }
                    if let Some(l) = self.page(a).and_then(|p| p.live.as_mut()) {
                        l.hidden = m.then(Instant::now);
                        l.probe = Probe::None;
                        l.tries = 0;
                        l.suspended = false;
                        if let Some(c) = &l.ctl {
                            unsafe {
                                let _ = c.SetIsVisible(!m);
                            }
                        }
                        if let Some(w) = &l.web {
                            l.lean = m && !l.audio && !l.capture;
                            engine::lean(w, l.lean);
                        }
                    }
                }
            }
            Ev::Moved => {
                self.popup(vec![]);
                let a = self.active;
                if let Some(c) = self.page(a).and_then(|p| p.live.as_ref()).and_then(|l| l.ctl.as_ref()) {
                    unsafe {
                        let _ = c.NotifyParentWindowPositionChanged();
                    }
                }
                return;
            }
            Ev::Dpi => {
                view(|v| {
                    if v.list_w > 0 {
                        v.list_w = v.px(232);
                    }
                    unsafe {
                        let f = |h: HWND, f: HFONT| {
                            SendMessageW(h, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(0)))
                        };
                        f(WND.get().1, v.ui);
                        f(WND.get().2, v.ui);
                        for b in [B_YES, B_NO] {
                            f(button(b), v.ui);
                        }
                        SendMessageW(WND.get().2, LB_SETITEMHEIGHT, Some(WPARAM(0)), Some(LPARAM(v.px(32) as isize)));
                    }
                });
                unsafe {
                    let _ = RedrawWindow(Some(WND.get().0), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
                }
                self.place()
            }
            Ev::Theme => {
                win::dark_frame(WND.get().0);
                unsafe {
                    let _ = SetWindowTheme(WND.get().2, w!("DarkMode_Explorer"), PCWSTR::null());
                }
                repaint()
            }
            Ev::EnvReady(None) => self.env_failed = true,
            Ev::EnvReady(Some(e)) => {
                log("env ready");
                self.env = Some(e);
                let a = self.active;
                self.wake(a)
            }
            Ev::EngineUpdate => {
                self.show_bar(Bar::Update, "A security update for the web engine is ready.", "Restart", "Later")
            }
            Ev::Shield(e) => {
                log(&format!("shield {}", e.is_some()));
                if e.is_none() {
                    self.show_bar(Bar::Info, "Ad blocking couldn't start. Tracker blocking still works. Restarting Igris usually fixes this.", "OK", "");
                }
                self.shield = e;
                self.shield_state = 2;
                {
                    self.blocking = None;
                    engine::BLOCKING.set(None);
                }
                self.protect();
                let v: Vec<(i64, SafeUrl)> = self
                    .pages
                    .iter()
                    .filter_map(|p| {
                        let l = p.live.as_ref()?;
                        (l.web.is_some() && l.first && !l.popup).then(|| Some((p.id, l.target.clone()?))).flatten()
                    })
                    .collect();
                for (i, u) in v {
                    self.load(i, u);
                }
            }
            Ev::Weights(v) => {
                for p in self.pages.iter_mut() {
                    let Some(l) = p.live.as_mut() else { continue };
                    if let Some(w) = &l.web {
                        let id = engine::frame_id(w);
                        if let Some(x) = v.iter().find(|x| x.0 == id) {
                            l.mb = x.1 >> 20;
                            p.mb = x.2 >> 20;
                        }
                    }
                }
            }
            Ev::ShieldSet => {
                self.settling = false;
                let v: Vec<(i64, SafeUrl)> =
                    self.pages.iter_mut().filter_map(|p| Some((p.id, p.live.as_mut()?.pending.take()?))).collect();
                for (i, u) in v {
                    self.load(i, u);
                }
            }
            Ev::ViewReady { page: 0, gen, ctl } => match &mut self.spare {
                Some((g, c)) if *g == gen => {
                    log("spare ready");
                    *c = ctl
                }
                _ => match self
                    .pages
                    .iter()
                    .find(|p| p.live.as_ref().is_some_and(|l| l.gen == gen && l.ctl.is_none()))
                    .map(|p| p.id)
                {
                    Some(id) => self.ready(id, gen, ctl),
                    None => {
                        if let Some(c) = ctl {
                            unsafe {
                                let _ = c.Close();
                            }
                        }
                    }
                },
            },
            Ev::ViewReady { page, gen, ctl } => self.ready(page, gen, ctl),
            Ev::Web { page, gen, ev } => {
                if self.live(page, gen).is_some() {
                    self.web_event(page, gen, ev)
                }
            }
            Ev::Asked { id, kind, reply } => self.asked(id, kind, reply),
            Ev::Timer(T_TICK) => self.tick(),
            Ev::Timer(T_SAVE) => self.save(),
            Ev::Timer(T_FULL) => {
                stop(T_FULL);
                view(|v| v.bars = false);
                self.place()
            }
            Ev::Timer(T_ASK) => {
                let t = Instant::now();
                let v: Vec<u64> = self.asks.iter().filter(|(_, a)| a.until < t).map(|(k, _)| *k).collect();
                for k in v {
                    self.answered(k);
                }
            }
            Ev::Timer(T_HTTP) => self.give_up(),
            Ev::Timer(T_SLOW) => {
                stop(T_SLOW);
                let a = self.active;
                if let Some((g, u, t)) =
                    self.page(a).and_then(|p| p.live.as_ref()).and_then(|l| Some((l.gen, l.target.clone()?, l.began?)))
                {
                    let h = safeurl::host(u.as_str());
                    if t.elapsed() >= Duration::from_millis(7500) {
                        if matches!(self.bar, Bar::None) {
                            self.show_bar(
                                Bar::Slow(a),
                                &format!("{h} isn't answering yet. Still trying."),
                                "Stop",
                                "Keep waiting",
                            );
                        }
                    } else {
                        timer(T_SLOW, 6000);
                        let full = url::Url::parse(u.as_str())
                            .ok()
                            .and_then(|u| u.host_str().map(String::from))
                            .unwrap_or_default();
                        if t.elapsed() >= Duration::from_millis(1900) {
                            let w = WND.get().0 .0 as isize;
                            std::thread::spawn(move || {
                                if names(&full).iter().any(|n| safeurl::provider_block(n)) {
                                    mail(w, Mail::Barred(a, g, h));
                                }
                            });
                        }
                    }
                }
            }
            Ev::Barred { page, gen, host } => {
                let act = self.active == page;
                if let Some(l) = self.live(page, gen) {
                    if l.began.is_none() || !l.target.as_ref().is_some_and(|u| safeurl::host(u.as_str()) == host) {
                        return;
                    }
                    log("blocked by provider");
                    l.began = None;
                    l.loading = false;
                    l.https = None;
                    l.upgrade = None;
                    if let Some(w) = &l.web {
                        unsafe {
                            let _ = w.Stop();
                        }
                    }
                    if act {
                        self.show_bar(Bar::Info, &format!("Your internet provider is blocking {host}, so it can't open here. Igris isn't blocking it."), "OK", "");
                    }
                }
            }
            Ev::Timer(T_SPARE) => {
                stop(T_SPARE);
                if unsafe { GetFocus() } != WND.get().1 {
                    self.drop_spare()
                }
            }
            Ev::Timer(_) => {}
            Ev::Press(k) => match k {
                Hot::List => self.cmd(Cmd::List),
                Hot::Back => self.cmd(Cmd::Back),
                Hot::Fwd => self.cmd(Cmd::Fwd),
                Hot::Reload => self.cmd(Cmd::Reload),
                Hot::Menu => self.menu(),
                Hot::Shield => self.shield(),
                _ => {}
            },
            Ev::Cmd(c) => self.cmd(c),
            Ev::Click { row, close } => {
                let r = view(|v| v.rows.get(row).cloned());
                if let Some(Row { kind: RowKind::Page(id), .. }) = r {
                    if close {
                        self.close_page(id)
                    } else {
                        self.select(id)
                    }
                } else {
                    self.activate(row)
                }
            }
            Ev::Activate(row) => self.activate(row),
            Ev::MiddleClick(row) => {
                if let Some(RowKind::Page(id)) = view(|v| v.rows.get(row).map(|r| r.kind.clone())) {
                    self.close_page(id)
                }
            }
            Ev::RowMenu(row) => self.row_menu(row),
            Ev::AddrAway => {
                self.away = true;
                self.popup(vec![]);
                timer(T_SPARE, 30000)
            }
            Ev::Returned(addr) => {
                if addr && self.away {
                    unsafe {
                        let _ = SetFocus(Some(WND.get().1));
                    }
                } else if ![WND.get().1, WND.get().2].contains(&unsafe { GetFocus() }) {
                    let a = self.active;
                    if self.page(a).is_some_and(|p| p.url.is_none()) {
                        unsafe {
                            let _ = SetFocus(Some(WND.get().1));
                        }
                    } else {
                        self.focus_page()
                    }
                }
            }
            Ev::AddrFocus if std::mem::take(&mut self.away) => unsafe {
                SendMessageW(WND.get().1, EM_SETSEL, Some(WPARAM(usize::MAX)), Some(LPARAM(-1)));
            },
            Ev::AddrFocus => {
                let a = self.active;
                let u = self.page(a).map(|p| App::addr(p)).unwrap_or_default();
                if !self.history_mode {
                    set_text(WND.get().1, &u);
                    self.shown = (a, u);
                }
                unsafe {
                    SendMessageW(WND.get().1, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
            }
            Ev::AddrBlur => {
                self.away = false;
                self.history_mode = false;
                self.popup(vec![]);
                self.show_address();
                timer(T_SPARE, 3000)
            }
            Ev::AddrChange => {
                self.warm();
                self.suggest()
            }
            Ev::AddrMove(d) => {
                let n = view(|v| {
                    let n = v.sugg.len() as i32;
                    if n > 0 {
                        v.sel = (v.sel + d).rem_euclid(n);
                    }
                    n
                });
                if n > 0 {
                    unsafe {
                        let _ = InvalidateRect(Some(WND.get().3), None, false);
                    }
                } else {
                    self.suggest()
                }
            }
            Ev::AddrEsc => {
                if view(|v| !v.sugg.is_empty()) {
                    self.history_mode = false;
                    self.popup(vec![])
                } else {
                    self.leave_address();
                    self.focus_page()
                }
            }
            Ev::AddrGo => {
                let s = view(|v| if v.sugg.is_empty() { -1 } else { v.sel });
                if s >= 0 {
                    self.pick(s as usize)
                } else if let Some(u) = safeurl::from_input(&window_text(WND.get().1), self.engine) {
                    self.plain = !window_text(WND.get().1).trim().to_ascii_lowercase().starts_with("http");
                    self.leave_address();
                    let a = self.active;
                    self.go(a, u, true)
                }
            }
            Ev::SuggClick(i) => self.pick(i),
            Ev::Button(id) => self.button(id),
            Ev::Imported(r) => {
                self.importing = false;
                self.marks = self.store.bookmarks();
                let mut s = format!("Imported {} bookmarks and {} history entries.", r.bookmarks, r.history);
                for n in &r.notes {
                    s.push(' ');
                    s.push_str(n);
                }
                self.show_bar(Bar::Info, &s, "OK", "")
            }
            Ev::Checked(r, asked) => {
                self.updating = false;
                // No connection: try again in an hour. Otherwise tomorrow, unless there is an update nobody has answered yet.
                let at = crate::store::now() - if r == Err(update::Fail::Offline) { DAY - 3600 } else { 0 };
                if !matches!(r, Ok(Some(_))) || asked {
                    self.store.set("update_at", &at.to_string());
                }
                match r {
                    Ok(Some(n)) => {
                        self.newer = Some(n);
                        if asked || matches!(self.bar, Bar::None) {
                            let s = format!(
                                "Igris {} is ready. Updating takes a few seconds and keeps your pages.",
                                update::show(n)
                            );
                            self.show_bar(Bar::Newer, &s, "Update", "Later");
                        }
                    }
                    Ok(None) if asked => self.show_bar(Bar::Info, "You have the newest Igris.", "OK", ""),
                    Err(_) if asked => self.show_bar(
                        Bar::Info,
                        "Igris couldn't look for updates right now. Check your connection and try again later.",
                        "OK",
                        "",
                    ),
                    _ => {}
                }
            }
            Ev::Installed(v, r) => {
                self.updating = false;
                let s = match r {
                    Ok(()) => {
                        self.swapped = true;
                        self.store.set("updated", &update::show(v));
                        self.clear_bar();
                        self.restart();
                        return;
                    }
                    Err(update::Fail::Offline) => "The update couldn't be downloaded. Nothing was changed. Try again later.",
                    Err(update::Fail::Fake) => "The downloaded file isn't a genuine Igris, so it was thrown away. Nothing was changed.",
                    Err(update::Fail::Folder) => "Igris can't replace itself in this folder. Move Igris.exe to a folder of your own, such as Documents, and try again.",
                };
                self.store.set("update_at", &crate::store::now().to_string());
                self.show_bar(Bar::Info, s, "OK", "")
            }
            Ev::OpenUrl(u) => {
                unsafe {
                    if IsIconic(WND.get().0).as_bool() {
                        let _ = ShowWindow(WND.get().0, SW_RESTORE);
                    }
                }
                if let Some(u) = SafeUrl::parse(&u) {
                    let id = self.add(Some(u), String::new());
                    self.select(id)
                }
            }
            Ev::CloseWindow => {
                if self.quitting {
                    return;
                }
                self.risks.clear();
                let v: Vec<i64> = self
                    .pages
                    .iter()
                    .filter(|p| {
                        p.live
                            .as_ref()
                            .is_some_and(|l| l.web.is_some() && !l.crashed && !(l.suspended && l.probe == Probe::Safe))
                    })
                    .map(|p| p.id)
                    .collect();
                if v.is_empty() {
                    self.quit();
                    return;
                }
                self.quitting = true;
                LEAVING.set(!v.is_empty());
                for i in v {
                    self.ask(i, Why::User);
                }
            }
            Ev::ReallyQuit => self.quit(),
            Ev::Cleared(false) => self.show_bar(
                Bar::Info,
                "Some browsing data couldn't be cleared. Close Igris, open it again and try once more.",
                "OK",
                "",
            ),
            Ev::Cleared(true) => {
                self.show_bar(Bar::Info, "Browsing data cleared. Your pages and bookmarks are still here.", "OK", "")
            }
            #[cfg(feature = "testing")]
            Ev::Test(s) => self.test(s),
        }
        self.refresh();
    }

    fn ready(&mut self, page: i64, gen: u32, ctl: Option<ICoreWebView2Controller>) {
        let pass = self.passwords;
        let act = self.active;
        let Some(l) = self.live(page, gen) else {
            if let Some(c) = ctl {
                unsafe {
                    let _ = c.Close();
                }
            }
            return;
        };
        let Some(c) = ctl else {
            log("view failed");
            l.crashed = true;
            l.loading = false;
            return;
        };
        let Ok(w) = (unsafe { c.CoreWebView2() }) else { return };
        if let Err(e) = engine::hook(&c, &w, page, gen, pass, l.child) {
            log(&format!("hook failed {e}"));
            let _ = unsafe { c.Close() };
            l.crashed = true;
            l.loading = false;
            self.show_bar(
                Bar::Info,
                "This page couldn't be opened safely. Windows may need an update for the WebView2 Runtime.",
                "OK",
                "",
            );
            return;
        }
        if !l.child {
            engine::backdrop(&c, true);
        }
        log("view ready");
        l.ctl = Some(c.clone());
        l.web = Some(w.clone());
        let nw = l.newwin.take();
        if self.shield_state == 0 {
            self.shield_state = 1;
            engine::load_shield(&w, &self.dir);
        }
        let Some(l) = self.live(page, gen) else { return };
        let target = l.target.clone();
        if page != act {
            unsafe {
                let _ = c.SetIsVisible(false);
            }
        }
        {
            self.blocking = None;
            engine::BLOCKING.set(None);
        }
        self.protect();
        match nw {
            Some(n) => unsafe {
                let _ = n.args.SetNewWindow(&w);
                let _ = n.def.Complete();
            },
            None => {
                if let (Some(u), true) = (target, self.shield_state == 2) {
                    self.load(page, u)
                }
            }
        }
        if page == act {
            self.place();
            unsafe {
                let _ = c.SetIsVisible(true);
            }
            if unsafe { GetFocus() } != WND.get().1 {
                self.focus_page();
            }
        }
    }
    fn web_event(&mut self, id: i64, gen: u32, ev: WebEv) {
        let act = self.active == id;
        let l = self.live(id, gen).unwrap();
        match ev {
            WebEv::NavStart { uri } => {
                l.loading = true;
                l.began = Some(Instant::now());
                timer(T_SLOW, 2000);
                l.doc_post = false;
                let first = std::mem::replace(&mut l.first, false);
                if let Some(u) = SafeUrl::parse(&uri) {
                    l.target = Some(u);
                }
                if !first {
                    if let Some(p) = self.page(id) {
                        p.fwd.clear();
                    }
                }
                if let Some(l) = self.live(id, gen) {
                    l.held = None;
                }
                if matches!(&self.bar, Bar::Perm(i, ..) | Bar::Http(i, _) | Bar::Slow(i) | Bar::Held(i, ..) | Bar::Form(i, _) if *i == id)
                {
                    self.clear_bar();
                }
            }
            WebEv::Switch(uri) => {
                let Some(u) = SafeUrl::parse(&uri) else { return };
                l.target = Some(u.clone());
                l.loading = true;
                self.protect();
                self.load(id, u);
            }
            WebEv::Insecure(uri, true) => {
                l.loading = false;
                let h = safeurl::host(&uri);
                if act {
                    let s = format!("This form goes to {h} without encryption. Others on your network could read it.");
                    self.show_bar(Bar::Form(id, h), &s, "Allow", "Stay safe");
                }
            }
            WebEv::Insecure(uri, false) => {
                let (Some(http), Some(https), Some(w)) = (SafeUrl::parse(&uri), safeurl::secure(&uri), l.web.clone())
                else {
                    return;
                };
                let again = l.https.as_ref().is_some_and(|u| safeurl::host(u.as_str()) == safeurl::host(&uri));
                l.https = Some(http.clone());
                if again {
                    l.loading = false;
                    l.upgrade = None;
                    self.ask_http(id, http);
                } else {
                    l.target = Some(https.clone());
                    l.loading = true;
                    l.upgrade = Some(Instant::now());
                    timer(T_HTTP, 4000);
                    unsafe {
                        let _ = w.Navigate(&HSTRING::from(https.as_str()));
                    }
                }
            }
            WebEv::Doc { post } => {
                if l.loading {
                    l.doc_post |= post;
                    if l.target.is_some() {
                        self.resync(id);
                    }
                }
            }
            WebEv::Loading => {
                l.upgrade = None;
                if !std::mem::replace(&mut l.shown, true) {
                    if let Some(c) = &l.ctl {
                        engine::backdrop(c, false);
                    }
                    if l.child {
                        if let Some(w) = &l.web {
                            engine::exec(w, "!!window.opener", move |s| {
                                if s == "true" {
                                    post(Ev::Web { page: id, gen, ev: WebEv::Opener })
                                }
                            });
                        }
                    }
                }
                if l.began.take().is_some() && matches!(self.bar, Bar::Slow(i) if i == id) {
                    self.clear_bar();
                }
                let l = self.live(id, gen).unwrap();
                log("content loading");
                l.post = l.doc_post;
                l.capture = false;
                l.crashed = false;
                l.probe = Probe::None;
            }
            WebEv::Opener => {
                if let (None, Some(o)) = (l.pair, l.from) {
                    l.pair = Some(o);
                    l.paired = Some(Instant::now());
                    if let Some(l) = self.page(o).and_then(|p| p.live.as_mut()) {
                        l.pair = Some(id);
                        l.paired = Some(Instant::now());
                    }
                }
            }
            WebEv::Awake => l.suspended = false,
            WebEv::Source(s) => {
                l.at = s.clone();
                l.noted = false;
                if SafeUrl::parse(&s).is_none() && act {
                    self.show_address();
                }
                let l = self.live(id, gen).unwrap();
                if let Some(u) = SafeUrl::parse(&s) {
                    l.target = None;
                    let p = self.page(id).unwrap();
                    p.url = Some(u);
                    if act {
                        self.show_address();
                        self.resync(id);
                    }
                    self.touch();
                }
            }
            WebEv::Title(t) => {
                let p = self.page(id).unwrap();
                p.title = t.chars().take(300).collect();
                let (u, t) = (SafeUrl::parse(&App::addr(p)), p.title.clone());
                if let Some(u) = u {
                    self.store.retitle(&u, &t);
                }
                self.save_in(10000);
            }
            WebEv::Hist { back, fwd } => {
                l.back = back;
                l.fwd = fwd
            }
            WebEv::Done { cancelled: true, .. } => {
                l.loading = false;
                l.began = None;
            }
            WebEv::Done { ok, dns, cert, .. } => {
                l.loading = false;
                let plain = std::mem::take(&mut l.plain);
                if let (Some(u), false, false) = (l.https.take(), ok, dns || cert && plain) {
                    self.ask_http(id, u);
                    return;
                }
                let typed = std::mem::take(&mut l.typed);
                let sc = l.scroll.take();
                let w = l.web.clone();
                if let (Some((x, y)), Some(w), true) = (sc, w, ok) {
                    engine::exec(&w, &engine::scroll_js(x, y), |_| {});
                }
                let p = self.page(id).unwrap();
                if let (Some(u), true) = (SafeUrl::parse(&App::addr(p)), ok) {
                    let t = p.title.clone();
                    self.store.visit(&u, &t, typed);
                }
                log(&format!("done {id} ok={ok}"));
                self.measure();
            }
            WebEv::NewWin(n) => {
                let u = SafeUrl::parse(&n.uri);
                let popup = n.popup;
                self.gen += 1;
                let g = self.gen;
                let next = self.next_id;
                if popup {
                    if let Some(l) = self.live(id, gen) {
                        l.pair = Some(next);
                    }
                }
                let nid = self.add(u.clone(), String::new());
                let Some(env) = self.env.clone() else { return };
                let pair = popup.then_some(id);
                self.page(nid).unwrap().live = Some(Live {
                    gen: g,
                    ctl: None,
                    web: None,
                    frames: vec![],
                    loading: true,
                    back: false,
                    fwd: false,
                    audio: false,
                    quiet_at: None,
                    capture: false,
                    downloads: 0,
                    popup,
                    pair,
                    post: false,
                    doc_post: false,
                    probe: Probe::None,
                    tries: 0,
                    snap: Default::default(),
                    hidden: None,
                    suspended: false,
                    scroll: None,
                    first: true,
                    crashed: false,
                    typed: false,
                    target: u,
                    newwin: Some(n),
                    https: None,
                    pending: None,
                    mb: 0,
                    lean: false,
                    upgrade: None,
                    began: None,
                    shown: false,
                    child: true,
                    at: String::new(),
                    held: None,
                    plain: false,
                    paired: popup.then(Instant::now),
                    file: false,
                    asked: None,
                    noted: false,
                    from: None,
                });
                if let Some(l) = self.live(nid, g) {
                    l.from = Some(id);
                }
                let _ = engine::create_view(&env, WND.get().0, nid, g);
                self.select(nid);
            }
            WebEv::Ad => {
                log("ad window or redirect dropped");
                l.loading = false;
                l.began = None;
                if l.child && !l.shown {
                    self.close_now(id);
                }
            }
            WebEv::CloseReq => {
                if l.child {
                    self.close_now(id)
                }
            } // a page may only close a window that a page opened
            WebEv::Perm(r) => {
                let page = safeurl::origin(&App::addr(self.page(id).unwrap()));
                let from = safeurl::origin(&r.origin);
                if !act || page != from || matches!(self.bar, Bar::Perm(..)) {
                    log("permission denied: frame, background or already asking");
                    r.answer(false);
                    return;
                }
                let s = format!("{} wants to {}.", safeurl::host(&r.origin), r.what);
                self.show_bar(Bar::Perm(id, r, Instant::now()), &s, "Allow", "Block");
            }
            WebEv::Capture => l.capture = true,
            WebEv::Download(d) => {
                l.downloads = (l.downloads + d).max(0);
                l.loading = false;
                l.https = None;
                l.upgrade = None;
                l.began = None;
                if matches!(self.bar, Bar::Slow(i) if i == id) {
                    self.clear_bar();
                }
            }
            WebEv::Held(r) => {
                l.loading = false;
                l.https = None;
                l.upgrade = None;
                l.began = None;
                let n: String = if r.name.chars().count() > 48 {
                    let v: Vec<char> = r.name.chars().collect();
                    v[..20].iter().chain(&['…']).chain(&v[v.len() - 24..]).collect()
                } else {
                    r.name.clone()
                };
                let (host, bad) = (if r.host.is_empty() { "this page".into() } else { r.host.clone() }, r.disguised);
                if bad || !act || matches!(self.bar, Bar::Held(..)) {
                    r.answer(false);
                    log("program refused");
                    if !matches!(self.bar, Bar::Perm(..)) {
                        self.show_bar(Bar::Info, &if bad { format!("Blocked “{n}” from {host}. It is a program pretending to be something else.") } else { format!("“{n}” wasn't downloaded. Programs are only offered one at a time, on the page you are looking at.") }, "OK", "");
                    }
                    self.empty_child(id);
                } else {
                    self.show_bar(
                        Bar::Held(id, r, Instant::now()),
                        &format!("Could harm your PC: “{n}”, a program from {host}. Keep it only if you trust them."),
                        "Keep",
                        "Discard",
                    );
                }
            }
            WebEv::Saved(n) => {
                if l.child && !l.shown {
                    self.empty_child(id);
                    self.show_bar(Bar::Info, &format!("“{n}” is in your Downloads folder."), "OK", "");
                }
            }
            WebEv::Virus(n) => {
                log("virus reported");
                self.empty_child(id);
                self.show_bar(
                    Bar::Info,
                    &format!("“{n}” was dangerous. Windows Security stopped it, and it isn't on your PC."),
                    "OK",
                    "",
                );
            }
            WebEv::Audio(b) => {
                l.audio = b;
                if !b {
                    l.quiet_at = Some(Instant::now());
                }
            }
            WebEv::Full(b) => {
                if act {
                    self.fullscreen(b, true)
                }
            }
            WebEv::Frame(f) => {
                l.frames.retain(engine::alive);
                l.frames.push(f)
            }
            WebEv::Icon(b) => {
                let h = App::site(self.page(id).unwrap());
                self.store.set_icon(&h, &b);
                icon_set(&h, Some(&b));
                unsafe {
                    let _ = InvalidateRect(Some(WND.get().2), None, false);
                }
            }
            WebEv::Focus => {
                self.popup(vec![]);
                self.show_address()
            }
            WebEv::Failed { browser: false } => {
                l.crashed = true;
                l.loading = false;
                if let Some(c) = &l.ctl {
                    unsafe {
                        let _ = c.SetIsVisible(false);
                    }
                }
                if act {
                    self.show_bar(Bar::Crash(id), "This page stopped working.", "Reload", "");
                }
            }
            WebEv::Failed { browser: true } => {
                for p in &mut self.pages {
                    p.live = None;
                }
                self.asks.clear();
                if self.quitting {
                    self.quit();
                    return;
                }
                self.env = None;
                {
                    self.blocking = None;
                    engine::BLOCKING.set(None);
                }
                self.spare = None;
                self.shield = None;
                self.shield_state = 0;
                self.settling = false;
                self.clear_bar();
                let t = Instant::now();
                self.crashes.retain(|x| t - *x < Duration::from_secs(60));
                self.crashes.push(t);
                log("engine exited");
                if self.crashes.len() > 2 {
                    self.env_failed = true;
                    self.show_bar(
                        Bar::Info,
                        "The web engine keeps stopping. Close Igris and open it again. Your pages are saved.",
                        "OK",
                        "",
                    );
                } else {
                    self.start_engine()
                }
            }
        }
    }
    /// A window that was opened only to hand over a file has nothing to show.
    fn empty_child(&mut self, id: i64) {
        if self.page(id).and_then(|p| p.live.as_ref()).is_some_and(|l| l.child && !l.shown && l.downloads == 0) {
            self.close_now(id);
            self.closed.pop();
        }
    }
    /// The secure address hasn't answered: stop waiting and let the person decide.
    fn give_up(&mut self) {
        stop(T_HTTP);
        let mut again = false;
        let v: Vec<(i64, SafeUrl)> = self
            .pages
            .iter_mut()
            .filter_map(|p| {
                let l = p.live.as_mut()?;
                let t = l.upgrade?;
                if t.elapsed() < Duration::from_millis(3900) {
                    again = true;
                    return None;
                }
                l.upgrade = None;
                l.loading = false;
                let u = l.https.take()?;
                if let Some(w) = &l.web {
                    unsafe {
                        let _ = w.Stop();
                    }
                }
                Some((p.id, u))
            })
            .collect();
        if again {
            timer(T_HTTP, 1000);
        }
        for (id, u) in v {
            self.ask_http(id, u);
        }
    }
    fn ask_http(&mut self, id: i64, u: SafeUrl) {
        log("insecure");
        if let Some(l) = self.page(id).and_then(|p| p.live.as_mut()) {
            l.held = Some(u.clone());
        }
        if id != self.active {
            return;
        }
        let s = format!(
            "{} has no secure connection. Others on your network could read or change what you see.",
            safeurl::host(u.as_str())
        );
        self.show_bar(Bar::Http(id, u), &s, "Open anyway", "Stay safe");
    }
    fn activate(&mut self, row: usize) {
        let Some(r) = view(|v| v.rows.get(row).cloned()) else { return };
        let mut flip = |k: String| {
            if !self.open.remove(&k) {
                self.open.insert(k);
            }
        };
        match r.kind {
            RowKind::New => self.cmd(Cmd::New),
            RowKind::Page(id) => self.select(id),
            RowKind::Header(_, n) => flip(if n == "Earlier" || n == "Bookmarks" { n.into() } else { format!("-{n}") }),
            RowKind::Folder(g, _) => flip(g),
            RowKind::Mark(_, u) => match SafeUrl::parse(&u) {
                Some(u) => self.open_page(u, r.text),
                None => {
                    self.show_bar(Bar::Info, "This bookmark isn't a web address, so Igris won't open it.", "OK", "")
                }
            },
            RowKind::Gap => {}
        }
    }
    fn button(&mut self, id: i32) {
        match id {
            _ => {
                if matches!(&self.bar, Bar::Perm(_, _, t) | Bar::Held(_, _, t) if t.elapsed() < Duration::from_millis(500))
                {
                    return;
                } // a click meant for the page can't approve anything
                let yes = id == B_YES;
                match std::mem::replace(&mut self.bar, Bar::None) {
                    Bar::Perm(p, r, _) => {
                        if yes && r.sensitive {
                            if let Some(l) = self.page(p).and_then(|p| p.live.as_mut()) {
                                l.capture = true;
                            }
                        }
                        r.answer(yes);
                    }
                    Bar::Held(p, r, _) => {
                        r.answer(yes);
                        if !yes {
                            self.empty_child(p);
                        }
                    }
                    Bar::Form(_, h) if yes => {
                        engine::HTTP_OK.with_borrow_mut(|x| x.insert(h));
                        self.show_bar(Bar::Info, "Allowed until you close Igris. Now send the form again.", "OK", "");
                        return;
                    }
                    Bar::Slow(p) => {
                        if yes {
                            if let Some(l) = self.page(p).and_then(|p| p.live.as_mut()) {
                                l.began = None;
                                l.loading = false;
                                if let Some(w) = &l.web {
                                    unsafe {
                                        let _ = w.Stop();
                                    }
                                }
                            }
                        }
                    }
                    Bar::Crash(p) => {
                        self.drop_view(p);
                        self.wake(p)
                    }
                    Bar::Http(p, u) if yes => {
                        engine::HTTP_OK.with_borrow_mut(|h| h.insert(safeurl::host(u.as_str())));
                        if let Some(l) = self.page(p).and_then(|p| p.live.as_mut()) {
                            l.https = None;
                        }
                        self.clear_bar();
                        self.go(p, u, false);
                        return;
                    }
                    Bar::Http(p, _) => {
                        if let Some(l) = self.page(p).and_then(|p| p.live.as_mut()) {
                            l.held = None;
                        }
                    }
                    Bar::Card(f) if !yes => crate::card::show(&f),
                    Bar::Update if yes => self.restart(),
                    Bar::Newer if yes => {
                        self.clear_bar();
                        self.cmd(Cmd::Update);
                        return;
                    }
                    Bar::Newer => self.store.set("update_at", &crate::store::now().to_string()),
                    _ => {}
                }
                self.clear_bar();
                self.focus_page()
            }
        }
    }
    fn order(&self) -> Vec<i64> {
        let mut v: Vec<&Page> = self.pages.iter().collect();
        v.sort_by_key(|p| !p.pinned);
        v.iter().map(|p| p.id).collect()
    }
    /// Back and forward across a sleep: the saved list takes over where the engine's own list ends.
    fn step(&mut self, back: bool) {
        let a = self.active;
        let Some(p) = self.page(a) else { return };
        if let Some(l) = &p.live {
            if let (Some(w), true) = (&l.web, if back { l.back } else { l.fwd }) {
                unsafe {
                    let _ = if back { w.GoBack() } else { w.GoForward() };
                }
                return;
            }
        }
        let Some(u) = (if back {
            p.back.pop()
        } else if p.fwd.is_empty() {
            None
        } else {
            Some(p.fwd.remove(0))
        })
        .and_then(|u| SafeUrl::parse(&u)) else {
            return;
        };
        if let Some(c) = &p.url {
            let c = c.as_str().to_string();
            if back {
                p.fwd.insert(0, c)
            } else {
                p.back.push(c)
            }
        }
        p.url = Some(u);
        p.scroll = (0.0, 0.0);
        self.drop_view(a);
        self.wake(a);
        self.show_address();
        self.touch();
    }
    fn cmd(&mut self, c: Cmd) {
        let a = self.active;
        match c {
            Cmd::New => {
                self.blank();
                unsafe {
                    let _ = SetFocus(Some(WND.get().1));
                }
            }
            Cmd::Close => self.close_page(a),
            Cmd::ClosePage(i) => {
                if i < 0 {
                    self.close_now(-i)
                } else {
                    self.close_page(i)
                }
            }
            Cmd::Reopen => {
                if let Some(s) = self.closed.pop() {
                    let id = self.add(s.url, s.title);
                    let p = self.page(id).unwrap();
                    p.pinned = s.pinned;
                    p.keep = s.keep;
                    p.scroll = s.scroll;
                    p.back = s.back;
                    p.fwd = s.fwd;
                    self.select(id)
                }
            }
            Cmd::Address | Cmd::Search => {
                self.history_mode = false;
                if view(|v| v.full) {
                    self.fullscreen(false, false);
                }
                unsafe {
                    let _ = SetFocus(Some(WND.get().1));
                    SendMessageW(WND.get().1, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
            }
            Cmd::History => {
                self.history_mode = true;
                set_text(WND.get().1, "");
                unsafe {
                    let _ = SetFocus(Some(WND.get().1));
                }
                self.suggest()
            }
            Cmd::Next(d) => {
                let o = self.order();
                if let Some(i) = o.iter().position(|x| *x == a) {
                    let n = o[(i as i32 + d).rem_euclid(o.len() as i32) as usize];
                    self.select(n)
                }
            }
            Cmd::Nth(n) => {
                let o = self.order();
                if let Some(i) = if n == 8 { o.last() } else { o.get(n) } {
                    self.select(*i)
                }
            }
            Cmd::Pin => self.cmd(Cmd::PinPage(a)),
            Cmd::PinPage(i) => {
                if let Some(p) = self.page(i) {
                    if p.url.is_some() {
                        p.pinned = !p.pinned;
                    }
                }
                self.touch()
            }
            Cmd::Keep => self.cmd(Cmd::KeepPage(a)),
            Cmd::KeepPage(i) => {
                if let Some(p) = self.page(i) {
                    p.keep = !p.keep;
                }
                self.touch()
            }
            Cmd::List => {
                let w = view(|v| {
                    v.list_w = if v.list_w > 0 { 0 } else { v.px(232) };
                    v.list_w
                });
                self.store.set("list", if w > 0 { "1" } else { "0" });
                self.place()
            }
            Cmd::Back => self.step(true),
            Cmd::Fwd => self.step(false),
            Cmd::Full => {
                let f = view(|v| v.full);
                self.fullscreen(!f, false)
            }
            Cmd::Reload => {
                let l = self.page(a).and_then(|p| p.live.as_ref()).map(|l| (l.loading, l.crashed));
                match (l, self.web(a)) {
                    (Some((_, true)), _) => {
                        self.drop_view(a);
                        self.wake(a)
                    }
                    (Some((true, _)), Some(w)) => unsafe {
                        let _ = w.Stop();
                    },
                    (_, Some(w)) => {
                        let u = self
                            .page(a)
                            .filter(|p| p.live.as_ref().is_some_and(|l| !l.shown && !l.child))
                            .and_then(|p| p.url.clone());
                        if let Some(u) = u {
                            self.go(a, u, false)
                        } else {
                            unsafe {
                                let _ = w.Reload();
                            }
                        }
                    }
                    _ => self.wake(a),
                }
            }
            Cmd::Downloads => {
                if let Some(w) = self.web(a).and_then(|w| w.cast::<ICoreWebView2_9>().ok()) {
                    unsafe {
                        let _ = w.OpenDefaultDownloadDialog();
                    }
                }
            }
            Cmd::Print => {
                if let Some(w) = self.web(a).and_then(|w| w.cast::<ICoreWebView2_16>().ok()) {
                    unsafe {
                        let _ = w.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER);
                    }
                }
            }
            Cmd::Zoom(d) => {
                if let Some(c) = self.page(a).and_then(|p| p.live.as_ref()).and_then(|l| l.ctl.clone()) {
                    unsafe {
                        let mut z = 1.0;
                        let _ = c.ZoomFactor(&mut z);
                        let _ = c.SetZoomFactor(if d == 0 { 1.0 } else { (z + 0.1 * d as f64).clamp(0.3, 5.0) });
                    }
                }
            }
            Cmd::Outside => {
                if let Some(u) = self.page(a).and_then(|p| p.url.clone()) {
                    self.after = Some(Box::new(move || win::open_outside(&u)))
                }
            }
            Cmd::Engine(n) => {
                self.engine = n;
                self.store.set("engine", &n.to_string())
            }
            Cmd::Passwords => {
                self.passwords = !self.passwords;
                let on = self.passwords;
                self.store.set("passwords", if on { "1" } else { "0" });
                for p in &self.pages {
                    if let Some(w) = p.live.as_ref().and_then(|l| l.web.as_ref()) {
                        unsafe {
                            if let Ok(s) = w.Settings().and_then(|s| s.cast::<ICoreWebView2Settings4>()) {
                                let _ = s.SetIsPasswordAutosaveEnabled(on);
                            }
                        }
                    }
                }
            }
            Cmd::Blocking => {
                let h =
                    self.page(a).and_then(|p| p.url.as_ref()).map(|u| safeurl::host(u.as_str())).unwrap_or_default();
                if h.is_empty() {
                    return;
                }
                if !self.exempt.remove(&h) {
                    self.exempt.insert(h);
                }
                engine::EXEMPT.set(self.exempt.clone());
                self.store.set("exempt", &serde_json::to_string(&self.exempt).unwrap_or_default());
                if self.protect() {
                    self.resync(a);
                    if let Some(p) = self.page(a) {
                        let u = p.url.clone();
                        if let Some(l) = &mut p.live {
                            if !l.doc_post {
                                l.pending = u;
                            }
                        }
                    }
                } else {
                    self.cmd(Cmd::Reload)
                }
            }
            Cmd::Import(n) => {
                let Some((p, _)) = import::chrome_root().and_then(|r| import::profiles(&r).into_iter().nth(n)) else {
                    return;
                };
                if self.importing {
                    return;
                }
                self.importing = true;
                let (db, tmp, h) =
                    (crate::store::file(&self.dir), self.dir.join("import-tmp"), WND.get().0 .0 as isize);
                std::thread::spawn(move || {
                    let r = import::run(&db, &p, &tmp);
                    mail(h, Mail::Imported(r));
                });
            }
            Cmd::ImportFile => {
                self.after = Some(Box::new(|| unsafe {
                    let mut b = [0u16; 1024];
                    let mut o = OPENFILENAMEW {
                        lStructSize: size_of::<OPENFILENAMEW>() as u32,
                        hwndOwner: WND.get().0,
                        lpstrFilter: w!("Bookmarks file\0*.html;*.htm\0"),
                        lpstrFile: PWSTR(b.as_mut_ptr()),
                        nMaxFile: 1024,
                        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
                        ..Default::default()
                    };
                    if GetOpenFileNameW(&mut o).as_bool() {
                        let p = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
                        let t = std::fs::read(&p).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
                        let r =
                            APP.with_borrow_mut(|a| a.as_mut().map(|a| import::bookmarks_html(&mut a.store.db, &t)));
                        let mut rep = import::Report::default();
                        match r {
                            Some(Ok(n)) => rep.bookmarks = n,
                            Some(Err(e)) => rep.notes.push(e),
                            None => {}
                        }
                        post(Ev::Imported(rep));
                    }
                }))
            }
            Cmd::Clear => {
                if let Some(w) = self.pages.iter().find_map(|p| p.live.as_ref()?.web.clone()) {
                    self.after = Some(Box::new(move || {
                        if win::ask(WND.get().0, "Clear browsing data?", "This removes history, cookies, cached files and any passwords saved in Igris. You'll be signed out of every site. It can't be undone.\n\nYour page list and bookmarks stay.") { APP.with_borrow_mut(|a| if let Some(a) = a { let _ = a.store.clear_history(); a.closed.clear(); for p in &mut a.pages { p.back.clear(); p.fwd.clear(); if let Some(l) = &mut p.live { l.snap = Default::default(); l.noted = false; } } a.touch(); }); icon_forget(); engine::clear_all(&w) }
                    }))
                } else {
                    self.show_bar(Bar::Info, "Open any page first, then clear browsing data.", "OK", "")
                }
            }
            Cmd::ForgetMark(i) => {
                if let Some(RowKind::Mark(g, _)) = view(|v| v.rows.get(i).map(|r| r.kind.clone())) {
                    self.store.delete_bookmark(&g);
                    self.marks = self.store.bookmarks()
                }
            }
            Cmd::Menu => {
                KEYMENU.set(true);
                self.menu()
            }
            Cmd::Card => {
                self.measure();
                let f = crate::card::Facts {
                    pages: self.pages.iter().filter(|p| p.url.is_some()).count(),
                    running: self
                        .pages
                        .iter()
                        .filter(|p| p.url.is_some() && p.live.as_ref().is_some_and(|l| !l.crashed))
                        .count(),
                    mb: self.last_mem.0 >> 20,
                    saving: self.saving(),
                };
                if f.pages == 0 {
                    return;
                }
                let test = cfg!(feature = "testing").then(|| self.dir.clone());
                let (copied, file) = crate::card::make(&f, WND.get().0, test);
                let copy = "Your Igris Card is copied. Paste it into a post. It shows numbers only, no sites.";
                match (copied, file) {
                    (true, Some(p)) => self.show_bar(Bar::Card(p), copy, "OK", "Show"),
                    (true, None) => self.show_bar(Bar::Info, copy, "OK", ""),
                    (false, Some(p)) => self.show_bar(
                        Bar::Card(p),
                        "Your Igris Card is in your Pictures folder. It shows numbers only, no sites.",
                        "OK",
                        "Show",
                    ),
                    (false, None) => {
                        self.show_bar(Bar::Info, "The card couldn't be made. Try again in a moment.", "OK", "")
                    }
                }
            }
            Cmd::Update if self.swapped => self.restart(),
            Cmd::Update => {
                let (Some(n), Ok(x)) = (self.newer, std::env::current_exe()) else { return };
                if std::mem::replace(&mut self.updating, true) {
                    return;
                }
                self.show_bar(Bar::Info, &format!("Getting Igris {}…", update::show(n)), "", "");
                let h = WND.get().0 .0 as isize;
                std::thread::spawn(move || mail(h, Mail::Installed(n, update::install(n, &x))));
            }
            Cmd::Check => self.look(true),
            Cmd::Daily => {
                let off = self.store.get("updates").as_deref() == Some("0");
                self.store.set("updates", if off { "1" } else { "0" })
            }
            Cmd::About => {
                let v = self
                    .env
                    .as_ref()
                    .map(|e| unsafe { engine::text(|p| e.BrowserVersionString(p)) })
                    .unwrap_or_default();
                self.after = Some(Box::new(move || {
                    win::tell(WND.get().0, "About Igris", &format!("Igris {}\nWeb engine: Microsoft Edge WebView2 {v}, updated by Windows\n\nTracker blocking uses the engine's strict setting. It blocks many trackers and ads, not all of them. Addresses and downloads are checked with Microsoft SmartScreen for known scams and malware, unless SmartScreen is switched off in Windows. Files you download are scanned by the antivirus on this PC.", env!("CARGO_PKG_VERSION")))
                }))
            }
        }
    }

    // ---- menus: built now, shown after state is released
    fn run_menu(&mut self, items: Vec<(String, Option<Cmd>, bool)>) {
        self.after = Some(Box::new(move || unsafe {
            let m = CreatePopupMenu().unwrap();
            let mut sub: Option<(HMENU, HSTRING)> = None;
            for (i, (t, c, on)) in items.iter().enumerate() {
                let chk = if *on { MF_CHECKED } else { MF_UNCHECKED };
                if let Some(x) = t.strip_prefix('>') {
                    let s = CreatePopupMenu().unwrap();
                    sub = Some((s, HSTRING::from(x)));
                    let _ = AppendMenuW(m, MF_POPUP, s.0 as usize, &HSTRING::from(x));
                } else if let (Some(x), Some((s, _))) = (t.strip_prefix('+'), &sub) {
                    let _ = AppendMenuW(*s, chk, i + 1, &HSTRING::from(x));
                } else if t == "-" {
                    let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
                } else {
                    let _ =
                        AppendMenuW(m, if c.is_none() { MF_GRAYED } else { chk }, i + 1, &HSTRING::from(t.as_str()));
                }
            }
            let h = WND.get().0;
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            if KEYMENU.replace(false) {
                let mut c = RECT::default();
                let _ = GetClientRect(h, &mut c);
                let r = view(|v| layout(v, c.right, c.bottom).menu);
                p = POINT { x: r.left, y: r.bottom };
                let _ = ClientToScreen(h, &mut p);
            }
            let _ = SetForegroundWindow(h);
            let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, h, None).0;
            let _ = DestroyMenu(m);
            if r > 0 {
                if let Some(c) = items[r as usize - 1].1 {
                    post(Ev::Cmd(c));
                }
            }
        }));
    }

    fn shield(&mut self) {
        let a = self.active;
        let h = self.page(a).and_then(|p| p.url.as_ref()).map(|u| safeurl::host(u.as_str())).unwrap_or_default();
        let off = self.exempt.contains(&h);
        self.run_menu(vec![
            (
                if off { format!("Tracker blocking is off on {h}") } else { format!("Blocking trackers on {h}") },
                None,
                false,
            ),
            ("-".into(), None, false),
            (
                if off {
                    "Turn blocking back on and reload".into()
                } else {
                    "Site not working? Turn blocking off here and reload".into()
                },
                Some(Cmd::Blocking),
                false,
            ),
        ])
    }
    fn menu(&mut self) {
        let a = self.active;
        let keep = self.page(a).is_some_and(|p| p.keep);
        let has = self.page(a).is_some_and(|p| p.url.is_some());
        let i = |s: &str, c: Cmd| (s.to_string(), Some(c), false);
        let p = |s: &str, c: Cmd| (s.to_string(), has.then_some(c), false);
        let sep = || ("-".to_string(), None, false);
        let mut v = vec![
            i("New page\tCtrl+T", Cmd::New),
            ("Reopen closed page\tCtrl+Shift+T".into(), (!self.closed.is_empty()).then_some(Cmd::Reopen), false),
            i("History\tCtrl+H", Cmd::History),
            p("Downloads\tCtrl+J", Cmd::Downloads),
            sep(),
            p("Open this page in your default browser", Cmd::Outside),
            sep(),
            ("Keep this page running".into(), has.then_some(Cmd::Keep), keep),
        ];
        v.push((">Search with".into(), None, false));
        for (n, e) in safeurl::ENGINES.iter().enumerate() {
            v.push((format!("+{}", e.0), Some(Cmd::Engine(n)), self.engine == n));
        }
        v.push(sep());
        v.push((">Import".into(), None, false));
        if let Some(r) = import::chrome_root() {
            for (n, (_, name)) in import::profiles(&r).into_iter().enumerate() {
                v.push((
                    format!("+Bookmarks and history from Chrome: {}", name.replace('&', "&&")),
                    Some(Cmd::Import(n)),
                    false,
                ));
            }
        }
        v.push(i("+Bookmarks file…", Cmd::ImportFile));
        v.push(("Offer to save passwords".into(), Some(Cmd::Passwords), self.passwords));
        v.push(i("Clear browsing data…\tCtrl+Shift+Del", Cmd::Clear));
        v.push(sep());
        if self.swapped {
            v.push(i("Restart to finish the update", Cmd::Update));
        } else if let Some(n) = self.newer {
            v.push(i(&format!("Update to Igris {}", update::show(n)), Cmd::Update));
        }
        v.push((">Updates".into(), None, false));
        v.push(i("+Check now", Cmd::Check));
        v.push(("+Check once a day".into(), Some(Cmd::Daily), self.store.get("updates").as_deref() != Some("0")));
        v.push(("Make an Igris Card".into(), self.pages.iter().any(|p| p.url.is_some()).then_some(Cmd::Card), false));
        v.push(i("About Igris", Cmd::About));
        self.run_menu(v)
    }
    fn row_menu(&mut self, row: usize) {
        match view(|v| v.rows.get(row).map(|r| r.kind.clone())) {
            Some(RowKind::Page(id)) => {
                let Some(p) = self.page(id) else { return };
                let v = vec![
                    ((if p.pinned { "Unpin" } else { "Pin" }).to_string(), Some(Cmd::PinPage(id)), false),
                    ("Keep running".into(), Some(Cmd::KeepPage(id)), p.keep),
                    ("-".into(), None, false),
                    ("Close".into(), Some(Cmd::ClosePage(id)), false),
                ];
                self.run_menu(v)
            }
            Some(RowKind::Mark(..)) => {
                self.run_menu(vec![("Delete bookmark".into(), Some(Cmd::ForgetMark(row)), false)])
            }
            _ => {}
        }
    }

    #[cfg(feature = "testing")]
    fn test(&mut self, s: String) {
        let (c, a) = s.split_once(' ').unwrap_or((&s, ""));
        let act = self.active;
        match c {
            "new" => self.cmd(Cmd::New),
            "go" => {
                if let Some(u) = safeurl::from_input(a, self.engine) {
                    self.go(act, u, true)
                }
            }
            "open" => {
                if let Some(u) = SafeUrl::parse(a) {
                    let id = self.add(Some(u), String::new());
                    self.select(id)
                }
            }
            "raw" => {
                if let Some(w) = self.web(act) {
                    unsafe {
                        let _ = w.Navigate(&HSTRING::from(a));
                    }
                }
            }
            "select" => {
                if let Ok(i) = a.parse() {
                    self.select(i)
                }
            }
            "back" => self.step(true),
            "fwd" => self.step(false),
            "closepage" => self.close_page(act),
            "card" => self.cmd(Cmd::Card),
            "check" => self.cmd(Cmd::Check),
            "update" => self.cmd(Cmd::Update),
            "daily" => self.cmd(Cmd::Daily),
            "reopen" => self.cmd(Cmd::Reopen),
            "keep" => self.cmd(Cmd::Keep),
            "type" => {
                TYPING.set(true);
                let h = WND.get().1;
                unsafe {
                    let _ = SetFocus(Some(h));
                    let _ = SetWindowTextW(h, &HSTRING::from(a));
                }
            }
            "enter" => post(Ev::AddrGo),
            "block" => self.cmd(Cmd::Blocking),
            "yes" => self.button(B_YES),
            "minimise" => view(|_| unsafe {
                let _ = ShowWindow(WND.get().0, SW_MINIMIZE);
            }),
            "no" => self.button(B_NO),
            "find" => {
                TYPING.set(true);
                self.suggest()
            }
            "import" => {
                let (db, tmp, p) = (crate::store::file(&self.dir), self.dir.join("import-tmp"), PathBuf::from(a));
                post(Ev::Imported(import::run(&db, &p, &tmp)))
            }
            "budget" => self.budget = a.parse().unwrap_or(4),
            "expand" => {
                self.open.insert(a.into());
            }
            "js" => {
                if let Some(w) = self.web(act) {
                    engine::exec(&w, a, |r| log(&format!("js {r}")));
                }
            }
            "cdp" => {
                if let (Some(w), Some((m, p))) = (self.web(act), a.split_once(' ')) {
                    unsafe {
                        let _ = w.CallDevToolsProtocolMethod(
                            &HSTRING::from(m),
                            &HSTRING::from(p),
                            &webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|r, s| {
                                log(&format!("cdp {r:?} {s}"));
                                Ok(())
                            })),
                        );
                    }
                }
            }
            "dump" => {
                self.measure();
                let save = self.saving();
                let bl =
                    self.pages.iter().find_map(|p| p.live.as_ref()?.web.as_ref().map(engine::blocking)).unwrap_or(-1);
                let v = serde_json::json!({"active": act, "mem": self.last_mem.0 >> 20, "saving": save, "rested": self.pages.iter().filter(|p| p.live.is_none()).map(|p| p.mb).sum::<usize>(), "status": view(|v| v.status.clone()), "renderers": self.last_mem.1, "shell_kb": win::private_bytes(None) >> 10, "blocking": bl, "shield": self.shield.is_some(), "mini": self.mini, "ticks": TICKS.get(), "insecure": view(|v| v.insecure), "brand": view(|v| v.brand), "builds": brand::BUILDS.load(std::sync::atomic::Ordering::Relaxed), "paints": PAINTS.get(), "address": window_text(WND.get().1), "bar": view(|v| v.bar.clone()), "marks": self.marks.len(), "pages": self.pages.iter().map(|p| serde_json::json!({"id": p.id, "url": p.url.as_ref().map(|u| u.as_str()), "title": p.title, "live": p.live.is_some(), "at": App::addr(p), "downloads": p.live.as_ref().map(|l| l.downloads), "hidden": p.live.as_ref().and_then(|l| l.hidden).map(|t| t.elapsed().as_millis() as u64), "paired": p.live.as_ref().is_some_and(App::paired), "mb": p.live.as_ref().map(|l| l.mb), "lean": p.live.as_ref().is_some_and(|l| l.lean), "suspended": p.live.as_ref().is_some_and(|l| l.suspended), "loading": p.live.as_ref().is_some_and(|l| l.loading), "probe": p.live.as_ref().map(|l| format!("{:?}", l.probe)), "post": p.live.as_ref().is_some_and(|l| l.doc_post), "back": p.back, "fwd": p.fwd, "scroll": p.scroll.1})).collect::<Vec<_>>()});
                let t = format!("{a}.part");
                let _ = std::fs::write(&t, v.to_string());
                let _ = std::fs::rename(&t, a);
            }
            _ => {}
        }
    }
}
