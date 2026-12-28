// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The Igris look: lettering and icons as strokes with rounded ends, written in a tiny path language on a 24-unit grid.
//! The new page's sculpted scene and name (pictures from art/) are brought to life here too. `M x y` move, `L x y` line, `C x1 y1 x2 y2 x y` curve, `Z` close,
//! `A cx cy r start sweep` arc in degrees, `O cx cy r` circle, `R x y w h r` rounded box, `D cx cy r` filled dot.
use std::ptr::null_mut;
use windows::Win32::{
    Foundation::RECT,
    Graphics::{Gdi::*, GdiPlus::*},
    UI::Shell::SHCreateMemStream,
};

pub const SIDEBAR: &str = "R 3.5 4.5 17 15 4.5 M 9.5 4.8 L 9.5 19.2";
pub const BACK: &str = "M 19 12 L 5.5 12 M 10.8 6 C 9.6 8.6 7.8 10.6 5.2 12 C 7.8 13.4 9.6 15.4 10.8 18";
pub const FWD: &str = "M 5 12 L 18.5 12 M 13.2 6 C 14.4 8.6 16.2 10.6 18.8 12 C 16.2 13.4 14.4 15.4 13.2 18";
pub const RELOAD: &str = "A 12 12 7.6 25 292 M 18.6 3.8 L 18.4 8 L 14.2 7.8";
pub const CLOSE: &str = "M 7 7 L 17 17 M 17 7 L 7 17";
pub const SHIELD: &str = "M 12 3.4 C 14.3 5.2 16.8 6 19.4 6.2 L 19.4 11.4 C 19.4 16 16.4 19.2 12 20.8 C 7.6 19.2 4.6 16 4.6 11.4 L 4.6 6.2 C 7.2 6 9.7 5.2 12 3.4 Z M 8.8 12.2 L 11.1 14.4 L 15.3 9.9";
pub const SHIELD_OFF: &str = "M 12 3.4 C 14.3 5.2 16.8 6 19.4 6.2 L 19.4 11.4 C 19.4 16 16.4 19.2 12 20.8 C 7.6 19.2 4.6 16 4.6 11.4 L 4.6 6.2 C 7.2 6 9.7 5.2 12 3.4 Z M 9.7 9.7 L 14.3 14.3 M 14.3 9.7 L 9.7 14.3";
pub const MENU: &str = "D 5.8 12 1.5 D 12 12 1.5 D 18.2 12 1.5";
pub const MIN: &str = "M 6.5 12 L 17.5 12";
pub const MAX: &str = "R 6.3 6.3 11.4 11.4 3.4";
pub const RESTORE: &str = "R 5.5 8.6 9.9 9.9 3 M 9 5.5 L 15 5.5 C 17.2 5.5 18.5 6.8 18.5 9 L 18.5 15";
pub const PLUS: &str = "M 12 5.5 L 12 18.5 M 5.5 12 L 18.5 12";
pub const OPEN: &str = "M 6.5 9.6 C 8.6 10.8 10.6 12.6 12 15 C 13.4 12.6 15.4 10.8 17.5 9.6";
pub const SHUT: &str = "M 9.6 6.5 C 10.8 8.6 12.6 10.6 15 12 C 12.6 13.4 10.8 15.4 9.6 17.5";
pub const FOLDER: &str = "M 3.5 8 C 3.5 6 4.5 5 6.5 5 L 8.8 5 C 9.9 5 10.6 5.4 11.2 6.2 L 12 7.3 L 17.5 7.3 C 19.5 7.3 20.5 8.3 20.5 10.3 L 20.5 16 C 20.5 18 19.5 19 17.5 19 L 6.5 19 C 4.5 19 3.5 18 3.5 16 Z";
pub const FOLDER_OPEN: &str = "M 3.5 8 C 3.5 6 4.5 5 6.5 5 L 8.8 5 C 9.9 5 10.6 5.4 11.2 6.2 L 12 7.3 L 17.5 7.3 C 19.5 7.3 20.5 8.3 20.5 10.3 L 20.5 16 C 20.5 18 19.5 19 17.5 19 L 6.5 19 C 4.5 19 3.5 18 3.5 16 Z M 3.8 11.4 L 20.2 11.4";
pub const GLOBE: &str = "O 12 12 8.4 M 3.8 12 L 20.2 12 M 12 3.7 C 8 8.4 8 15.6 12 20.3 C 16 15.6 16 8.4 12 3.7";
pub const SEARCH: &str = "O 10.8 10.8 6.3 M 15.5 15.5 L 19.8 19.8";
pub const STAR: &str =
    "M 12 4 L 14.4 9 L 19.9 9.7 L 15.9 13.5 L 16.9 19 L 12 16.3 L 7.1 19 L 8.1 13.5 L 4.1 9.7 L 9.6 9 Z";
