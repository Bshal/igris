// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Updates. Igris reads one small signed note from its GitHub page, about once a day. Nothing is downloaded or changed until the person clicks.
//! The note is signed with a key that never leaves the maintainer's PC, so a stolen GitHub account can't push a fake Igris.
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::{Networking::WinHttp::*, Security::Cryptography::*};

/// The public half of the signing key (X then Y). `sign.ps1` holds the other half.
#[cfg_attr(feature = "testing", allow(dead_code))]
const KEY: &str = include_str!("../res/update.pub");
#[cfg_attr(feature = "testing", allow(dead_code))]
const PAGE: &str = "https://github.com/Bshal/igris/releases";

pub type Version = [u32; 3];
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    hash: [u8; 32],
    size: usize,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fail {
    /// GitHub couldn't be reached.
    Offline,
    /// What arrived is not something we signed.
    Fake,
    /// The new file couldn't be put in place.
    Folder,
}

pub fn show(v: Version) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}
fn version(s: &str) -> Option<Version> {
    let v: Vec<u32> = s.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let v: Version = v.try_into().ok()?;
    (show(v) == s).then_some(v)
}
pub fn current() -> Version {
    #[cfg(feature = "testing")]
    if let Some(v) = std::env::var("IGRIS_UPDATE_FROM").ok().and_then(|s| version(&s)) {
        return v;
    }
    version(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}
/// Test builds never ask GitHub: they use the address and key they are given, or none.
#[cfg(feature = "testing")]
fn source() -> Option<(String, String)> {
    Some((std::env::var("IGRIS_UPDATE_URL").ok()?, std::env::var("IGRIS_UPDATE_KEY").ok()?))
}
#[cfg(not(feature = "testing"))]
fn source() -> Option<(String, String)> {
    Some((PAGE.into(), KEY.into()))
}

fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    let b = s.as_bytes();
    if b.len() != N * 2 || !b.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut o = [0; N];
    for (i, x) in o.iter_mut().enumerate() {
        *x = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(o)
}
fn sha256(b: &[u8]) -> Option<[u8; 32]> {
    let mut o = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut o) }.is_ok().then_some(o)
}
fn signed(body: &[u8], sig: &[u8; 64], key: &str) -> bool {
    let (Some(xy), Some(hash)) = (unhex::<64>(key.trim()), sha256(body)) else { return false };
    let mut blob = Vec::with_capacity(72);
    blob.extend_from_slice(&BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes());
    blob.extend_from_slice(&32u32.to_le_bytes());
    blob.extend_from_slice(&xy);
    unsafe {
        let mut k = BCRYPT_KEY_HANDLE::default();
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut k, &blob, 0).is_err() {
            return false;
        }
        let ok = BCryptVerifySignature(k, None, &hash, sig, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(k);
        ok
    }
}
/// Reads the note. The signature is checked before anything it says is believed.
fn read(note: &[u8], key: &str) -> Option<Release> {
    let s = std::str::from_utf8(note).ok()?;
    let (body, sig) = s.split_at(s.find("sig ")?);
    let sig = unhex::<64>(sig.strip_prefix("sig ")?.trim_end())?;
    if !signed(body.as_bytes(), &sig, key) {
        return None;
    }
    let mut l = body.lines();
    if l.next()? != "igris-update 1" {
        return None;
    }
    let r = Release {
        version: version(l.next()?.strip_prefix("version ")?)?,
        hash: unhex(l.next()?.strip_prefix("sha256 ")?)?,
        size: l.next()?.strip_prefix("size ")?.parse().ok()?,
    };
    l.next().is_none().then_some(r)
}

