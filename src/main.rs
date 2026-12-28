// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Igris: a tab is a saved place, not a running program.
//! Windows messages and engine callbacks only queue events; `app.rs` handles them one at a time; painting reads the `View` snapshot.
mod app;
mod brand;
mod card;
mod engine;
mod import;
mod policy;
mod safeurl;
mod setup;
mod store;
mod update;
mod win;
use app::{App, Cmd, Row, RowKind};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    path::PathBuf,
};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use win::*;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{Com::*, DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, Threading::*},
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

pub enum Ev {
    Layout,
    Moved,
    Cmd(Cmd),
    Click {
        row: usize,
        close: bool,
    },
    Activate(usize),
    RowMenu(usize),
    MiddleClick(usize),
    AddrGo,
    AddrChange,
    AddrFocus,
    AddrBlur,
    AddrAway,
    Returned(bool),
    AddrEsc,
    AddrMove(i32),
    SuggClick(usize),
    Button(i32),
    Timer(usize),
    EnvReady(Option<ICoreWebView2Environment>),
    EngineUpdate,
    Shield(Option<ICoreWebView2BrowserExtension>),
    ShieldSet,
    Weights(Vec<(u32, usize, usize)>),
    ViewReady {
        page: i64,
        gen: u32,
        ctl: Option<ICoreWebView2Controller>,
    },
    Web {
        page: i64,
        gen: u32,
        ev: engine::WebEv,
    },
    Asked {
        id: u64,
        kind: u8,
        reply: String,
    },
    Imported(import::Report),
    /// What the look for a newer Igris found, and whether the person asked for it.
    Checked(Result<Option<update::Version>, update::Fail>, bool),
    Installed(update::Version, Result<(), update::Fail>),
    Barred {
        page: i64,
        gen: u32,
        host: String,
    },
    OpenUrl(String),
    CloseWindow,
    ReallyQuit,
    Theme,
    Dpi,
    Cleared(bool),
    Press(Hot),
    #[cfg(feature = "testing")]
    Test(String),
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Hot {
    #[default]
    No,
    List,
    Back,
    Fwd,
    Reload,
    Shield,
    Menu,
    Min,
    Max,
    Close,
}
pub const WM_PUMP: u32 = WM_APP + 1;
/// Something from a background thread is waiting in `MAIL`. The message itself carries nothing, so another program can't feed us an address.
pub const WM_MAIL: u32 = WM_APP + 2;
pub enum Mail {
    Imported(import::Report),
    Checked(Result<Option<update::Version>, update::Fail>, bool),
    Installed(update::Version, Result<(), update::Fail>),
    Barred(i64, u32, String),
}
pub static MAIL: std::sync::Mutex<Vec<Mail>> = std::sync::Mutex::new(vec![]);
pub fn mail(h: isize, m: Mail) {
    if let Ok(mut q) = MAIL.lock() {
        q.push(m);
    }
    unsafe {
        let _ = PostMessageW(Some(HWND(h as *mut _)), WM_MAIL, WPARAM(0), LPARAM(0));
    }
}
pub const T_TICK: usize = 1;
pub const T_SAVE: usize = 2;
pub const T_FULL: usize = 3;
pub const T_ASK: usize = 4;
pub const T_SPARE: usize = 5;
pub const T_HTTP: usize = 6;
pub const T_SLOW: usize = 7;
pub const T_LIVE: usize = 8;
pub const B_YES: i32 = 101;
pub const B_NO: i32 = 102;

/// Everything painting needs. Filled in by the app, never read back by it.
pub struct View {
    pub t: Theme,
    pub dpi: u32,
    pub ui: HFONT,
    pub bold: HFONT,
    pub find: HFONT,
    pub big: HFONT,
    pub list_w: i32,
    pub full: bool,
    pub bars: bool,
    pub bar: Option<String>,
    pub hot: Hot,
    pub rows: Vec<Row>,
    pub hot_row: i32,
    pub back: bool,
    pub fwd: bool,
    pub loading: bool,
    pub page: bool,
    pub shield: Option<bool>,
    pub insecure: bool,
    pub status: String,
    pub blank: (String, String),
    pub brand: bool,
    pub sugg: Vec<(&'static str, String, String)>,
    pub sel: i32,
    pub full_hint: String,
}
impl View {
    pub fn px(&self, v: i32) -> i32 {
        v * self.dpi as i32 / 96
    }
    pub fn fonts(&mut self) {
        for f in [self.ui, self.bold, self.find, self.big] {
            if !f.is_invalid() {
                unsafe {
                    let _ = DeleteObject(f.into());
                }
            }
        }
        let d = self.dpi;
        self.ui = font("Geist", 12, d, 500);
        self.bold = font("Geist", 11, d, 500);
        self.find = font("Geist", 15, d, 500);
        self.big = font("Geist", 20, d, 500);
    }
}
#[derive(Clone, Copy, Default)]
pub struct Lay {
    pub list_b: RECT,
    pub back: RECT,
    pub fwd: RECT,
    pub reload: RECT,
    pub addr: RECT,
    pub shield: RECT,
    pub menu: RECT,
    pub min: RECT,
    pub max: RECT,
    pub close: RECT,
    pub top: RECT,
    pub list: RECT,
    pub status: RECT,
    pub bar: RECT,
    pub content: RECT,
    pub mark: RECT,
}
pub fn rc(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t, right: r, bottom: b }
}
pub fn layout(v: &View, w: i32, h: i32) -> Lay {
    let p = |x| v.px(x);
    let mut l = Lay::default();
    if v.full && !v.bars {
        l.content = rc(0, 0, w, h);
        return l;
    }
    let top = p(40);
    l.top = rc(0, 0, w, top);
    let (b, y) = (p(32), p(4));
    let sq = |x: i32| rc(x, y, x + b, y + b);
    l.list_b = sq(p(6));
    l.back = sq(p(42));
    l.fwd = sq(p(76));
    l.reload = sq(p(110));
    let cap = p(46);
    l.close = rc(w - cap, 0, w, p(32));
    l.max = rc(w - 2 * cap, 0, w - cap, p(32));
    l.min = rc(w - 3 * cap, 0, w - 2 * cap, p(32));
    let m = w - 3 * cap - p(44);
    l.menu = sq(m);
    l.shield = sq(m - p(34));
    let (a, z) = (p(152).max(if v.full { 0 } else { v.list_w } + p(12)), m - p(42));
    let wide = (z - a).min(p(720)).max(p(80));
    let mid = ((w - wide) / 2).clamp(a, (z - wide).max(a));
    l.addr = rc(mid, p(5), mid + wide, p(35));
    let lw = if v.full { 0 } else { v.list_w };
    let st = p(26);
    if lw > 0 {
        l.list = rc(0, top, lw, h - st);
        l.status = rc(0, h - st, lw, h);
    }
    let bh = if v.bar.is_some() { p(44) } else { 0 };
    l.bar = rc(lw, top, w, top + bh);
    l.content = rc(lw, top + bh, w, h);
    if v.full {
        l.content = rc(0, 0, w, h);
        l.content.top = top;
    }
    if v.brand && !v.full {
        // a new page: the address box itself sits in the middle, under the name
        let c = l.content;
        let (cw, ch) = (c.right - c.left, c.bottom - c.top);
        let mid = c.left + cw / 2;
        let y = c.top + ((ch - p(262)) * 2 / 5).max(p(12));
        let w = (cw - p(64)).min(p(580));
        l.mark = rc(c.left, y, c.right, y + p(144));
        l.addr = rc(mid - w / 2, y + p(150), mid - w / 2 + w, y + p(208));
    }
    l
}

thread_local! {
    static Q: RefCell<VecDeque<Ev>> = RefCell::default(); static APP: RefCell<Option<App>> = const { RefCell::new(None) }; pub static VIEW: RefCell<Option<View>> = const { RefCell::new(None) };
    pub static WND: Cell<(HWND, HWND, HWND, HWND)> = const { Cell::new((HWND(std::ptr::null_mut()), HWND(std::ptr::null_mut()), HWND(std::ptr::null_mut()), HWND(std::ptr::null_mut()))) }; // main, address, list, suggestions
    /// The safe answer is the bright button.
    pub static RISKY: Cell<bool> = const { Cell::new(false) }; pub static LEAVING: Cell<bool> = const { Cell::new(false) }; pub static RESTART: Cell<bool> = const { Cell::new(false) }; pub static KEYMENU: Cell<bool> = const { Cell::new(false) }; pub static PAINTS: Cell<u64> = const { Cell::new(0) }; pub static TYPING: Cell<bool> = const { Cell::new(false) }; static AWAY: Cell<(bool, bool)> = const { Cell::new((false, false)) }; pub static QUIET: Cell<bool> = const { Cell::new(false) };
}
pub fn post(e: Ev) {
    Q.with_borrow_mut(|q| q.push_back(e));
    unsafe {
        let _ = PostMessageW(Some(WND.get().0), WM_PUMP, WPARAM(0), LPARAM(0));
    }
}
pub fn view<R>(f: impl FnOnce(&mut View) -> R) -> R {
    VIEW.with_borrow_mut(|v| f(v.as_mut().unwrap()))
}
fn pump() {
    loop {
        let Some(e) = Q.with_borrow_mut(|q| q.pop_front()) else { return };
        let after = APP.with(|a| match a.try_borrow_mut() {
            Ok(mut a) => match a.as_mut() {
                Some(a) => {
                    a.handle(e);
                    a.after.take()
                }
                None => None,
            },
            Err(_) => {
                Q.with_borrow_mut(|q| q.push_front(e));
                None
            }
        }); // nested message loop: the outer pump will get to it
        if APP.with(|a| a.try_borrow_mut().is_err()) {
            return;
        }
        if let Some(f) = after {
            f();
        } // menus and dialogs run here, with nothing borrowed
    }
}

fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}
/// The single shortcut table, used both when a page has focus and when the browser's own controls do.
pub fn key_cmd(vk: u32) -> Option<Cmd> {
    let (c, s, a) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
    let v = VIRTUAL_KEY(vk as u16);
    if c && a {
        return None;
    } // AltGr types characters
    Some(match (c, s, a, v) {
        (true, false, _, VK_T | VK_N) => Cmd::New,
        (true, false, _, VK_W | VK_F4) => Cmd::Close,
        (true, true, _, VK_T) => Cmd::Reopen,
        (true, false, _, VK_L) | (false, _, true, VK_D) | (false, false, false, VK_F6) => Cmd::Address,
        (true, false, _, VK_TAB) => Cmd::Next(1),
        (true, true, _, VK_TAB) => Cmd::Next(-1),
        (true, false, _, VK_D) => Cmd::Pin,
        (true, true, _, VK_B) => Cmd::List,
        (true, false, _, VK_H) => Cmd::History,
        (true, true, _, VK_A) => Cmd::Search,
        (false, _, true, VK_LEFT) => Cmd::Back,
        (false, _, true, VK_RIGHT) => Cmd::Fwd,
        (false, false, false, VK_F5) | (true, false, _, VK_R) => Cmd::Reload,
        (false, false, false, VK_F11) => Cmd::Full,
        (false, false, false, VK_F10) => Cmd::Menu,
        (true, false, _, VK_J) => Cmd::Downloads,
        (true, true, _, VK_DELETE) => Cmd::Clear,
        (true, false, _, _) if (0x31..=0x39).contains(&vk) => Cmd::Nth(vk as usize - 0x31),
        _ => return None,
    })
}
/// Only needed when a page does not have focus; the engine does these itself otherwise.
fn key_native(vk: u32) -> Option<Cmd> {
    if !down(VK_CONTROL) || down(VK_MENU) {
        return None;
    }
    Some(match VIRTUAL_KEY(vk as u16) {
        VK_OEM_PLUS | VK_ADD => Cmd::Zoom(1),
        VK_OEM_MINUS | VK_SUBTRACT => Cmd::Zoom(-1),
        VK_0 => Cmd::Zoom(0),
        VK_P => Cmd::Print,
        _ => return None,
    })
}