pub const CLOCK: &str = "O 12 12 8.4 M 12 7.2 L 12 12 L 15.4 14";
pub const PAGE: &str = "R 5.5 3.5 13 17 3.6 M 9.2 9 L 14.8 9 M 9.2 13 L 13 13";
pub const CAMERA: &str = "R 3 6.5 12 11 3.6 M 15.2 10.8 L 20.5 8 L 20.5 16 L 15.2 13.2";
pub const SOUND: &str =
    "M 4.5 9.8 L 7.5 9.8 L 12 6 L 12 18 L 7.5 14.2 L 4.5 14.2 Z M 15.6 9.2 C 17.2 10.8 17.2 13.2 15.6 14.8";
pub const PIN: &str = "M 12 14.5 L 12 20.5 M 8.5 4 L 15.5 4 M 9.3 4 L 9.3 9 C 7.6 10 6.8 12 6.8 14.5 L 17.2 14.5 C 17.2 12 16.4 10 14.7 9 L 14.7 4";

/// Draws `path` with its origin at (x, y), `s` pixels per unit and strokes `w` pixels wide.
fn draw(dc: HDC, path: &str, x: f32, y: f32, s: f32, w: f32, c: u32) {
    unsafe {
        let (mut g, mut line, mut dots, mut pen, mut br) = (null_mut(), null_mut(), null_mut(), null_mut(), null_mut());
        let c = 0xFF000000 | c;
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        GdipCreatePath(FillModeWinding, &mut line);
        GdipCreatePath(FillModeWinding, &mut dots);
        let mut it = path.split_ascii_whitespace();
        let (mut px, mut py) = (0f32, 0f32);
        while let Some(k) = it.next() {
            let mut n = || it.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.) * s;
            match k {
                "M" => {
                    px = x + n();
                    py = y + n();
                    GdipStartPathFigure(line);
                }
                "L" => {
                    let (a, b) = (x + n(), y + n());
                    GdipAddPathLine(line, px, py, a, b);
                    px = a;
                    py = b;
                }
                "C" => {
                    let v = [x + n(), y + n(), x + n(), y + n(), x + n(), y + n()];
                    GdipAddPathBezier(line, px, py, v[0], v[1], v[2], v[3], v[4], v[5]);
                    px = v[4];
                    py = v[5];
                }
                "Z" => {
                    GdipClosePathFigure(line);
                }
                "A" => {
                    let (a, b, r) = (x + n(), y + n(), n());
                    let (t, d) = (n() / s, n() / s);
                    GdipStartPathFigure(line);
                    GdipAddPathArc(line, a - r, b - r, 2. * r, 2. * r, t, d);
                }
                "O" | "D" => {
                    let (a, b, r) = (x + n(), y + n(), n());
                    let p = if k == "O" { line } else { dots };
                    GdipStartPathFigure(p);
                    GdipAddPathEllipse(p, a - r, b - r, 2. * r, 2. * r);
                }
                "R" => {
                    let (a, b, w, h, r) = (x + n(), y + n(), n(), n(), 2. * n());
                    GdipStartPathFigure(line);
                    for (i, j, t) in
                        [(a, b, 180.), (a + w - r, b, 270.), (a + w - r, b + h - r, 0.), (a, b + h - r, 90.)]
                    {
                        GdipAddPathArc(line, i, j, r, r, t, 90.);
                    }
                    GdipClosePathFigure(line);
                }
                _ => {}
            }
        }
        GdipCreatePen1(c, w, UnitPixel, &mut pen);
        GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapRound);
        GdipSetPenLineJoin(pen, LineJoinRound);
        GdipDrawPath(g, pen, line);
        GdipDeletePen(pen);
        GdipCreateSolidFill(c, &mut br);
        GdipFillPath(g, br as *mut _, dots);
        GdipDeleteBrush(br as *mut _);
        GdipDeletePath(line);
        GdipDeletePath(dots);
        GdipDeleteGraphics(g);
    }
}

/// An icon `size` pixels wide in the middle of `r`.
pub fn icon(dc: HDC, path: &str, r: &RECT, size: i32, c: u32) {
    let s = size as f32;
    draw(
        dc,
        path,
        ((r.left + r.right - size) / 2) as f32,
        ((r.top + r.bottom - size) / 2) as f32,
        s / 24.,
        (s * 0.072).max(1.2),
        c,
    )
}

