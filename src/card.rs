// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The Igris Card: a picture of how many pages are kept and how few run, to paste into a post. Numbers only: no site, title or address is ever drawn, and nothing is sent.
use crate::{
    brand::{self, blend, Pic},
    win::{self, fill, DARK},
};
use std::{
    io::Write,
    path::{Path, PathBuf},
    result::Result::Ok,
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus::*},
        System::{DataExchange::*, Memory::*},
        UI::Shell::*,
    },
};

pub struct Facts {
    pub pages: usize,
    pub running: usize,
    pub mb: usize,
    pub saving: usize,
}
const W: i32 = 1600;
const H: i32 = 900;

/// The three lines on the card.
fn words(f: &Facts) -> [String; 3] {
    let mut s = if f.running > 0 && f.mb > 0 { format!("{} MB in use", f.mb) } else { String::new() };
    if f.saving > 0 {
        s = if s.is_empty() { format!("Saving {}%", f.saving) } else { format!("{s}, saving {}%", f.saving) };
    }
    [format!("{} {}", f.pages, if f.pages == 1 { "page" } else { "pages" }), format!("{} running", f.running), s]
}
/// Columns and tile width that fill the box best, and the space between tiles.
fn grid(n: usize, w: f32, h: f32) -> (usize, f32, f32) {
    (1..=n.max(1))
        .map(|c| {
            let rows = n.max(1).div_ceil(c) as f32;
            let t = (w / (c as f32 * 1.22 - 0.22)).min(h / (rows * 1.02 - 0.22)).min(130.);
            (c, t, t * 0.22)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
}
/// Which tiles are lit: spread out, never two on one tile.
fn lit(n: usize, cols: usize, on: usize) -> Vec<usize> {
    let on = on.min(n);
    let rows = n.div_ceil(cols);
    let mut v: Vec<usize> = vec![];
    for i in 0..on {
        let mut k = (2 * i + 1) * rows / (2 * on) * cols + ((0.35 + i as f32 * 0.618).fract() * cols as f32) as usize;
        while k >= n || v.contains(&k) {
            k = if k + 1 >= n { 0 } else { k + 1 };
        }
        v.push(k);
    }
    v
}

fn text(dc: HDC, px: i32, tight: i32, c: u32, s: &str, x: i32, y: i32) {
    unsafe {
        let f = CreateFontW(
            -px,
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            &HSTRING::from("Geist"),
        );
        SetTextCharacterExtra(dc, -tight);
        win::draw_text(dc, f, c, s, RECT { left: x, top: y, right: W, bottom: H }, DT_SINGLELINE | DT_NOCLIP);
        SetTextCharacterExtra(dc, 0);
        let _ = DeleteObject(f.into());
    }
}

fn draw(f: &Facts) -> Option<Pic> {
    unsafe {
        let mut p = Pic::new(W, H)?;
        let m = CreateCompatibleDC(None);
        let o = SelectObject(m, p.bmp.into());
        let all = RECT { left: 0, top: 0, right: W, bottom: H };
        fill(m, &all, DARK.chrome);
        brand::still_ground(m, &all, DARK.chrome, DARK.accent);
        let n = f.pages.min(600);
        let (x0, y0, bw, bh) = (880f32, 96f32, 624f32, 590f32);
        let (cols, t, gap) = grid(n, bw, bh);
        let th = t * 0.8;
        let rows = n.div_ceil(cols) as f32;
        let y0 = y0 + (bh - rows * (th + gap) + gap) / 2.;
        let x0 = x0 + (bw - cols as f32 * (t + gap) + gap) / 2.;
        let on = lit(n, cols, f.running);
        let at = |i: usize| (x0 + (i % cols) as f32 * (t + gap), y0 + (i / cols) as f32 * (th + gap));
        let d = p.dots();
        let reach = t * 0.7 + 34.;
        for &i in &on {
            let (x, y) = at(i);
            for yy in ((y - reach).max(0.) as i32)..((y + th + reach) as i32).min(H) {
                for xx in ((x - reach).max(0.) as i32)..((x + t + reach) as i32).min(W) {
                    let (a, b) = (xx as f32, yy as f32);
                    let q = ((x - a).max(a - x - t).max(0.).powi(2) + (y - b).max(b - y - th).max(0.).powi(2)).sqrt()
                        / reach;
                    let g = &mut d[(yy * W + xx) as usize];
                    *g = blend(*g, DARK.accent, (1. - q).max(0.).powi(2) * 0.34);
                }
            }
        }
        for i in 0..n {
            let (x, y) = at(i);
            let r = |a: f32, b: f32, c: f32, e: f32| RECT {
                left: (x + t * a).round() as i32,
                top: (y + th * b).round() as i32,
                right: (x + t * c).round() as i32,
                bottom: (y + th * e).round() as i32,
            };
            let l = on.contains(&i);
            let (body, edge, bar, inner) =
                if l { (DARK.accent, 0xB5FFDF, 0x06301F, 0x1FAE76) } else { (0x1A2226, 0x37454A, 0x4D5E62, 0x253035) };
            win::round(m, &r(0., 0., 1., 1.), ((t * 0.1) as i32).max(1), body, Some(edge));
            if t > 24. {
                fill(m, &r(0.13, 0.17, 0.46, 0.26), bar);
                fill(m, &r(0.13, 0.4, 0.87, 0.84), inner);
            }
        }
        // The name's picture has empty space around the letters: 6% on the left, 27% above.
        brand::wordmark(m, &RECT { left: 78, top: 44, right: 78 + 270, bottom: 44 + 172 }, DARK.chrome, 1.208);
        let [a, b, c] = words(f);
        text(m, 148, 6, DARK.text, &a, 94, 262);
        text(m, 148, 6, DARK.accent, &b, 94, 416);
        text(m, 52, 1, DARK.text, &c, 100, 598);
        SelectObject(m, o);
        let _ = DeleteDC(m);
        Some(p)
    }
}

fn save(p: &mut Pic, to: &Path) -> bool {
    unsafe {
        let mut b = std::ptr::null_mut();
        let png = windows::core::GUID::from_u128(0x557CF406_1A04_11D3_9A73_0000F81EF32E);
        let px = p.dots().as_ptr() as *const u8;
        if GdipCreateBitmapFromScan0(p.w, p.h, p.w * 4, 0x22009, Some(px), &mut b).0 != 0 {
            return false;
        }
        let ok = GdipSaveImageToFile(b as *mut _, &HSTRING::from(to), &png, std::ptr::null()).0 == 0;
        GdipDisposeImage(b as *mut _);
        ok
    }
}
/// Puts the picture where Ctrl+V finds it.
fn copy(p: &mut Pic, h: HWND) -> bool {
    unsafe {
        let (w, ht) = (p.w as usize, p.h as usize);
        let head = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: p.w,
            biHeight: p.h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let n = size_of_val(&head);
        let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, n + w * ht * 4) else { return false };
        let at = GlobalLock(g) as *mut u8;
        if at.is_null() {
            let _ = GlobalFree(Some(g));
            return false;
        }
        std::ptr::copy_nonoverlapping(&head as *const _ as *const u8, at, n);
        let d = p.dots();
        for y in 0..ht {
            std::ptr::copy_nonoverlapping(d[(ht - 1 - y) * w..].as_ptr() as *const u8, at.add(n + y * w * 4), w * 4);
        }
        let _ = GlobalUnlock(g);
        if OpenClipboard(Some(h)).is_err() {
            let _ = GlobalFree(Some(g));
            return false;
        }
        let _ = EmptyClipboard();
        let ok = SetClipboardData(8, Some(HANDLE(g.0))).is_ok();
        let _ = CloseClipboard();
        if !ok {
            let _ = GlobalFree(Some(g));
        }
        ok
    }
} // 8 is CF_DIB; Windows owns the memory once it is accepted

/// Where cards go: the Pictures folder, or `test` when the browser is being tested.
fn folder(test: Option<PathBuf>) -> Option<PathBuf> {
    test.or_else(|| unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    })
}
/// Draws the card, copies it, and saves it under a name that isn't taken. Returns (was it copied, the file).
pub fn make(f: &Facts, h: HWND, test: Option<PathBuf>) -> (bool, Option<PathBuf>) {
    let Some(mut p) = draw(f) else { return (false, None) };
    let quiet = test.is_some() && std::env::var_os("IGRIS_CLIP").is_none();
    let copied = !quiet && copy(&mut p, h);
    let file = folder(test)
        .and_then(|d| {
            (1..1000)
                .map(|i| d.join(if i == 1 { "Igris card.png".into() } else { format!("Igris card {i}.png") }))
                .find(|f| {
                    std::fs::OpenOptions::new().write(true).create_new(true).open(f).and_then(|mut x| x.flush()).is_ok()
                })
        })
        .filter(|f| {
            save(&mut p, f) || {
                let _ = std::fs::remove_file(f);
                false
            }
        });
    (copied, file)
}
/// Opens a card in the person's picture viewer.
pub fn show(f: &Path) {
    unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            &HSTRING::from(f),
            None,
            None,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn says_only_what_is_known() {
        let w = |pages, running, mb, saving| words(&Facts { pages, running, mb, saving });
        assert_eq!(w(412, 4, 640, 77), ["412 pages", "4 running", "640 MB in use, saving 77%"]);
        assert_eq!(w(1, 1, 200, 0), ["1 page", "1 running", "200 MB in use"]);
        assert_eq!(w(9, 0, 12, 60)[2], "Saving 60%");
        assert_eq!(w(9, 0, 0, 0)[2], "");
    }
    // A window station of its own has a clipboard of its own, so the person's clipboard is never touched.
    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowStationW(n: *const u16, f: u32, a: u32, s: *const u8) -> isize;
        fn SetProcessWindowStation(h: isize) -> i32;
        fn GetProcessWindowStation() -> isize;
        fn CreateDesktopW(n: *const u16, d: *const u16, m: *const u8, f: u32, a: u32, s: *const u8) -> isize;
        fn SetThreadDesktop(h: isize) -> i32;
    }
    #[test]
    fn copied_picture_can_be_pasted() {
        use windows::{core::w, Win32::UI::WindowsAndMessaging::*};
        std::thread::spawn(|| unsafe {
            let own = GetProcessWindowStation();
            let st = CreateWindowStationW(std::ptr::null(), 0, 0x37F, std::ptr::null());
            assert!(st != 0 && SetProcessWindowStation(st) != 0);
            let n: Vec<u16> = "card\0".encode_utf16().collect();
            let d = CreateDesktopW(n.as_ptr(), std::ptr::null(), std::ptr::null(), 0, 0x1FF, std::ptr::null());
            assert!(d != 0 && SetThreadDesktop(d) != 0);
            let h =
                CreateWindowExW(Default::default(), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None)
                    .unwrap();
            let mut p = Pic::new(3, 2).unwrap();
            p.dots().copy_from_slice(&[1, 2, 3, 4, 5, 6]);
            assert!(copy(&mut p, h));
            OpenClipboard(Some(h)).unwrap();
            let g = HGLOBAL(GetClipboardData(8).unwrap().0);
            let q = GlobalLock(g) as *const u8;
            let head = &*(q as *const BITMAPINFOHEADER);
            assert_eq!((head.biWidth, head.biHeight, head.biBitCount), (3, 2, 32));
            assert_eq!(std::slice::from_raw_parts(q.add(40) as *const u32, 6), [4, 5, 6, 1, 2, 3]);
            let _ = GlobalUnlock(g);
            CloseClipboard().unwrap();
            SetProcessWindowStation(own);
        })
        .join()
        .unwrap();
    }
    #[test]
    fn tiles_fit_and_lights_never_share_one() {
        for n in 1..=600 {
            let (c, t, g) = grid(n, 624., 590.);
            let rows = n.div_ceil(c) as f32;
            assert!(c as f32 * (t + g) - g < 624.5 && rows * (t * 0.8 + g) - g < 590.5, "{n}");
            for on in 0..=8 {
                let mut v = lit(n, c, on);
                assert!(v.iter().all(|i| *i < n));
                v.sort();
                v.dedup();
                assert_eq!(v.len(), on.min(n));
            }
        }
    }
}