fn hit(x: i32, y: i32, h: HWND) -> Hot {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(h, &mut r);
    }
    view(|v| {
        let l = layout(v, r.right, r.bottom);
        let p = POINT { x, y };
        for (q, k) in [
            (l.list_b, Hot::List),
            (l.back, Hot::Back),
            (l.fwd, Hot::Fwd),
            (l.reload, Hot::Reload),
            (l.shield, Hot::Shield),
            (l.menu, Hot::Menu),
            (l.min, Hot::Min),
            (l.max, Hot::Max),
            (l.close, Hot::Close),
        ] {
            if unsafe { PtInRect(&q, p) }.as_bool() {
                return if k == Hot::Shield && v.shield.is_none() { Hot::No } else { k };
            }
        }
        Hot::No
    })
}
fn xy(l: LPARAM) -> (i32, i32) {
    (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32)
}
fn set_hot(h: HWND, k: Hot, nc: bool) {
    if view(|v| std::mem::replace(&mut v.hot, k)) != k {
        unsafe {
            let r = rc(0, 0, 10000, view(|v| v.px(40)));
            let _ = InvalidateRect(Some(h), Some(&r), false);
        }
    }
    if k != Hot::No {
        let mut t = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: if nc { TME_LEAVE | TME_NONCLIENT } else { TME_LEAVE },
            hwndTrack: h,
            dwHoverTime: 0,
        };
        unsafe {
            let _ = TrackMouseEvent(&mut t);
        }
    }
}