struct Net(*mut core::ffi::c_void);
impl Drop for Net {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}
/// Fetches one file, never more than `max` bytes. Redirects may not leave https (the Windows default). Sends no version, no cookie, no identifier.
fn get(url: &str, max: usize) -> Result<Vec<u8>, Fail> {
    let u = url::Url::parse(url).map_err(|_| Fail::Fake)?;
    let secure = u.scheme() == "https";
    if !secure && !cfg!(feature = "testing") {
        return Err(Fail::Fake);
    }
    let host = HSTRING::from(u.host_str().ok_or(Fail::Fake)?);
    let live = |h: *mut core::ffi::c_void| if h.is_null() { Err(Fail::Offline) } else { Ok(Net(h)) };
    let off = |_| Fail::Offline;
    unsafe {
        let s = live(WinHttpOpen(w!("Igris"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        // GitHub answers from several addresses. If one is dead, Windows needs about 21 seconds to move on to the next, so connecting gets time for a few.
        WinHttpSetTimeouts(s.0, 15000, 90000, 30000, 30000).map_err(off)?;
        let c = live(WinHttpConnect(s.0, &host, u.port_or_known_default().unwrap_or(443), 0))?;
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let path = HSTRING::from(u.path());
        let r =
            live(WinHttpOpenRequest(c.0, w!("GET"), &path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
        WinHttpSetOption(Some(r.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&WINHTTP_DISABLE_COOKIES.to_le_bytes()))
            .map_err(off)?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(off)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(off)?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut code as *mut _ as *mut _),
            &mut n,
            std::ptr::null_mut(),
        )
        .map_err(off)?;
        if code != 200 {
            return Err(Fail::Offline);
        }
        let (mut out, mut part) = (vec![], vec![0u8; 65536]);
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, part.as_mut_ptr() as *mut _, part.len() as u32, &mut n).map_err(off)?;
            if n == 0 {
                return Ok(out);
            }
            if out.len() + n as usize > max {
                return Err(Fail::Fake);
            }
            out.extend_from_slice(&part[..n as usize]);
        }
    }
}

/// Is there something newer? An older or equal note is ignored, so nobody can push people back to a version with a known hole.
pub fn check() -> Result<Option<Release>, Fail> {
    let (page, key) = source().ok_or(Fail::Offline)?;
    let r = read(&get(&format!("{page}/latest/download/update.txt"), 1024)?, &key).ok_or(Fail::Fake)?;
    Ok((r.version > current()).then_some(r))
}
/// Whether this build may look for updates by itself.
pub fn ready() -> bool {
    source().is_some()
}
/// Downloads the new Igris, proves it is the signed one, and puts it where the running one is.
pub fn install(r: Release, exe: &Path) -> Result<(), Fail> {
    let (page, _) = source().ok_or(Fail::Offline)?;
    let b = get(&format!("{page}/download/v{}/Igris.exe", show(r.version)), r.size)?;
    if b.len() != r.size || sha256(&b) != Some(r.hash) {
        return Err(Fail::Fake);
    }
    swap(exe, &b).map_err(|_| Fail::Folder)
}
fn beside(exe: &Path, end: &str) -> PathBuf {
    let mut s = exe.as_os_str().to_owned();
    s.push(end);
    s.into()
}
/// Windows lets a running program be renamed but not overwritten: the old one steps aside, and comes back if the new one can't take its place.
fn swap(exe: &Path, b: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let (new, old) = (beside(exe, ".new"), beside(exe, ".old"));
    for f in [&new, &old] {
        match std::fs::remove_file(f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    let put = || {
        let mut f = std::fs::File::create_new(&new)?;
        f.write_all(b)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(exe, &old)?;
        std::fs::rename(&new, exe).inspect_err(|_| {
            let _ = std::fs::rename(&old, exe);
        })
    };
    put().inspect_err(|_| {
        let _ = std::fs::remove_file(&new);
    })
}
/// The version before this one is no longer needed once this one runs.
pub fn tidy() {
    if let Ok(x) = std::env::current_exe() {
        let _ = std::fs::remove_file(beside(&x, ".old"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // A throwaway key made for this test, and a note signed with it by the same Windows code that sign.ps1 uses.
    const TKEY: &str = include_str!("../tests/update/key.pub");
    const NOTE: &str = include_str!("../tests/update/update.txt");

    #[test]
    fn believes_only_what_was_signed() {
        let r = read(NOTE.as_bytes(), TKEY).expect("a properly signed note");
        assert_eq!((r.version, r.size), ([9, 8, 7], 12));
        assert_eq!(Some(r.hash), sha256(b"hello igris\n"));
        assert!(read(NOTE.as_bytes(), KEY).is_none(), "another key");
        for (a, b) in
            [("9.8.7", "9.8.8"), ("size 12", "size 13"), ("sha256 ", "sha256 0"), ("igris-update 1", "igris-update 2")]
        {
            assert!(read(NOTE.replacen(a, b, 1).as_bytes(), TKEY).is_none(), "{a} changed");
        }
        for i in 0..NOTE.trim_end().len() {
            let mut b = NOTE.as_bytes().to_vec();
            b[i] ^= 2;
            assert!(read(&b, TKEY).is_none(), "byte {i} changed");
            assert!(read(&NOTE.as_bytes()[..i], TKEY).is_none(), "cut at {i}");
        }
    }
    #[test]
    #[ignore = "needs the internet"]
    fn github_answers() {
        let b = get(&format!("{PAGE}/download/v0.3.1/Igris.exe"), 2338816)
            .expect("a published file, over https and a redirect");
        let sum = get(&format!("{PAGE}/download/v0.3.1/Igris.exe.sha256"), 200).unwrap();
        assert_eq!(sha256(&b), unhex(&String::from_utf8(sum).unwrap()[..64]));
        assert_eq!(get(&format!("{PAGE}/download/v0.3.1/Igris.exe"), 1000), Err(Fail::Fake), "bigger than promised");
        assert_eq!(get(&format!("{PAGE}/download/v0.3.1/none"), 1000), Err(Fail::Offline));
    }
    #[test]
    fn the_real_key_is_usable() {
        assert!(unhex::<64>(KEY.trim()).is_some());
    }
    #[test]
    fn versions_compare_as_numbers() {
        assert!(version("0.10.0") > version("0.9.9"));
        for s in ["", "1", "1.2", "1.2.3.4", "1.2.x", "01.2.3", "1.2.-3", "+1.2.3", "../1.2"] {
            assert!(version(s).is_none(), "{s}");
        }
    }
    #[test]
    fn swap_keeps_a_way_back() {
        let d = std::env::temp_dir().join(format!("igris-swap-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let x = d.join("Igris.exe");
        std::fs::write(&x, "one").unwrap();
        swap(&x, b"two").unwrap();
        assert_eq!(std::fs::read(&x).unwrap(), b"two");
        assert_eq!(std::fs::read(beside(&x, ".old")).unwrap(), b"one");
        swap(&x, b"three").unwrap();
        assert_eq!(std::fs::read(beside(&x, ".old")).unwrap(), b"two");
        assert!(!beside(&x, ".new").exists());
        assert!(swap(&d.join("none").join("Igris.exe"), b"x").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