pub fn blend(a: u32, b: u32, t: f32) -> u32 {
    let t = (t.clamp(0., 1.) * 256.) as u32;
    let (rb, g) = (0xFF00FF, 0x00FF00);
    ((a & rb) * (256 - t) + (b & rb) * t) >> 8 & rb | ((a & g) * (256 - t) + (b & g) * t) >> 8 & g
}
pub fn now() -> f32 {
    static T: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T.get_or_init(std::time::Instant::now).elapsed().as_secs_f32()
}
/// A picture in memory that can be written to directly and shown quickly.
pub struct Pic {
    pub w: i32,
    pub h: i32,
    pub bmp: HBITMAP,
    px: *mut u32,
}
impl Drop for Pic {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.bmp.into());
        }
    }
}
impl Pic {
    pub fn new(w: i32, h: i32) -> Option<Pic> {
        unsafe {
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut px = null_mut();
            let bmp = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut px, None, 0).ok()?;
            (!px.is_null()).then_some(Pic { w, h, bmp, px: px as *mut u32 })
        }
    }
    pub fn dots(&mut self) -> &mut [u32] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.px, (self.w * self.h) as usize)
        }
    }
    fn show(&self, dc: HDC, x: i32, y: i32) {
        unsafe {
            let m = CreateCompatibleDC(Some(dc));
            let o = SelectObject(m, self.bmp.into());
            let _ = BitBlt(dc, x, y, self.w, self.h, Some(m), 0, 0, SRCCOPY);
            SelectObject(m, o);
            let _ = DeleteDC(m);
        }
    }
    /// The same picture at another width, standing on `bottom`.
    fn stretch(&self, dc: HDC, x: i32, bottom: i32, w: i32) {
        unsafe {
            let h = (self.h as i64 * w as i64 / self.w.max(1) as i64) as i32;
            let m = CreateCompatibleDC(Some(dc));
            let o = SelectObject(m, self.bmp.into());
            SetStretchBltMode(dc, COLORONCOLOR);
            let _ = StretchBlt(dc, x, bottom - h, w, h, Some(m), 0, 0, self.w, self.h, SRCCOPY);
            SelectObject(m, o);
            let _ = DeleteDC(m);
        }
    }
    /// One of our own embedded pictures, scaled to fit.
    fn art(b: &[u8], w: i32, h: Option<i32>) -> Option<Pic> {
        unsafe {
            let s = SHCreateMemStream(Some(b))?;
            let mut i = null_mut();
            if GdipCreateBitmapFromStream(&s, &mut i).0 != 0 {
                return None;
            }
            let (mut a, mut c) = (1u32, 1u32);
            GdipGetImageWidth(i as *mut _, &mut a);
            GdipGetImageHeight(i as *mut _, &mut c);
            let h = h.unwrap_or((w as i64 * c as i64 / a as i64) as i32);
            let p = Pic::new(w, h.max(1));
            if let Some(p) = &p {
                let m = CreateCompatibleDC(None);
                let o = SelectObject(m, p.bmp.into());
                let mut g = null_mut();
                GdipCreateFromHDC(m, &mut g);
                GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
                GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                GdipDrawImageRectI(g, i as *mut _, 0, 0, p.w, p.h);
                GdipDeleteGraphics(g);
                SelectObject(m, o);
                let _ = DeleteDC(m);
            }
            GdipDisposeImage(i as *mut _);
            p
        }
    }
}

/// How the eyes look at time `t`: (light, openness). A slow breath, and a blink every nine seconds.
pub fn eyes(t: f32) -> (f32, f32) {
    let b = (t + 4.) % 9.;
    let shut = (1. - ((b - 0.11) / 0.11).abs()).max(0.);
    (0.86 + 0.14 * (t * 1.3).sin(), 1. - 0.92 * shut)
}
struct Name {
    still: Vec<u32>,
    eyes: Vec<u32>,
    pic: Pic,
}
/// The sculpted name. The dots of the two i's are the knight's eyes, kept apart so they can glow and blink.
pub fn wordmark(dc: HDC, r: &RECT, back: u32, t: f32) {
    thread_local! { static NAME: std::cell::RefCell<Option<Name>> = Default::default(); }
    let h = r.bottom - r.top;
    NAME.with_borrow_mut(|n| {
        if n.as_ref().is_none_or(|n| n.pic.h != h) {
            let w = h * 25 / 16;
            *n = (|| {
                let still = Pic::art(include_bytes!("../art/name.jpg"), w, Some(h))?.dots().to_vec();
                let eyes = Pic::art(include_bytes!("../art/eyes.jpg"), w, Some(h))?.dots().to_vec();
                Some(Name { still, eyes, pic: Pic::new(w, h)? })
            })();
        }
        let Some(n) = n else { return };
        let (w, (light, open)) = (n.pic.w as usize, eyes(t));
        let (still, eye) = (&n.still, &n.eyes);
        let d = n.pic.dots();
        d.copy_from_slice(still);
        let (top, mid) = (h as usize * 27 / 100, h as f32 * 0.178);
        for y in 0..top {
            let q = mid + (y as f32 + 0.5 - mid) / open;
            if q < 0. || q >= top as f32 {
                continue;
            }
            let q = q as usize;
            for x in 0..w {
                d[y * w + x] = blend(back, eye[q * w + x], light);
            }
        }
        n.pic.show(dc, (r.left + r.right - n.pic.w) / 2, r.top);
    })
}