fn paint(h: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let mut c = RECT::default();
        let _ = GetClientRect(h, &mut c);
        VIEW.with(|v| {
            if let Ok(v) = v.try_borrow() {
                if let Some(v) = v.as_ref() {
                    // The toolbar, the page list's edge and the page area are painted apart: a small change in one never redraws the others.
                    let (top, side) = (v.px(40), if v.full { 0 } else { v.list_w });
                    for r in [rc(0, 0, c.right, top), rc(0, top, side, c.bottom), rc(side, top, c.right, c.bottom)] {
                        let mut q = RECT::default();
                        if IntersectRect(&mut q, &r, &ps.rcPaint).as_bool() && RectVisible(dc, &q).as_bool() {
                            PAINTS.set(PAINTS.get() + ((q.right - q.left) * (q.bottom - q.top)) as u64);
                            buffered(dc, q, |m| draw(v, m, c, IsZoomed(h).as_bool()));
                        }
                    }
                }
            }
        });
        let _ = EndPaint(h, &ps);
    }
}
/// The search box on a new page: cool slate, a shade between the night sky and the stones.
const SEARCH: u32 = 0x1B2326;
/// The new page breathes: 30 small repaints a second of the strip at the bottom, and the eyes when they change. Only while Igris is in front, the person is around, and Windows animations are on.
fn animate(h: HWND) {
    unsafe {
        let mut on = windows::core::BOOL(1);
        let _ =
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), Default::default());
        let mut li = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let _ = GetLastInputInfo(&mut li);
        let away = windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(li.dwTime) > 45000;
        let home = VIEW.with(|v| v.try_borrow().is_ok_and(|v| v.as_ref().is_some_and(|v| v.brand && !v.full)));
        let front = GetForegroundWindow() == h;
        if !home {
            let _ = KillTimer(Some(h), T_LIVE);
            return;
        }
        if IsIconic(h).as_bool() {
            let _ = KillTimer(Some(h), T_LIVE);
            return;
        }
        let live = on.as_bool() && front;
        thread_local! { static SLOW: Cell<bool> = const { Cell::new(false) }; }
        if !live {
            let _ = KillTimer(Some(h), T_LIVE);
        } else if away && brand::drawn() {
            if !SLOW.replace(true) {
                SetTimer(Some(h), T_LIVE, 1000, None);
            }
            return;
        } else if SLOW.replace(false) {
            SetTimer(Some(h), T_LIVE, 33, None);
        }
        VIEW.with(|v| {
            if let Ok(v) = v.try_borrow() {
                if let Some(v) = v.as_ref() {
                    let mut c = RECT::default();
                    let _ = GetClientRect(h, &mut c);
                    let l = layout(v, c.right, c.bottom);
                    let (t, now) = (v.t, brand::now());
                    let dc = GetDC(Some(h));
                    if l.content.bottom - l.addr.bottom > v.px(150) {
                        brand::ground(dc, &l.content, v.dpi as f32 / 96., t.chrome, t.accent, now, true, live);
                    }
                    thread_local! { static LAST: std::cell::Cell<(i32, i32)> = Default::default(); }
                    let e = brand::eyes(now);
                    let e = ((e.0 * 60.) as i32, (e.1 * 20.) as i32);
                    if LAST.replace(e) != e {
                        brand::wordmark(dc, &l.mark, t.chrome, now);
                    }
                    ReleaseDC(Some(h), dc);
                }
            }
        });
    }
}
fn draw(v: &View, dc: HDC, c: RECT, zoomed: bool) {
    let t = v.t;
    let l = layout(v, c.right, c.bottom);
    let p = |x| v.px(x);
    fill(dc, &c, t.chrome);
    if v.list_w > 0 && !v.full {
        fill(dc, &rc(0, 0, v.list_w, c.bottom), t.side);
    }
    let mid = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
    let left = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
    if l.top.right > 0 {
        let shield = v.shield.map(|on| if on { brand::SHIELD } else { brand::SHIELD_OFF }).unwrap_or("");
        for (r, g, k, on) in [
            (l.list_b, brand::SIDEBAR, Hot::List, true),
            (l.back, brand::BACK, Hot::Back, v.back),
            (l.fwd, brand::FWD, Hot::Fwd, v.fwd),
            (l.reload, if v.loading { brand::CLOSE } else { brand::RELOAD }, Hot::Reload, v.page),
            (l.shield, shield, Hot::Shield, v.shield.is_some()),
            (l.menu, brand::MENU, Hot::Menu, true),
        ] {
            if v.hot == k && on {
                round(dc, &r, p(5), t.field, None);
            }
            brand::icon(
                dc,
                g,
                &r,
                p(18),
                if !on {
                    0x484E4F
                } else if k == Hot::Shield && v.shield == Some(true) {
                    t.accent
                } else {
                    t.text
                },
            );
        }
        for (r, g, k) in [
            (l.min, brand::MIN, Hot::Min),
            (l.max, if zoomed { brand::RESTORE } else { brand::MAX }, Hot::Max),
            (l.close, brand::CLOSE, Hot::Close),
        ] {
            let hot = v.hot == k;
            if hot {
                fill(dc, &r, if k == Hot::Close { 0xC42B1C } else { t.field });
            }
            brand::icon(dc, g, &r, p(16), if hot && k == Hot::Close { 0xFFFFFF } else { t.text });
        }
        if v.full {
            draw_text(dc, v.ui, t.text, &v.full_hint, l.addr, mid);
        } else if !v.brand {
            round(dc, &l.addr, (l.addr.bottom - l.addr.top) / 2, t.field, Some(t.line));
            if v.insecure {
                let mut r = l.addr;
                r.left += p(10);
                draw_text(dc, v.bold, 0xF2A08F, "Not secure", r, left);
            }
        }
        if v.loading {
            fill(dc, &rc(0, p(38), c.right, p(40)), t.accent);
        }
    }
    if v.list_w > 0 && !v.full {
        let mut r = l.status;
        r.left += p(14);
        draw_text(dc, v.ui, t.dim, &v.status, r, left);
    }
    if let Some(b) = &v.bar {
        fill(dc, &l.bar, t.field);
        fill(dc, &rc(l.bar.left, l.bar.bottom - 1, l.bar.right, l.bar.bottom), t.line);
        let mut r = l.bar;
        r.left += p(16);
        r.right -= p(230);
        draw_text(dc, v.ui, t.text, b, r, left);
    }
    if v.brand && !v.full {
        let (m, a) = (l.mark, l.addr);
        if unsafe { RectVisible(dc, &l.content).as_bool() } {
            unsafe {
                SetTimer(Some(WND.get().0), T_LIVE, 33, None);
            }
            let now = brand::now();
            if l.content.bottom - a.bottom > p(150) {
                brand::ground(dc, &l.content, v.dpi as f32 / 96., t.chrome, t.accent, now, false, true);
            }
            brand::wordmark(dc, &m, t.chrome, now);
            round(dc, &a, (a.bottom - a.top) / 2, SEARCH, None);
            brand::icon(dc, brand::SEARCH, &rc(a.left + p(18), a.top, a.left + p(54), a.bottom), p(22), t.accent);
            draw_text(
                dc,
                v.bold,
                t.dim,
                &v.blank.1,
                rc(l.content.left, a.bottom + p(16), l.content.right, a.bottom + p(40)),
                mid,
            );
        }
    } else {
        brand::drop_ground();
    }
    if !v.brand && !v.blank.0.is_empty() {
        let x = l.content.left + p(56);
        let y = l.content.top + p(72);
        draw_text(dc, v.big, t.text, &v.blank.0, rc(x, y, c.right - p(30), y + p(40)), left);
        draw_text(
            dc,
            v.ui,
            t.dim,
            &v.blank.1,
            rc(x, y + p(48), (x + p(520)).min(c.right - p(30)), y + p(140)),
            DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS,
        );
    }
}
fn draw_row(d: &DRAWITEMSTRUCT) {
    VIEW.with(|v| {
        let Ok(v) = v.try_borrow() else { return };
        let Some(v) = v.as_ref() else { return };
        let Some(r) = v.rows.get(d.itemID as usize) else { return };
        buffered(d.hDC, d.rcItem, |dc| {
            let t = v.t;
            let p = |x| v.px(x);
            let b = d.rcItem;
            fill(dc, &b, t.side);
            let hot = v.hot_row == d.itemID as i32;
            let box_ = rc(b.left + p(6), b.top + p(1), b.right - p(6), b.bottom - p(1));
            if r.selected {
                round(dc, &box_, p(5), t.field, Some(t.line));
                round(dc, &rc(b.left + p(7), b.top + p(9), b.left + p(10), b.bottom - p(9)), p(1), t.accent, None);
            } else if hot && !matches!(r.kind, RowKind::Gap) {
                round(dc, &box_, p(5), t.hover, None);
            }
            let focus = unsafe { GetFocus() } == d.hwndItem && d.itemState.0 & ODS_SELECTED.0 != 0;
            if focus {
                round(dc, &box_, p(5), if r.selected { t.field } else { t.hover }, Some(t.accent));
            }
            let left = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
            let mut x = b.left + p(14) + p(14) * r.indent;
            let cy = (b.top + b.bottom) / 2;
            let s = p(16);
            let ir = rc(x, cy - s / 2, x + s, cy + s / 2);
            match &r.kind {
                RowKind::Header(open, _) => {
                    brand::icon(dc, if *open { brand::OPEN } else { brand::SHUT }, &ir, p(15), t.dim);
                    draw_text(dc, v.bold, t.dim, &r.text, rc(x + p(22), b.top, b.right - p(12), b.bottom), left);
                    return;
                }
                RowKind::Gap => return,
                RowKind::Folder(_, open) => {
                    brand::icon(dc, if *open { brand::FOLDER_OPEN } else { brand::FOLDER }, &ir, p(18), t.dim)
                }
                RowKind::New => brand::icon(dc, brand::PLUS, &ir, p(18), t.accent),
                _ => {
                    if !icon_draw(dc, &r.host, ir.left, ir.top, s, r.asleep) {
                        brand::icon(dc, brand::GLOBE, &ir, p(18), if r.asleep { t.line } else { t.dim })
                    }
                }
            }
            x += p(26);
            let mut right = b.right - p(12);
            if hot && r.closable {
                brand::icon(dc, brand::CLOSE, &rc(right - p(20), b.top, right, b.bottom), p(16), t.dim);
                right -= p(24);
            } else if let Some(g) = r.badge {
                brand::icon(dc, g, &rc(right - p(20), b.top, right, b.bottom), p(16), t.accent);
                right -= p(24);
            }
            draw_text(
                dc,
                v.ui,
                if r.asleep || r.kind == RowKind::New { t.dim } else { t.text },
                &r.text,
                rc(x, b.top, right, b.bottom),
                left,
            );
        });
    });
}
fn draw_button(d: &DRAWITEMSTRUCT) {
    VIEW.with(|v| {
        let Ok(v) = v.try_borrow() else {
            unsafe {
                let _ = InvalidateRect(Some(d.hwndItem), None, false);
            }
            return;
        };
        let Some(v) = v.as_ref() else { return };
        let t = v.t;
        let main = (d.CtlID != B_NO as u32) != RISKY.get();
        let down = d.itemState.0 & ODS_SELECTED.0 != 0;
        let focus = d.itemState.0 & ODS_FOCUS.0 != 0;
        buffered(d.hDC, d.rcItem, |dc| {
            let r = d.rcItem;
            fill(dc, &r, t.field);
            let face = if main {
                if down {
                    t.press
                } else {
                    t.accent
                }
            } else if down {
                t.line
            } else {
                t.hover
            };
            round(
                dc,
                &r,
                v.px(6),
                face,
                Some(if focus {
                    t.text
                } else if main {
                    face
                } else {
                    t.line
                }),
            );
            draw_text(
                dc,
                v.bold,
                if main { t.on_accent } else { t.text },
                &window_text(d.hwndItem),
                r,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        });
    });
}
fn draw_sugg(h: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let mut c = RECT::default();
        let _ = GetClientRect(h, &mut c);
        VIEW.with(|v| {
            if let Ok(v) = v.try_borrow() {
                if let Some(v) = v.as_ref() {
                    buffered(dc, c, |m| {
                        let t = v.t;
                        let p = |x| v.px(x);
                        fill(m, &c, t.line);
                        fill(m, &rc(1, 1, c.right - 1, c.bottom - 1), t.field);
                        let left = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
                        for (i, (g, a, b)) in v.sugg.iter().enumerate() {
                            let y = p(5) + i as i32 * p(32);
                            let r = rc(p(5), y, c.right - p(5), y + p(32));
                            if v.sel == i as i32 {
                                round(m, &r, p(5), t.hover, None);
                            }
                            brand::icon(
                                m,
                                g,
                                &rc(r.left + p(8), y, r.left + p(26), y + p(32)),
                                p(18),
                                if v.sel == i as i32 { t.accent } else { t.dim },
                            );
                            let x = r.left + p(36);
                            let w = text_width(m, v.ui, a).min((r.right - x) * 6 / 10);
                            draw_text(m, v.ui, t.text, a, rc(x, y, x + w + 2, y + p(32)), left);
                            draw_text(m, v.ui, t.dim, b, rc(x + w + p(12), y, r.right - p(8), y + p(32)), left);
                        }
                    });
                }
            }
        });
        let _ = EndPaint(h, &ps);
    }
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        // Before the window is ready nothing is handled. While it is being drawn or measured (another program can minimise it at that very moment),
        // only messages that just queue something are: they must never be lost.
        match VIEW.with(|v| v.try_borrow_mut().map(|v| v.is_some())) {
            Ok(true) => {}
            Err(_)
                if WND.get().0 == h
                    && (matches!(
                        m,
                        WM_SIZE | WM_MOVE | WM_ACTIVATE | WM_COPYDATA | WM_CLOSE | WM_COMMAND | WM_MAIL
                    ) || m == WM_TIMER && w.0 != T_LIVE) => {}
            _ => return DefWindowProcW(h, m, w, l),
        }
        match m {
            WM_PUMP => pump(),
            WM_MAIL => {
                let v = MAIL.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
                for x in v {
                    post(match x {
                        Mail::Imported(r) => Ev::Imported(r),
                        Mail::Checked(r, asked) => Ev::Checked(r, asked),
                        Mail::Installed(v, r) => Ev::Installed(v, r),
                        Mail::Barred(page, gen, host) => Ev::Barred { page, gen, host },
                    });
                }
            }
            WM_PAINT => paint(h),
            WM_ERASEBKGND => return LRESULT(1),
            WM_SIZE => post(Ev::Layout),
            WM_TIMER if w.0 == T_LIVE => animate(h),
            WM_TIMER => post(Ev::Timer(w.0)),
            // Switching to another app keeps a half-typed address, and coming back returns the keyboard to where it was.
            WM_ACTIVATE => {
                if w.0 & 0xffff == 0 {
                    AWAY.set((true, GetFocus() == WND.get().1));
                } else {
                    SetTimer(Some(h), T_LIVE, 33, None);
                    let was = AWAY.replace((false, false));
                    post(Ev::Returned(was.1));
                }
            }
            WM_CLOSE => post(Ev::CloseWindow),
            WM_ENDSESSION if w.0 != 0 => APP.with(|a| {
                if let Ok(mut a) = a.try_borrow_mut() {
                    if let Some(a) = a.as_mut() {
                        a.save();
                    }
                }
            }),
            WM_DESTROY => PostQuitMessage(0),
            WM_DPICHANGED => {
                let r = *(l.0 as *const RECT);
                view(|v| {
                    v.dpi = (w.0 & 0xffff) as u32;
                    v.fonts();
                });
                let _ = SetWindowPos(
                    h,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                post(Ev::Dpi);
            }
            WM_MOVE => post(Ev::Moved),
            WM_GETMINMAXINFO => {
                let i = &mut *(l.0 as *mut MINMAXINFO);
                i.ptMinTrackSize = POINT { x: view(|v| v.px(720)), y: view(|v| v.px(480)) };
            }
            WM_NCCALCSIZE if w.0 != 0 => {
                let q = &mut *(l.0 as *mut NCCALCSIZE_PARAMS);
                if view(|v| v.full) {
                    return LRESULT(0);
                }
                let top = q.rgrc[0].top;
                DefWindowProcW(h, m, w, l);
                let d = view(|v| v.dpi);
                q.rgrc[0].top = top
                    + if IsZoomed(h).as_bool() { metric(SM_CYSIZEFRAME, d) + metric(SM_CXPADDEDBORDER, d) } else { 0 };
            }
            WM_NCHITTEST => {
                let r = DefWindowProcW(h, m, w, l);
                if r.0 != HTCLIENT as isize {
                    return r;
                }
                let (x, y) = xy(l);
                let mut p = POINT { x, y };
                let _ = ScreenToClient(h, &mut p);
                if view(|v| v.full) {
                    return r;
                }
                let edge = view(|v| v.px(5));
                if p.y < edge && !IsZoomed(h).as_bool() {
                    return LRESULT(HTTOP as isize);
                }
                if p.y >= view(|v| v.px(40)) {
                    return r;
                }
                return LRESULT(match hit(p.x, p.y, h) {
                    Hot::Min => HTMINBUTTON,
                    Hot::Max => HTMAXBUTTON,
                    Hot::Close => HTCLOSE,
                    Hot::No => HTCAPTION,
                    _ => HTCLIENT,
                } as isize);
            }
            WM_NCMOUSEMOVE => {
                set_hot(
                    h,
                    match w.0 as u32 {
                        HTMINBUTTON => Hot::Min,
                        HTMAXBUTTON => Hot::Max,
                        HTCLOSE => Hot::Close,
                        _ => Hot::No,
                    },
                    true,
                );
                return DefWindowProcW(h, m, w, l);
            }
            WM_NCLBUTTONDOWN if matches!(w.0 as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => {}
            WM_NCLBUTTONUP if matches!(w.0 as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => match w.0 as u32 {
                HTMINBUTTON => {
                    let _ = ShowWindow(h, SW_MINIMIZE);
                }
                HTMAXBUTTON => {
                    let _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                }
                _ => post(Ev::CloseWindow),
            },
            WM_NCMOUSELEAVE | WM_MOUSELEAVE => set_hot(h, Hot::No, false),
            WM_MOUSEMOVE => {
                let (x, y) = xy(l);
                set_hot(h, hit(x, y, h), false);
            }
            WM_LBUTTONDOWN => {
                let (x, y) = xy(l);
                let k = hit(x, y, h);
                if k != Hot::No {
                    post(Ev::Press(k));
                } else {
                    let mut r = RECT::default();
                    let _ = GetClientRect(h, &mut r);
                    if PtInRect(&view(|v| layout(v, r.right, r.bottom).addr), POINT { x, y }).as_bool() {
                        let _ = SetFocus(Some(WND.get().1));
                    }
                }
            }
            WM_COMMAND => {
                let (id, code) = ((w.0 & 0xffff) as i32, (w.0 >> 16) as u32);
                let e = WND.get();
                if l.0 == e.1 .0 as isize {
                    if code == EN_CHANGE && GetWindowTextLengthW(e.1) < 2 {
                        let _ = InvalidateRect(Some(e.1), None, true);
                    }
                    match code {
                        EN_CHANGE if !QUIET.get() => post(Ev::AddrChange),
                        EN_SETFOCUS => post(Ev::AddrFocus),
                        EN_KILLFOCUS => post(if AWAY.get().0 { Ev::AddrAway } else { Ev::AddrBlur }),
                        _ => {}
                    }
                } else if (B_YES..=B_NO).contains(&id) && code == BN_CLICKED {
                    post(Ev::Button(id));
                }
            }
            WM_DRAWITEM => {
                let d = &*(l.0 as *const DRAWITEMSTRUCT);
                if d.CtlType == ODT_BUTTON {
                    draw_button(d)
                } else {
                    draw_row(d)
                }
                return LRESULT(1);
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN | WM_CTLCOLORSTATIC => {
                let (t, home) = VIEW
                    .with(|v| v.try_borrow().ok().and_then(|v| v.as_ref().map(|v| (v.t, v.brand))))
                    .unwrap_or((DARK, false));
                let dc = HDC(w.0 as *mut _);
                let bg = if m == WM_CTLCOLOREDIT {
                    if home {
                        SEARCH
                    } else {
                        t.field
                    }
                } else if m == WM_CTLCOLORLISTBOX {
                    t.side
                } else {
                    t.chrome
                };
                SetTextColor(dc, rgb(t.text));
                SetBkColor(dc, rgb(bg));
                SetDCBrushColor(dc, rgb(bg));
                return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
            }
            WM_COPYDATA if LEAVING.get() => return LRESULT(0),
            WM_COPYDATA => {
                let c = &*(l.0 as *const COPYDATASTRUCT);
                if c.cbData < 65536 && !c.lpData.is_null() {
                    let s =
                        String::from_utf8_lossy(std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize))
                            .to_string();
                    match c.dwData {
                        1 => post(Ev::OpenUrl(s)),
                        #[cfg(feature = "testing")]
                        2 => post(Ev::Test(s)),
                        _ => {}
                    }
                }
                return LRESULT(1);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
unsafe extern "system" fn sugg_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_PAINT => draw_sugg(h),
            WM_ERASEBKGND => return LRESULT(1),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_MOUSEMOVE => {
                let y = xy(l).1;
                if view(|v| {
                    let i = (y - v.px(5)) / v.px(32);
                    let ch = i != v.sel && (i as usize) < v.sugg.len();
                    if ch {
                        v.sel = i;
                    }
                    ch
                }) {
                    let _ = InvalidateRect(Some(h), None, false);
                }
            }
            WM_LBUTTONUP => {
                let i = view(|v| (xy(l).1 - v.px(5)) / v.px(32));
                post(Ev::SuggClick(i.max(0) as usize));
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
unsafe extern "system" fn addr_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        match m {
            WM_KEYDOWN => {
                let v = VIRTUAL_KEY(w.0 as u16);
                TYPING.set(!matches!(v, VK_BACK | VK_DELETE));
                match v {
                    VK_RETURN => {
                        post(Ev::AddrGo);
                        return LRESULT(0);
                    }
                    VK_ESCAPE => {
                        post(Ev::AddrEsc);
                        return LRESULT(0);
                    }
                    VK_DOWN => {
                        post(Ev::AddrMove(1));
                        return LRESULT(0);
                    }
                    VK_UP => {
                        post(Ev::AddrMove(-1));
                        return LRESULT(0);
                    }
                    _ => {}
                }
            }
            WM_PAINT if GetWindowTextLengthW(h) == 0 => {
                let r = DefSubclassProc(h, m, w, l);
                let _ = HideCaret(Some(h));
                let dc = GetDC(Some(h));
                let mut c = RECT::default();
                let _ = GetClientRect(h, &mut c);
                c.left += 3;
                VIEW.with(|v| {
                    if let Ok(v) = v.try_borrow() {
                        if let Some(v) = v.as_ref() {
                            draw_text(
                                dc,
                                if v.brand { v.find } else { v.ui },
                                v.t.dim,
                                "Search or type an address",
                                c,
                                DT_LEFT | DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                        }
                    }
                });
                ReleaseDC(Some(h), dc);
                let _ = ShowCaret(Some(h));
                return r;
            }
            WM_CHAR if w.0 == 13 || w.0 == 27 => return LRESULT(0),
            WM_LBUTTONDOWN if GetFocus() != h => {
                let _ = SetFocus(Some(h));
                return LRESULT(0);
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(h, Some(addr_proc), 1);
            }
            _ => {}
        }
        DefSubclassProc(h, m, w, l)
    }
}
unsafe extern "system" fn list_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        let at = |l: LPARAM| -> i32 {
            let r = SendMessageW(h, LB_ITEMFROMPOINT, None, Some(LPARAM(l.0 & 0xffffffff))).0;
            if r >> 16 & 0xffff != 0 {
                -1
            } else {
                (r & 0xffff) as i32
            }
        };
        let hot = |i: i32| {
            let old = view(|v| std::mem::replace(&mut v.hot_row, i));
            if old != i {
                for k in [old, i] {
                    let mut r = RECT::default();
                    if k >= 0
                        && SendMessageW(
                            h,
                            LB_GETITEMRECT,
                            Some(WPARAM(k as usize)),
                            Some(LPARAM(&mut r as *mut _ as isize)),
                        )
                        .0 != -1
                    {
                        let _ = InvalidateRect(Some(h), Some(&r), false);
                    }
                }
            }
        };
        match m {
            WM_MOUSEMOVE => {
                hot(at(l));
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut t);
                return LRESULT(0);
            }
            WM_MOUSELEAVE => hot(-1),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let i = at(l);
                if i >= 0 {
                    let mut r = RECT::default();
                    let _ = GetClientRect(h, &mut r);
                    let close = xy(l).0 > r.right - view(|v| v.px(34));
                    post(Ev::Click { row: i as usize, close });
                }
                return LRESULT(0);
            }
            WM_MBUTTONDOWN => {
                let i = at(l);
                if i >= 0 {
                    post(Ev::MiddleClick(i as usize));
                }
                return LRESULT(0);
            }
            WM_RBUTTONUP => {
                let i = at(l);
                if i >= 0 {
                    post(Ev::RowMenu(i as usize));
                }
                return LRESULT(0);
            }
            WM_KEYDOWN if w.0 == VK_RETURN.0 as usize => {
                let i = SendMessageW(h, LB_GETCURSEL, None, None).0;
                if i >= 0 {
                    post(Ev::Activate(i as usize));
                }
                return LRESULT(0);
            }
            WM_ERASEBKGND => {
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let n = SendMessageW(h, LB_GETCOUNT, None, None).0;
                let top = SendMessageW(h, LB_GETTOPINDEX, None, None).0;
                let used = view(|v| (n - top) as i32 * v.px(32));
                r.top = used.min(r.bottom);
                fill(HDC(w.0 as *mut _), &r, view(|v| v.t.side));
                return LRESULT(1);
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(h, Some(list_proc), 1);
            }
            _ => {}
        }
        DefSubclassProc(h, m, w, l)
    }
}

/// When this program was built, from its own header.
fn built() -> usize {
    unsafe {
        let b = GetModuleHandleW(None).unwrap().0 as *const u8;
        let pe = (b.add(0x3c) as *const u32).read_unaligned() as usize;
        (b.add(pe + 8) as *const u32).read_unaligned() as usize
    }
}
/// An older Igris is open on the same pages: close it and take over. False if it is not older or stays open.
fn replace_older(class: &HSTRING) -> bool {
    unsafe {
        FindWindowW(class, PCWSTR::null()).is_ok_and(|h| (GetPropW(h, w!("IgrisBuilt")).0 as usize) < built())
            && shut(class)
    }
}
/// Closes the Igris with this window the normal way (it saves, and asks about unsent text). False if it stays open.
fn shut(class: &HSTRING) -> bool {
    unsafe {
        let Ok(h) = FindWindowW(class, PCWSTR::null()) else { return true };
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return false };
        let _ = SetForegroundWindow(h);
        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        let gone = WaitForSingleObject(p, 30000) == WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        gone
    }
}
fn base() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default()
}
fn full(d: &std::path::Path) -> PathBuf {
    std::fs::canonicalize(d).map(|d| PathBuf::from(d.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap_or(d.into())
}
/// The window class of the Igris that uses this folder.
fn class_of(dir: &std::path::Path) -> HSTRING {
    HSTRING::from(format!("Igris{:x}", tag(dir)))
}
fn tag(dir: &std::path::Path) -> u64 {
    let s = dir.to_string_lossy().to_lowercase();
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}
fn main() {
    unsafe {
        let t0 = std::time::Instant::now();
        #[cfg(feature = "testing")]
        let _ = app::T0.set(t0);
        // Inherited engine overrides could switch protections off or open a debugging port.
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().to_uppercase().starts_with("WEBVIEW2_") {
                std::env::remove_var(k);
            }
        }
        let place = setup::Place::new(&base());
        let base = place.base().to_path_buf();
        if std::env::args().nth(1).as_deref() == Some("--uninstall") {
            return setup::uninstall(&place);
        }
        let (mut dir, mut url) = (base.join("Igris"), None);
        let mut own = true;
        let mut after = None;
        let mut a = std::env::args().skip(1);
        while let Some(x) = a.next() {
            if x == "--data" {
                if let Some(d) = a.next() {
                    dir = d.into();
                    own = false;
                }
            } else if x == "--after" {
                after = a.next().and_then(|p| p.parse::<u32>().ok());
            } else {
                url = Some(x);
            }
        }
        if own && after.is_none() && !setup::first(&place, url.as_deref()) {
            return;
        }
        // Restarting for an update: wait for the old window to finish, however long its questions take.
        if let Some(p) = after.and_then(|p| OpenProcess(PROCESS_SYNCHRONIZE, false, p).ok()) {
            WaitForSingleObject(p, INFINITE);
            let _ = CloseHandle(p);
        }
        // The browser used to be called Ebb. Its folder is used where it is, so pages, bookmarks and sign-ins carry on and no move can fail.
        if own && !dir.exists() && base.join("Ebb").exists() {
            dir = base.join("Ebb");
        }
        let _ = std::fs::create_dir_all(&dir);
        let dir = full(&dir);
        // One browser per data folder: a second start hands its address to the first.
        let (tag, class) = (tag(&dir), class_of(&dir));
        if FindWindowW(&HSTRING::from(format!("Ebb{tag:x}")), PCWSTR::null()).is_ok() {
            tell(
                HWND::default(),
                "Igris",
                "Please close Ebb first, then open Igris. Your pages and bookmarks will be here.",
            );
            return;
        }
        let name = HSTRING::from(format!("Local\\Igris{tag:x}"));
        let claim = || {
            let m = CreateMutexW(None, false, &name);
            if GetLastError() == ERROR_ALREADY_EXISTS {
                if let Ok(m) = m {
                    let _ = CloseHandle(m);
                }
                false
            } else {
                true
            }
        };
        // Another Igris has this folder: hand it the address. If it is just closing, wait for it and take over.
        if !claim() && !(replace_older(&class) && claim()) {
            let mut got = false;
            for _ in 0..100 {
                if let Ok(h) = FindWindowW(&class, PCWSTR::null()) {
                    let u = url.clone().unwrap_or_default();
                    let c = COPYDATASTRUCT { dwData: 1, cbData: u.len() as u32, lpData: u.as_ptr() as *mut _ };
                    let _ = SetForegroundWindow(h);
                    if SendMessageW(h, WM_COPYDATA, None, Some(LPARAM(&c as *const _ as isize))).0 == 1 {
                        return;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
                if claim() {
                    got = true;
                    break;
                }
            }
            if !got {
                return;
            }
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        gdip_start();
        load_fonts();
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let cur = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        RegisterClassW(&WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            lpszClassName: PCWSTR(class.as_ptr()),
            hCursor: cur,
            hIcon: LoadIconW(Some(inst), PCWSTR(1 as *const u16)).unwrap_or_default(),
            ..Default::default()
        });
        RegisterClassW(&WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(sugg_proc),
            hInstance: inst,
            lpszClassName: w!("IgrisSuggest"),
            hCursor: cur,
            ..Default::default()
        });
        let store = match store::Store::open_or_start_over(&store::file(&dir)) {
            Ok((s, aside)) => {
                if let Some(f) = aside {
                    tell(HWND::default(), "Igris", &format!("Your saved pages, history and bookmarks were damaged and couldn't be read, so Igris is starting fresh.\n\nThe damaged file was kept here:\n{}", f.display()));
                }
                s
            }
            Err(e) => {
                tell(
                    HWND::default(),
                    "Igris can't start",
                    &format!("Your saved pages couldn't be opened.\n\n{e}\n\n{}", dir.display()),
                );
                return;
            }
        };
        let place: Vec<i32> =
            store.get("window").map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
        let dpi0 = GetDpiForSystem() as i32;
        let (x, y, cw, ch) = if place.len() == 5 {
            (place[0], place[1], place[2] - place[0], place[3] - place[1])
        } else {
            (CW_USEDEFAULT, CW_USEDEFAULT, 1280 * dpi0 / 96, 800 * dpi0 / 96)
        };
        let h = CreateWindowExW(
            Default::default(),
            &class,
            w!("Igris"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            cw,
            ch,
            None,
            None,
            Some(inst),
            None,
        )
        .unwrap();
        if MonitorFromWindow(h, MONITOR_DEFAULTTONULL).is_invalid() {
            let _ = SetWindowPos(h, None, 60, 60, 1280 * dpi0 / 96, 800 * dpi0 / 96, SWP_NOZORDER);
        }
        let mut v = View {
            t: DARK,
            dpi: GetDpiForWindow(h),
            ui: Default::default(),
            bold: Default::default(),
            find: Default::default(),
            big: Default::default(),
            list_w: 0,
            full: false,
            bars: false,
            bar: None,
            hot: Hot::No,
            rows: vec![],
            hot_row: -1,
            back: false,
            fwd: false,
            loading: false,
            page: false,
            shield: None,
            insecure: false,
            status: String::new(),
            blank: Default::default(),
            brand: false,
            sugg: vec![],
            sel: -1,
            full_hint: String::new(),
        };
        v.fonts();
        let child = |c: PCWSTR, t: PCWSTR, s: u32, id: i32| {
            CreateWindowExW(
                Default::default(),
                c,
                t,
                WS_CHILD | WINDOW_STYLE(s),
                0,
                0,
                0,
                0,
                Some(h),
                Some(HMENU(id as isize as *mut _)),
                Some(inst),
                None,
            )
            .unwrap()
        };
        child(w!("STATIC"), w!("Address and search"), 0, 0); // read out by screen readers as the next control's name
        let addr = child(w!("EDIT"), w!(""), (WS_VISIBLE | WS_TABSTOP).0 | ES_AUTOHSCROLL as u32, 1);
        child(w!("STATIC"), w!("Pages"), 0, 0);
        let list = child(
            w!("LISTBOX"),
            w!(""),
            (WS_VISIBLE | WS_TABSTOP | WS_VSCROLL).0
                | (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32,
            2,
        );
        for (id, t, s) in [(B_YES, w!("Allow"), BS_OWNERDRAW as u32), (B_NO, w!("Block"), BS_OWNERDRAW as u32)] {
            child(w!("BUTTON"), t, WS_TABSTOP.0 | s, id);
        }
        let pop = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("IgrisSuggest"),
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            Some(h),
            None,
            Some(inst),
            None,
        )
        .unwrap();
        let _ = SetWindowSubclass(addr, Some(addr_proc), 1, 0);
        let _ = SetWindowSubclass(list, Some(list_proc), 1, 0);
        let _ = SetPropW(h, w!("IgrisBuilt"), Some(HANDLE(built() as *mut _)));
        WND.set((h, addr, list, pop));
        VIEW.set(Some(v));
        APP.set(Some(App::new(store, dir)));
        post(Ev::Dpi);
        post(Ev::Theme);
        if let Some(u) = url {
            post(Ev::OpenUrl(u));
        }
        pump();
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        let _ = ShowWindow(h, if place.get(4) == Some(&1) { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL });
        let _ = UpdateWindow(h);
        app::log(&format!("window shown {:?}", t0.elapsed()));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_KEYDOWN || m.message == WM_SYSKEYDOWN {
                let ours = m.hwnd == h || GetParent(m.hwnd) == Ok(h);
                if ours {
                    if let Some(c) = key_cmd(m.wParam.0 as u32).or_else(|| key_native(m.wParam.0 as u32)) {
                        post(Ev::Cmd(c));
                        continue;
                    }
                    if m.wParam.0 == VK_RETURN.0 as usize {
                        let id = GetDlgCtrlID(m.hwnd);
                        if (B_YES..=B_NO).contains(&id) {
                            post(Ev::Button(id));
                            continue;
                        }
                    }
                    if m.wParam.0 == VK_ESCAPE.0 as usize && view(|v| v.full) {
                        post(Ev::Cmd(Cmd::Full));
                        continue;
                    }
                    if m.wParam.0 != VK_RETURN.0 as usize
                        && m.wParam.0 != VK_ESCAPE.0 as usize
                        && IsDialogMessageW(h, &m).as_bool()
                    {
                        continue;
                    }
                }
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        APP.set(None); // saves are done; release the engine before exit
    }
}
