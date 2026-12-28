// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Small Windows helpers: drawing, theme, memory.
use std::{cell::RefCell, collections::HashMap, result::Result::Ok};
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*, GdiPlus::*},
    System::{LibraryLoader::*, ProcessStatus::*, SystemInformation::*, Threading::*},
    UI::{HiDpi::*, Shell::SHCreateMemStream, WindowsAndMessaging::*},
};

pub fn rgb(h: u32) -> COLORREF {
    COLORREF((h >> 16 & 255) | (h & 0xff00) | (h & 255) << 16)
}
/// One look, always dark: neutral near-black, with the sidebar one shade lifted instead of outlined. Green marks only what is active or needs a decision.
#[derive(Clone, Copy)]
pub struct Theme {
    pub chrome: u32,
    pub side: u32,
    pub field: u32,
    pub text: u32,
    pub dim: u32,
    pub line: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub hover: u32,
    pub press: u32,
}
pub const DARK: Theme = Theme {
    chrome: 0x0A0B0C,
    side: 0x131516,
    field: 0x1D2021,
    text: 0xECEFEE,
    dim: 0x999F9D,
    line: 0x2B2F30,
    accent: 0x3DDC97,
    on_accent: 0x04150D,
    hover: 0x191B1C,
    press: 0x27A974,
};
pub fn dark_frame(h: HWND) {
    unsafe {
        let b = BOOL(1);
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &b as *const _ as *const _, 4);
        let c = rgb(DARK.line);
        let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &c as *const _ as *const _, 4);
        // Pop-up menus: SetPreferredAppMode(ForceDark), exported by number only. Without it they follow the Windows setting.
        if let Ok(l) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) {
            if let Some(f) = GetProcAddress(l, windows::core::PCSTR(135 as *const u8)) {
                let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
                f(2);
            }
        }
    }
}

pub fn private_bytes(pid: Option<u32>) -> usize {
    unsafe {
        let h = match pid {
            None => GetCurrentProcess(),
            Some(p) => match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p) {
                Ok(h) => h,
                Err(_) => return 0,
            },
        };
        let mut c = PROCESS_MEMORY_COUNTERS::default();
        let _ = GetProcessMemoryInfo(h, &mut c, size_of_val(&c) as u32);
        if pid.is_some() {
            let _ = CloseHandle(h);
        }
        c.PagefileUsage
    }
}
/// Every name a site's address passes through, as the PC's own name service reports them.
pub fn names(host: &str) -> Vec<String> {
    use windows::Win32::NetworkManagement::Dns::*;
    unsafe {
        let mut o: *mut DNS_RECORDA = std::ptr::null_mut();
        let mut v = vec![];
        if DnsQuery_W(&HSTRING::from(host), DNS_TYPE_A, DNS_QUERY_STANDARD, None, &mut o, None).is_ok() {
            let mut r = o as *const DNS_RECORDW;
            while !r.is_null() {
                for n in [
                    (*r).pName,
                    if (*r).wType == DNS_TYPE_CNAME.0 {
                        (*r).Data.CNAME.pNameHost
                    } else {
                        windows::core::PWSTR::null()
                    },
                ] {
                    if !n.is_null() {
                        v.extend(n.to_string());
                    }
                }
                r = (*r).pNext;
            }
        }
        if !o.is_null() {
            DnsFree(Some(o as *const _), DnsFreeRecordList);
        }
        v
    }
}
pub fn free_ram() -> u64 {
    unsafe {
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let _ = GlobalMemoryStatusEx(&mut m);
        m.ullAvailPhys
    }
}

/// Geist Medium (SIL Open Font License) travels inside the program: same look on every PC, nothing to install.
pub fn load_fonts() {
    let b = include_bytes!("../font/Geist-500.ttf");
    let mut n = 0u32;
    unsafe {
        let _ = AddFontMemResourceEx(b.as_ptr() as *const _, b.len() as u32, None, &mut n);
    }
}
pub fn font(face: &str, px: i32, dpi: u32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -(px * dpi as i32 / 96),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            &HSTRING::from(face),
        )
    }
}
pub fn fill(dc: HDC, r: &RECT, c: u32) {
    unsafe {
        let b = CreateSolidBrush(rgb(c));
        FillRect(dc, r, b);
        let _ = DeleteObject(b.into());
    }
}
pub fn draw_text(dc: HDC, f: HFONT, c: u32, s: &str, mut r: RECT, fmt: DRAW_TEXT_FORMAT) {
    unsafe {
        if s.is_empty() {
            return;
        }
        let o = SelectObject(dc, f.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, rgb(c));
        let mut v: Vec<u16> = s.encode_utf16().collect();
        DrawTextW(dc, &mut v, &mut r, fmt | DT_NOPREFIX);
        SelectObject(dc, o);
    }
}
pub fn text_width(dc: HDC, f: HFONT, s: &str) -> i32 {
    unsafe {
        let o = SelectObject(dc, f.into());
        let v: Vec<u16> = s.encode_utf16().collect();
        let mut z = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &v, &mut z);
        SelectObject(dc, o);
        z.cx
    }
}

