// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Setup, inside the same small file. Opened from anywhere but its own folder, Igris offers to install itself: a copy in the person's own
//! programs folder, a Start menu entry, a desktop icon and an entry in Windows' list of apps. No administrator rights, and all of it can be undone.
use crate::{brand, update, win::*};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{Com::*, LibraryLoader::GetModuleHandleW, Registry::*},
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

/// Where things go. Tests use a folder and a registry name of their own.
#[derive(Clone)]
pub struct Place {
    base: PathBuf,
    real: bool,
}
impl Place {
    pub fn new(base: &Path) -> Place {
        #[cfg(feature = "testing")]
        if let Some(d) = std::env::var_os("IGRIS_SETUP") {
            return Place { base: d.into(), real: false };
        }
        Place { base: base.into(), real: true }
    }
    pub fn base(&self) -> &Path {
        &self.base
    }
    /// Test builds only offer setup when a test asks for it.
    fn on(&self) -> bool {
        !cfg!(feature = "testing") || !self.real
    }
    fn exe(&self) -> PathBuf {
        self.base.join("Programs").join("Igris").join("Igris.exe")
    }
    fn link(&self, desktop: bool) -> Option<PathBuf> {
        let d = if !self.real {
            self.base.join(if desktop { "Desktop" } else { "Start" })
        } else {
            let id = if desktop { &FOLDERID_Desktop } else { &FOLDERID_Programs };
            unsafe {
                let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
                let s = p.to_string();
                CoTaskMemFree(Some(p.0 as *const _));
                s.ok()?.into()
            }
        };
        Some(d.join("Igris.lnk"))
    }
    fn key(&self, listed: bool) -> HSTRING {
        let end = if self.real { "" } else { "-test" };
        HSTRING::from(if listed {
            format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Igris{end}")
        } else {
            format!(r"Software\Igris{end}")
        })
    }
    /// The version Windows lists, if Igris is installed and still there.
    fn installed(&self) -> Option<update::Version> {
        self.exe().exists().then_some(())?;
        update::version(&reg_get(&self.key(true), w!("DisplayVersion"))?)
    }
}
fn reg_get(key: &HSTRING, name: PCWSTR) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = size_of_val(&b) as u32;
    let to = Some(b.as_mut_ptr() as *mut _);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, to, Some(&mut n)) }.is_ok().then(|| {
        let n = (n as usize / 2).saturating_sub(1);
        String::from_utf16_lossy(&b[..n])
    })
}
fn reg_set(key: &HSTRING, name: PCWSTR, v: &str) -> bool {
    let v: Vec<u16> = v.encode_utf16().chain([0]).collect();
    let n = v.len() as u32 * 2;
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(v.as_ptr() as *const _), n) }.is_ok()
}
fn reg_num(key: &HSTRING, name: PCWSTR, v: u32) -> bool {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_DWORD.0, Some(&v as *const _ as *const _), 4) }.is_ok()
}
fn same(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// A shortcut to `exe`.
fn link(to: &Path, exe: &Path) -> windows::core::Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(exe))?;
        l.SetIconLocation(&HSTRING::from(exe), 0)?;
        l.SetDescription(w!("Browse the web"))?;
        if let Some(d) = exe.parent() {
            l.SetWorkingDirectory(&HSTRING::from(d))?;
        }
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(to), true)
    }
}
/// Removes a shortcut, but only if it is ours.
fn unlink(at: &Path, exe: &Path) {
    let target = || unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(at), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0)?])))
    };
    if target().is_some_and(|t| t.as_os_str().eq_ignore_ascii_case(exe)) {
        let _ = std::fs::remove_file(at);
    }
}

/// What the worker has done so far, for the window to show.
struct Work {
    done: f32,
    what: &'static str,
    end: Option<Result<(), &'static str>>,
}
static WORK: Mutex<Work> = Mutex::new(Work { done: 0., what: "", end: None });
/// Starts a step. Each stays up long enough to be read, because the work itself takes well under a second.
fn step(done: f32, what: &'static str) {
    if let Ok(mut w) = WORK.lock() {
        (w.done, w.what) = (done, what);
    }
    std::thread::sleep(Duration::from_millis(350));
}
fn end(r: Result<(), &'static str>) {
    if let Ok(mut w) = WORK.lock() {
        if r.is_ok() {
            w.done = 1.;
        }
        w.end = Some(r);
    }
}