struct Scene {
    still: Vec<u32>,
    grass: Vec<u32>,
    cover: Vec<u8>,
    sway: Vec<u8>,
    spans: Vec<(usize, usize)>,
    wind: Vec<f32>,
    pic: Pic,
    born: f32,
}
thread_local! { static SCENE: std::cell::RefCell<Option<Scene>> = Default::default(); }
fn build(w: i32, t: f32) -> Option<Scene> {
    let still = Pic::art(include_bytes!("../art/ground.jpg"), w, None)?;
    let h = still.h;
    let mut still = still;
    let still = still.dots().to_vec();
    let grass = Pic::art(include_bytes!("../art/grass.jpg"), w, Some(h))?.dots().to_vec();
    let cover: Vec<u8> = Pic::art(include_bytes!("../art/grass_a.jpg"), w, Some(h))?
        .dots()
        .iter()
        .map(|p| {
            let a = p & 255;
            if a < 5 {
                0
            } else {
                a as u8
            }
        })
        .collect();
    // A blade is rooted where it leaves the ground and free at its tip: how far each dot may move grows with its height above its own root.
    let (sw, sh) = (w as usize, h as usize);
    let mut raw = vec![0f32; sw * sh];
    let reach = sh as f32 * 0.30;
    for x in 0..sw {
        let mut run = 0f32;
        for y in (0..sh).rev() {
            run = if cover[y * sw + x] > 40 { run + 1. } else { (run - 2.5).max(0.) };
            raw[y * sw + x] = (run / reach).min(1.);
        }
    }
    let mut sway = vec![0u8; sw * sh];
    let n = 7usize;
    for y in 0..sh {
        let row = &raw[y * sw..(y + 1) * sw];
        let mut sum: f32 = row[..n.min(sw)].iter().sum();
        for x in 0..sw {
            if x + n < sw {
                sum += row[x + n];
            }
            if x > n {
                sum -= row[x - n - 1];
            }
            sway[y * sw + x] = ((sum / (2 * n + 1) as f32).clamp(0., 1.) * 255.) as u8;
        }
    }
    let mut spans = vec![];
    for y in 0..sh {
        let mut x = 0;
        while x < sw {
            if cover[y * sw + x] == 0 {
                x += 1;
                continue;
            }
            let a = x;
            let mut last = x;
            while x < sw && x - last < 14 {
                if cover[y * sw + x] != 0 {
                    last = x;
                }
                x += 1;
            }
            spans.push((y * sw + a.saturating_sub(6), y * sw + (last + 7).min(sw)));
        }
    }
    spans.dedup();
    Some(Scene { still, grass, cover, sway, spans, wind: vec![0.; sw], pic: Pic::new(w, h)?, born: t })
}
/// How long the width must hold still before the scene is unpacked again at the new size.
const SETTLE: f32 = 0.18;
thread_local! { static WIDTH: std::cell::Cell<(i32, f32)> = const { std::cell::Cell::new((0, 0.)) }; }
#[cfg(feature = "testing")]
pub static BUILDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// One frame of the scene at the foot of a new page: sculpted stones, moss, a resting sword, with wind in the grass and a few drifting sparks. It is unpacked only when `make` is set, after the window is up, so it never delays starting.
pub fn ground(dc: HDC, r: &RECT, k: f32, back: u32, accent: u32, t: f32, make: bool, live: bool) -> bool {
    let w = r.right - r.left;
    if w <= 0 {
        return true;
    }
    SCENE.with_borrow_mut(|sc| {
        if let Some(s) = sc.as_ref().filter(|s| s.pic.w != w) {
            let (at, since) = WIDTH.get();
            if at != w {
                WIDTH.set((w, t));
            }
            if !make || at != w || t - since < SETTLE {
                s.pic.stretch(dc, r.left, r.bottom, w);
                return true;
            }
        }
        if sc.as_ref().is_none_or(|s| s.pic.w != w) {
            if !make {
                return false;
            }
            #[cfg(feature = "testing")]
            BUILDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let born = sc.as_ref().map_or(t, |s| s.born);
            *sc = None;
            *sc = build(w, born);
        }
        let Some(s) = sc.as_mut() else { return true };
        let (sw, h) = (w as usize, s.pic.h);
        let fade = if live { ((t - s.born) / 0.7).clamp(0., 1.) } else { 1. };
        for x in 0..sw {
            let u = x as f32 / k;
            let gust = (t * 0.42 - u * 0.0042).sin().max(0.).powi(3);
            s.wind[x] = k * (1.5 * (t * 0.95 - u * 0.011).sin() + 0.55 * (t * 2.2 - u * 0.085).sin() + 3.2 * gust);
        }
        let (still, grass, cover, sway, wind) = (&s.still, &s.grass, &s.cover, &s.sway, &s.wind);
        let d = s.pic.dots();
        d.copy_from_slice(still);
        let (rb, gg) = (0xFF00FFu32, 0x00FF00u32);
        for &(a, b) in &s.spans {
            let row = a / sw * sw;
            for i in a..b {
                let m = sway[i];
                let f = (i - row) as f32 - wind[i - row] * m as f32 / 255.;
                let f = f.clamp(0., sw as f32 - 1.01);
                let j = f as usize;
                if j + 1 >= sw {
                    continue;
                }
                let q = ((f - j as f32) * 256.) as u32;
                let j = row + j;
                let c = (cover[j] as u32 * (256 - q) + cover[j + 1] as u32 * q) >> 8;
                if c == 0 {
                    continue;
                }
                let (x, y) = (grass[j], grass[j + 1]);
                let g =
                    ((x & rb) * (256 - q) + (y & rb) * q) >> 8 & rb | ((x & gg) * (256 - q) + (y & gg) * q) >> 8 & gg;
                let left = 255 - c;
                let p = d[i];
                let ch = |s: u32| {
                    let v = (g >> s & 255) as i32
                        + (((p >> s & 255) as i32 - (back >> s & 255) as i32) * left as i32) / 255;
                    (v.clamp(0, 255) as u32) << s
                };
                d[i] = ch(0) | ch(8) | ch(16);
            }
        }
        let sh = h as usize;
        let b = h as f32;
        for i in 0..9 {
            let f = i as f32;
            let side = if i % 5 < 3 { f * 0.047 + 0.02 } else { 0.98 - f * 0.035 };
            let life = (t * 0.05 + f * 0.371).fract();
            let x = side * w as f32 + ((t * 0.31 + f * 1.9).sin() * 16. + life * 22.) * k;
            let y = b * (0.72 - life * 0.62);
            let glow = (life * std::f32::consts::PI).sin() * (0.62 + 0.38 * (t * 1.7 + f * 2.4).sin());
            let rad = 6. * k;
            for yy in (y - rad).max(0.) as usize..((y + rad).max(0.) as usize + 1).min(sh) {
                for xx in (x - rad).max(0.) as usize..((x + rad).max(0.) as usize + 1).min(sw) {
                    let q = ((xx as f32 + 0.5 - x).powi(2) + (yy as f32 + 0.5 - y).powi(2)).sqrt() / k;
                    let a = (1.5 - q).clamp(0., 1.) * 0.7 + (1. - q / 6.).max(0.).powi(2) * 0.28;
                    let p = &mut d[yy * sw + xx];
                    *p = blend(*p, accent, a * glow);
                }
            }
        }
        if fade < 1. {
            for p in d.iter_mut() {
                *p = blend(back, *p, fade);
            }
        }
        let s = &*s;
        s.pic.show(dc, r.left, r.bottom - h);
        true
    })
}
/// The scene once, without wind, for a picture. The new page keeps its own.
pub fn still_ground(dc: HDC, r: &RECT, back: u32, accent: u32) {
    let own = SCENE.take();
    ground(dc, r, (r.right - r.left) as f32 / 1600., back, accent, 40., true, false);
    SCENE.set(own);
}
/// The scene has been drawn and has finished fading in.
pub fn drawn() -> bool {
    SCENE.with_borrow(|s| s.as_ref().is_some_and(|s| now() - s.born > 0.8))
}
/// A site is showing: let go of the scene.
pub fn drop_ground() {
    SCENE.with_borrow_mut(|s| *s = None)
}