thread_local! { static ICONS: RefCell<HashMap<String, *mut GpBitmap>> = RefCell::default(); }
pub fn gdip_start() {
    unsafe {
        let mut t = 0usize;
        let i = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        GdiplusStartup(&mut t, &i, std::ptr::null_mut());
    }
}
pub fn icon_known(h: &str) -> bool {
    ICONS.with_borrow(|m| m.contains_key(h))
}
pub fn icon_set(h: &str, png: Option<&[u8]>) {
    unsafe {
        let mut b: *mut GpBitmap = std::ptr::null_mut();
        if let Some(s) = png.and_then(|p| SHCreateMemStream(Some(p))) {
            GdipCreateBitmapFromStream(&s, &mut b);
        }
        if let Some(old) = ICONS.with_borrow_mut(|m| m.insert(h.to_string(), b)) {
            if !old.is_null() {
                GdipDisposeImage(old as *mut _);
            }
        }
    }
}
pub fn icon_forget() {
    ICONS.with_borrow_mut(|m| {
        for (_, b) in m.drain() {
            if !b.is_null() {
                unsafe {
                    GdipDisposeImage(b as *mut _);
                }
            }
        }
    });
}
pub fn icon_draw(dc: HDC, h: &str, x: i32, y: i32, s: i32, faded: bool) -> bool {
    unsafe {
        let b = ICONS.with_borrow(|m| m.get(h).copied()).unwrap_or(std::ptr::null_mut());
        if b.is_null() {
            return false;
        }
        let (mut g, mut at, mut wd, mut ht) = (std::ptr::null_mut(), std::ptr::null_mut(), 0u32, 0u32);
        GdipCreateFromHDC(dc, &mut g);
        GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
        GdipCreateImageAttributes(&mut at);
        let mut m = ColorMatrix { m: [0.0; 25] };
        for i in 0..5 {
            m.m[i * 6] = 1.0;
        }
        if faded {
            m.m[18] = 0.45;
        }
        GdipSetImageAttributesColorMatrix(
            at,
            ColorAdjustTypeDefault,
            true,
            &m,
            std::ptr::null(),
            ColorMatrixFlagsDefault,
        );
        GdipGetImageWidth(b as *mut _, &mut wd);
        GdipGetImageHeight(b as *mut _, &mut ht);
        GdipDrawImageRectRectI(
            g,
            b as *mut _,
            x,
            y,
            s,
            s,
            0,
            0,
            wd as i32,
            ht as i32,
            UnitPixel,
            at,
            0,
            std::ptr::null_mut(),
        );
        GdipDisposeImageAttributes(at);
        GdipDeleteGraphics(g);
        true
    }
}
/// Antialiased rounded rectangle, optionally outlined.
pub fn round(dc: HDC, r: &RECT, rad: i32, c: u32, line: Option<u32>) {
    unsafe {
        let (mut g, mut p) = (std::ptr::null_mut(), std::ptr::null_mut());
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipCreatePath(FillModeAlternate, &mut p);
        let (x, y, w, h, d) = (
            r.left as f32,
            r.top as f32,
            (r.right - r.left - 1) as f32,
            (r.bottom - r.top - 1) as f32,
            2.0 * rad as f32,
        );
        for (ax, ay, a) in [(x, y, 180.0), (x + w - d, y, 270.0), (x + w - d, y + h - d, 0.0), (x, y + h - d, 90.0)] {
            GdipAddPathArc(p, ax, ay, d, d, a, 90.0);
        }
        GdipClosePathFigure(p);
        let mut b = std::ptr::null_mut();
        GdipCreateSolidFill(0xFF000000 | c, &mut b);
        GdipFillPath(g, b as *mut _, p);
        GdipDeleteBrush(b as *mut _);
        if let Some(l) = line {
            let mut pen = std::ptr::null_mut();
            GdipCreatePen1(0xFF000000 | l, 1.0, UnitPixel, &mut pen);
            GdipDrawPath(g, pen, p);
            GdipDeletePen(pen);
        }
        GdipDeletePath(p);
        GdipDeleteGraphics(g);
    }
}
/// Paint through an off-screen bitmap so nothing flickers.
pub fn buffered(dc: HDC, r: RECT, f: impl FnOnce(HDC)) {
    unsafe {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            return;
        }
        let m = CreateCompatibleDC(Some(dc));
        let b = CreateCompatibleBitmap(dc, w, h);
        let o = SelectObject(m, b.into());
        let _ = SetViewportOrgEx(m, -r.left, -r.top, None);
        f(m);
        let _ = SetViewportOrgEx(m, 0, 0, None);
        let _ = BitBlt(dc, r.left, r.top, w, h, Some(m), 0, 0, SRCCOPY);
        SelectObject(m, o);
        let _ = DeleteObject(b.into());
        let _ = DeleteDC(m);
    }
}
pub fn metric(i: SYSTEM_METRICS_INDEX, dpi: u32) -> i32 {
    unsafe { GetSystemMetricsForDpi(i, dpi) }
}
pub fn window_text(h: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(h) as usize;
        let mut v = vec![0u16; n + 1];
        let n = GetWindowTextW(h, &mut v) as usize;
        String::from_utf16_lossy(&v[..n])
    }
}
pub fn ask(h: HWND, title: &str, body: &str) -> bool {
    unsafe {
        MessageBoxW(Some(h), &HSTRING::from(body), &HSTRING::from(title), MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2)
            == IDOK
    }
}
pub fn tell(h: HWND, title: &str, body: &str) {
    unsafe {
        MessageBoxW(Some(h), &HSTRING::from(body), &HSTRING::from(title), MB_OK);
    }
}
pub fn open_outside(u: &crate::safeurl::SafeUrl) {
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(u.as_str()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}