fn install(p: &Place, desktop: bool) -> Result<(), &'static str> {
    const FOLDER: &str = "Igris couldn't be copied to your programs folder. Your antivirus may have stopped it.";
    let exe = p.exe();
    step(0.1, "Reading the download…");
    let b = std::env::current_exe().and_then(std::fs::read).map_err(|_| "The download couldn't be read.")?;
    step(0.35, "Copying Igris…");
    std::fs::create_dir_all(exe.parent().ok_or(FOLDER)?).map_err(|_| FOLDER)?;
    if exe.exists() { update::swap(&exe, &b) } else { std::fs::write(&exe, &b) }.map_err(|_| FOLDER)?;
    step(0.65, if desktop { "Adding the desktop icon…" } else { "Adding Igris to the Start menu…" });
    if let Some(l) = p.link(false) {
        link(&l, &exe).map_err(|_| "Igris couldn't be added to the Start menu.")?;
    }
    if let (true, Some(l)) = (desktop, p.link(true)) {
        link(&l, &exe).map_err(|_| "The desktop icon couldn't be made.")?;
    }
    step(0.85, "Finishing…");
    list(p, &exe, b.len());
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}
/// The entry in Windows' list of installed apps.
fn list(p: &Place, exe: &Path, size: usize) {
    let (k, x) = (p.key(true), exe.display());
    for (n, v) in [
        (w!("DisplayName"), "Igris".to_string()),
        (w!("DisplayVersion"), update::show(update::current())),
        (w!("Publisher"), "Bishal Chettri".into()),
        (w!("DisplayIcon"), format!("{x},0")),
        (w!("InstallLocation"), exe.parent().unwrap_or(exe).display().to_string()),
        (w!("UninstallString"), format!("\"{x}\" --uninstall")),
        (w!("URLInfoAbout"), "https://github.com/Bshal/igris".into()),
    ] {
        reg_set(&k, n, &v);
    }
    for (n, v) in [(w!("NoModify"), 1), (w!("NoRepair"), 1), (w!("EstimatedSize"), size as u32 / 1024)] {
        reg_num(&k, n, v);
    }
}
/// After an update the list still names the version before.
pub fn refresh(p: &Place) {
    if let Ok(x) = std::env::current_exe() {
        if p.on() && p.installed().is_some_and(|v| v != update::current()) && same(&x, &p.exe()) {
            list(p, &x, std::fs::metadata(&x).map_or(0, |m| m.len() as usize));
        }
    }
}

fn remove(p: &Place, data: bool) -> Result<(), &'static str> {
    let exe = p.exe();
    step(0.1, "Closing Igris…");
    for d in ["Igris", "Ebb"].map(|d| p.base.join(d)) {
        if d.exists() && !crate::shut(&crate::class_of(&crate::full(&d))) {
            return Err("Igris is still open. Close it and try again.");
        }
    }
    step(0.4, "Removing Igris…");
    // The engine lets go of its files a moment after the window is gone.
    let gone = |f: &dyn Fn() -> std::io::Result<()>| {
        (0..50).any(|_| {
            let ok = match f() {
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
                _ => true,
            };
            if !ok {
                std::thread::sleep(Duration::from_millis(200));
            }
            ok
        })
    };
    if !gone(&|| std::fs::remove_file(&exe)) {
        return Err("Igris is still open. Close it and try again.");
    }
    for l in [p.link(true), p.link(false)].into_iter().flatten() {
        unlink(&l, &exe);
    }
    for e in [".old", ".new"] {
        let _ = std::fs::remove_file(update::beside(&exe, e));
    }
    if let Some(d) = exe.parent() {
        let _ = std::fs::remove_dir(d); // only if nothing else is in it
    }
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &p.key(true));
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &p.key(false));
    }
    if data {
        step(0.75, "Deleting your pages and history…");
        for d in ["Igris", "Ebb"].map(|d| p.base.join(d)) {
            if !gone(&|| std::fs::remove_dir_all(&d)) {
                return Err("Igris was removed, but some of your saved pages and history couldn't be deleted.");
            }
        }
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Offer,
    Busy,
    Done,
    Failed(&'static str),
}
struct Win {
    p: Place,
    /// Taking Igris off, not putting it on.
    off: bool,
    newer: bool,
    /// A desktop icon was asked for.
    icon: bool,
    stage: Stage,
    shown: f32,
    dpi: u32,
    title: HFONT,
    ui: HFONT,
    main: HWND,
    other: HWND,
    tick: HWND,
}
thread_local! { static WIN: RefCell<Option<Win>> = const { RefCell::new(None) }; static RUN: Cell<bool> = const { Cell::new(false) }; static OPEN: Cell<bool> = const { Cell::new(false) }; }
const W: i32 = 540;
const H: i32 = 470;
const GO: i32 = 1;
const SKIP: i32 = 2;
const TICK: i32 = 3;

impl Win {
    fn px(&self, v: i32) -> i32 {
        v * self.dpi as i32 / 96
    }
    fn words(&self) -> (&'static str, &'static str) {
        match (self.stage, self.off) {
            (Stage::Offer, true) => ("Remove Igris?", "This takes Igris off your PC."),
            (Stage::Offer, _) if self.newer => ("Update Igris", "Your pages and bookmarks stay as they are."),
            (Stage::Offer, _) => ("Install Igris", "The lightweight browser that keeps your PC fast."),
            (Stage::Busy, true) => ("Removing Igris", ""),
            (Stage::Busy, _) => ("Installing Igris", ""),
            (Stage::Done, true) => ("Igris was removed", "Thanks for trying it."),
            (Stage::Done, _) if self.icon => {
                ("Igris is ready", "You'll find it on your desktop and in the Start menu.")
            }
            (Stage::Done, _) => ("Igris is ready", "You'll find it in the Start menu."),
            (Stage::Failed(e), true) => ("Igris wasn't fully removed", e),
            (Stage::Failed(e), _) => ("Igris wasn't installed", e),
        }
    }
    /// Puts the right buttons in the right places for the stage.
    fn arrange(&mut self, h: HWND) {
        let (go, skip, tick) = match (self.stage, self.off) {
            (Stage::Offer, true) => ("Remove", "Cancel", "Also delete my pages, bookmarks, history and sign-ins"),
            (Stage::Offer, _) => {
                (if self.newer { "Update" } else { "Install" }, "Run without installing", "Add a desktop icon")
            }
            (Stage::Busy, _) => ("", "", ""),
            (Stage::Done, true) => ("Close", "", ""),
            (Stage::Done, _) => ("Open Igris", "", ""),
            (Stage::Failed(_), true) => ("Try again", "Close", ""),
            (Stage::Failed(_), _) => ("Try again", "Run without installing", ""),
        };
        let tick = if self.newer { "" } else { tick };
        let wide = if self.off { 400 } else { 160 };
        for (c, t, x, y, w, hh) in [
            (self.tick, tick, (W - wide) / 2, 226, wide, 28),
            (self.main, go, (W - 200) / 2, 268, 200, 42),
            (self.other, skip, (W - 200) / 2, 318, 200, 30),
        ] {
            unsafe {
                let _ = SetWindowTextW(c, &HSTRING::from(t));
                let _ = MoveWindow(c, self.px(x), self.px(y), self.px(w), self.px(hh), true);
                let _ = ShowWindow(c, if t.is_empty() { SW_HIDE } else { SW_SHOW });
            }
        }
        unsafe {
            if !go.is_empty() {
                let _ = SetFocus(Some(self.main));
            }
            let _ = InvalidateRect(Some(h), None, false);
        }
    }
    fn paint(&self, dc: HDC) {
        let all = RECT { left: 0, top: 0, right: self.px(W), bottom: self.px(H) };
        let at = |x: i32, y: i32, w: i32, h: i32| RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        };
        let mid = DT_CENTER | DT_SINGLELINE | DT_VCENTER;
        buffered(dc, all, |dc| {
            fill(dc, &all, DARK.chrome);
            let k = self.dpi as f32 / 96.;
            brand::ground(dc, &at(0, 330, W, H - 330), k, DARK.chrome, DARK.accent, brand::now(), true, true);
            brand::wordmark(dc, &at((W - 200) / 2, 18, 200, 127), DARK.chrome, brand::now());
            let (a, b) = self.words();
            draw_text(dc, self.title, DARK.text, a, at(0, 146, W, 36), mid);
            draw_text(dc, self.ui, DARK.dim, b, at(50, 184, W - 100, 44), DT_CENTER | DT_WORDBREAK);
            if self.stage == Stage::Busy {
                let bar = at(110, 226, W - 220, 10);
                round(dc, &bar, self.px(5), DARK.line, None);
                let full = bar.right - bar.left;
                let r = RECT { right: bar.left + ((full as f32 * self.shown) as i32).max(self.px(11)), ..bar };
                round(dc, &r, self.px(5), DARK.accent, None);
                let what = WORK.lock().map(|w| w.what).unwrap_or("");
                draw_text(dc, self.ui, DARK.dim, what, at(110, 244, W - 220, 24), DT_SINGLELINE | DT_VCENTER);
                let n = format!("{}%", (self.shown * 100.).round() as i32);
                draw_text(dc, self.ui, DARK.text, &n, at(110, 244, W - 220, 24), DT_SINGLELINE | DT_VCENTER | DT_RIGHT);
            }
        });
    }
    fn button(&self, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let (down, focus) = (d.itemState.0 & ODS_SELECTED.0 != 0, d.itemState.0 & ODS_FOCUS.0 != 0);
        let t = window_text(d.hwndItem);
        let mid = DT_CENTER | DT_SINGLELINE | DT_VCENTER;
        buffered(d.hDC, r, |dc| {
            fill(dc, &r, DARK.chrome);
            if d.CtlID == GO as u32 {
                let c = if down { DARK.press } else { DARK.accent };
                round(dc, &r, self.px(8), c, Some(if focus { DARK.text } else { c }));
                draw_text(dc, self.ui, DARK.on_accent, &t, r, mid);
            } else {
                if focus {
                    round(dc, &r, self.px(6), DARK.chrome, Some(DARK.line));
                }
                draw_text(dc, self.ui, if down { DARK.text } else { DARK.dim }, &t, r, mid);
            }
        });
    }
    /// The tick box stays a real one for keyboards and screen readers; only its looks are ours.
    fn ticked(&self, dc: HDC, r: RECT) {
        let on = unsafe { SendMessageW(self.tick, BM_GETCHECK, None, None) }.0 == 1;
        let focus = unsafe { GetFocus() } == self.tick;
        buffered(dc, r, |dc| {
            fill(dc, &r, DARK.chrome);
            let (s, y) = (self.px(18), (r.bottom - r.top - self.px(18)) / 2);
            let b = RECT { left: r.left, top: r.top + y, right: r.left + s, bottom: r.top + y + s };
            let edge = if focus { DARK.text } else { 0x5B6462 };
            round(dc, &b, self.px(4), if on { DARK.accent } else { DARK.chrome }, Some(edge));
            if on {
                brand::icon(dc, "M 6 12.5 L 10.3 16.8 L 18 8", &b, self.px(18), DARK.on_accent);
            }
            let t = RECT { left: b.right + self.px(9), ..r };
            draw_text(dc, self.ui, DARK.text, &window_text(self.tick), t, DT_SINGLELINE | DT_VCENTER);
        });
    }
}
/// The window's state, unless a message arrived while it is already in use.
fn with<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.as_mut().map(f)))
}
fn pressed(h: HWND, id: i32) {
    let Some((stage, off, newer, p, tick)) = with(|w| (w.stage, w.off, w.newer, w.p.clone(), w.tick)) else { return };
    let close = || unsafe {
        let _ = DestroyWindow(h);
    };
    match (id, stage) {
        (GO, Stage::Offer | Stage::Failed(_)) => {
            // An update leaves the desktop alone: whoever deleted the icon doesn't want it back.
            let on = !newer && unsafe { SendMessageW(tick, BM_GETCHECK, None, None) }.0 == 1;
            if let Ok(mut w) = WORK.lock() {
                *w = Work { done: 0., what: "", end: None };
            }
            std::thread::spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                end(if off { remove(&p, on) } else { install(&p, on) });
                CoUninitialize();
            });
            with(|w| (w.stage, w.shown, w.icon) = (Stage::Busy, 0., on));
            arrange(h);
        }
        (GO, Stage::Done) => {
            OPEN.set(!off);
            close()
        }
        (SKIP, _) => {
            if !off {
                if let Ok(x) = std::env::current_exe() {
                    reg_set(&p.key(false), w!("RunFrom"), &x.to_string_lossy());
                }
                RUN.set(true);
            }
            close()
        }
        _ => {}
    }
}
fn arrange(h: HWND) {
    // Moving and showing buttons sends messages back here, which `with` then ignores.
    with(|w| w.arrange(h));
}
extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                with(|w| w.paint(dc));
                let _ = EndPaint(h, &p);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_DRAWITEM => {
                with(|w| w.button(&*(l.0 as *const DRAWITEMSTRUCT)));
                return LRESULT(1);
            }
            WM_NOTIFY => {
                let n = &*(l.0 as *const NMCUSTOMDRAW);
                if n.hdr.code == NM_CUSTOMDRAW && n.hdr.idFrom == TICK as usize && n.dwDrawStage == CDDS_PREPAINT {
                    with(|w| w.ticked(n.hdc, n.rc));
                    return LRESULT(CDRF_SKIPDEFAULT as isize);
                }
            }
            WM_COMMAND if (w.0 >> 16) as u32 == BN_CLICKED => pressed(h, (w.0 & 0xffff) as i32),
            WM_TIMER => {
                let work = WORK.lock().map(|w| (w.done, w.end)).unwrap_or((0., None));
                let over = with(|w| {
                    if w.stage == Stage::Busy {
                        w.shown += (work.0 - w.shown) * 0.18;
                        if let Some(r) = work.1.filter(|r| r.is_err() || w.shown > 0.995) {
                            w.stage = r.map_or_else(Stage::Failed, |_| Stage::Done);
                            return true;
                        }
                    }
                    false
                });
                if over == Some(true) {
                    arrange(h);
                }
                let _ = InvalidateRect(Some(h), None, false);
            }
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(
                    h,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                with(|v| v.fonts((w.0 & 0xffff) as u32));
                arrange(h);
            }
            // Half-copied files help nobody: the few seconds of work are not interrupted.
            WM_CLOSE if with(|w| w.stage == Stage::Busy) != Some(false) => return LRESULT(0),
            WM_DESTROY => PostQuitMessage(0),
            _ => {}
        }
        DefWindowProcW(h, m, w, l)
    }
}
impl Win {
    fn fonts(&mut self, dpi: u32) {
        self.dpi = dpi;
        unsafe {
            for f in [self.title, self.ui] {
                let _ = DeleteObject(f.into());
            }
            (self.title, self.ui) = (font("Geist", 25, dpi, 500), font("Geist", 14, dpi, 500));
            for c in [self.main, self.other, self.tick] {
                SendMessageW(c, WM_SETFONT, Some(WPARAM(self.ui.0 as usize)), None);
            }
        }
    }
}
fn window(p: &Place, off: bool, newer: bool) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        gdip_start();
        load_fonts();
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: w!("IgrisSetup"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: LoadIconW(Some(inst), PCWSTR(1 as *const u16)).unwrap_or_default(),
            ..Default::default()
        });
        let dpi = GetDpiForSystem();
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut r = RECT { left: 0, top: 0, right: W * dpi as i32 / 96, bottom: H * dpi as i32 / 96 };
        let _ = AdjustWindowRectExForDpi(&mut r, style, false, Default::default(), dpi);
        let (cw, ch) = (r.right - r.left, r.bottom - r.top);
        let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - cw) / 2, (GetSystemMetrics(SM_CYSCREEN) - ch) / 2);
        let name = if off { w!("Remove Igris") } else { w!("Igris Setup") };
        let Ok(h) = CreateWindowExW(
            Default::default(),
            w!("IgrisSetup"),
            name,
            style,
            x,
            y,
            cw,
            ch,
            None,
            None,
            Some(inst),
            None,
        ) else {
            return;
        };
        dark_frame(h);
        let child = |s: i32, id: i32| {
            let s = WS_CHILD | WS_TABSTOP | WINDOW_STYLE(s as u32);
            let id = Some(HMENU(id as isize as *mut _));
            CreateWindowExW(Default::default(), w!("BUTTON"), w!(""), s, 0, 0, 0, 0, Some(h), id, Some(inst), None)
                .unwrap_or_default()
        };
        let (tick, main, other) = (child(BS_AUTOCHECKBOX, TICK), child(BS_OWNERDRAW, GO), child(BS_OWNERDRAW, SKIP));
        // A desktop icon is what most people want; deleting their pages is not.
        SendMessageW(tick, BM_SETCHECK, Some(WPARAM(!off as usize)), None);
        let mut v = Win {
            p: p.clone(),
            off,
            newer,
            icon: false,
            stage: Stage::Offer,
            shown: 0.,
            dpi,
            title: Default::default(),
            ui: Default::default(),
            main,
            other,
            tick,
        };
        v.fonts(GetDpiForWindow(h));
        WIN.set(Some(v));
        arrange(h);
        SetTimer(Some(h), 1, 33, None);
        let _ = ShowWindow(h, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(h);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_KEYDOWN && m.wParam.0 == VK_RETURN.0 as usize {
                let id = GetDlgCtrlID(GetFocus());
                pressed(h, if id == SKIP { SKIP } else { GO });
                continue;
            }
            if !IsDialogMessageW(h, &m).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        WIN.set(None);
        brand::drop_ground();
    }
}
/// Starts the installed Igris and lets its window come to the front.
fn open(exe: &Path, url: Option<&str>) -> bool {
    match std::process::Command::new(exe).args(url).spawn() {
        Ok(c) => {
            unsafe {
                let _ = AllowSetForegroundWindow(c.id());
            }
            true
        }
        Err(_) => false,
    }
}
/// Before the browser starts. True: carry on as the browser. False: this was setup, and it is done.
pub fn first(p: &Place, url: Option<&str>) -> bool {
    let (Ok(me), exe) = (std::env::current_exe(), p.exe()) else { return true };
    if !p.on() || same(&me, &exe) {
        return true;
    }
    let have = p.installed();
    if have.is_some_and(|v| v >= update::current()) {
        return !open(&exe, url); // already installed: this is just the old download
    }
    if have.is_none() && reg_get(&p.key(false), w!("RunFrom")).is_some_and(|x| Path::new(&x) == me) {
        return true;
    }
    window(p, false, have.is_some());
    if OPEN.get() {
        return !open(&exe, url);
    }
    RUN.get()
}
/// Taking Igris off. A program can't delete itself while it runs, so a copy in the temporary folder does it.
pub fn uninstall(p: &Place) {
    let Ok(me) = std::env::current_exe() else { return };
    if same(&me, &p.exe()) {
        let t = std::env::temp_dir().join("Igris-uninstall.exe");
        let started = std::fs::copy(&me, &t).and_then(|_| std::process::Command::new(&t).arg("--uninstall").spawn());
        if let Ok(c) = started {
            unsafe {
                let _ = AllowSetForegroundWindow(c.id());
            }
            return;
        }
    }
    window(p, true, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_places_exist() {
        let p = Place { base: crate::base(), real: true };
        for d in [true, false] {
            let l = p.link(d).expect("a known folder");
            assert!(l.ends_with("Igris.lnk") && l.parent().unwrap().is_dir(), "{}", l.display());
        }
        assert!(p.exe().ends_with(r"Programs\Igris\Igris.exe"));
        assert_eq!(p.key(true).to_string(), r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Igris");
    }
}
