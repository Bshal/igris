// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The only way an address reaches the engine. A SafeUrl can only be http(s),
//! so imported or restored `javascript:`, `data:`, `file:` addresses can never run.
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SafeUrl(String);

impl SafeUrl {
    pub fn parse(s: &str) -> Option<SafeUrl> {
        let mut u = Url::parse(s.trim()).ok()?;
        if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none_or(|h| h.is_empty()) {
            return None;
        }
        let _ = u.set_username("");
        let _ = u.set_password(None);
        Some(SafeUrl(u.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Addresses that only hand out pop-up ads. No one means to visit them, so windows and automatic jumps to them are dropped.
const POP_ADS: [&str; 26] = [
    "popads.net",
    "popcash.net",
    "onclickads.net",
    "onclicka.com",
    "onclckds.com",
    "exosrv.com",
    "exdynsrv.com",
    "magsrv.com",
    "realsrv.com",
    "tsyndicate.com",
    "highperformanceformat.com",
    "highperformancedformats.com",
    "effectivegatecpm.com",
    "effectiveratecpm.com",
    "profitableratecpm.com",
    "highcpmgate.com",
    "propu.sh",
    "pushance.com",
    "adexchangeclear.com",
    "clickaine.com",
    "adsrv.org",
    "poweredby.jads.co",
    "ads.trafficjunky.net",
    "syndication.exoclick.com",
    "main.exoclick.com",
    "c.adsco.re",
];
pub fn pop_ad(u: &str) -> bool {
    let h = host(u);
    POP_ADS.iter().any(|d| h == *d || h.strip_suffix(d).is_some_and(|p| p.ends_with('.')))
}
/// The real name behind a site's address. Providers that block a site answer with the name of their own block page.
pub fn provider_block(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("restricted.") || n.contains(".rpz.") || n.ends_with(".airtelspam.com")
}
pub fn host(u: &str) -> String {
    Url::parse(u).ok().and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string())).unwrap_or_default()
}
pub fn origin(u: &str) -> String {
    Url::parse(u).map(|u| u.origin().ascii_serialization()).unwrap_or_default()
}

/// A link meant for another app (mail, a meeting, a sign-in helper) that may be offered to the person. Never the engine's own pages, local files, or handlers known for abuse.
pub fn other_app(u: &str) -> bool {
    const NO: [&str; 38] = [
        "http",
        "https",
        "file",
        "data",
        "javascript",
        "vbscript",
        "about",
        "blob",
        "filesystem",
        "view-source",
        "edge",
        "chrome",
        "chrome-extension",
        "extension",
        "devtools",
        "res",
        "jar",
        "mk",
        "mhtml",
        "ms-its",
        "its",
        "shell",
        "hcp",
        "ldap",
        "telnet",
        "ms-msdt",
        "search-ms",
        "search",
        "ms-officecmd",
        "ms-appinstaller",
        "ms-cxh",
        "ms-cxh-full",
        "ms-excel",
        "ms-word",
        "ms-powerpoint",
        "ms-settings",
        "ms-gamebar",
        "local",
    ];
    u.split_once(':').is_some_and(|(s, r)| {
        let s = s.trim().to_ascii_lowercase();
        !r.is_empty()
            && s.len() > 1
            && s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
            && !NO.contains(&s.as_str())
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Danger {
    None,
    /// Can run code when opened.
    Program,
    /// Runs code while its name says it is a document or picture.
    Disguised,
}
pub fn danger(name: &str) -> Danger {
    const RUNS: [&str; 57] = [
        "exe",
        "scr",
        "com",
        "pif",
        "bat",
        "cmd",
        "ps1",
        "psm1",
        "ps1xml",
        "vbs",
        "vbe",
        "vb",
        "js",
        "jse",
        "ws",
        "wsf",
        "wsc",
        "wsh",
        "sct",
        "hta",
        "msi",
        "msp",
        "mst",
        "msix",
        "msixbundle",
        "appx",
        "appxbundle",
        "appinstaller",
        "application",
        "gadget",
        "cpl",
        "dll",
        "ocx",
        "sys",
        "drv",
        "jar",
        "jnlp",
        "lnk",
        "url",
        "scf",
        "library-ms",
        "search-ms",
        "settingcontent-ms",
        "reg",
        "inf",
        "iso",
        "img",
        "vhd",
        "vhdx",
        "chm",
        "hlp",
        "xll",
        "ppam",
        "diagcab",
        "rdp",
        "py",
        "pyw",
    ];
    const LOOKS: [&str; 27] = [
        "pdf", "doc", "docx", "xls", "xlsx", "csv", "ppt", "pptx", "txt", "rtf", "odt", "jpg", "jpeg", "png", "gif",
        "webp", "bmp", "heic", "mp3", "wav", "m4a", "mp4", "mkv", "avi", "mov", "epub", "html",
    ];
    let n: String = name.trim_end_matches(['.', ' ']).to_lowercase();
    let mut p = n.rsplit('.');
    let ext = p.next().unwrap_or("");
    if !n.contains('.') || !RUNS.contains(&ext) {
        return Danger::None;
    }
    // "invoice.pdf      .exe" and "photo_jpg.scr" too
    let before = p.next().unwrap_or("").trim_end();
    if LOOKS.contains(&before)
        || p.next().is_some() && LOOKS.iter().any(|l| before.ends_with(&format!("_{l}")))
        || name.contains(['\u{202E}', '\u{202D}', '\u{2066}', '\u{2067}'])
        || n.contains("    ")
    {
        Danger::Disguised
    } else {
        Danger::Program
    }
}

/// What to show in the address box: https is the silent default, anything else stays visible.
pub fn display(u: &str) -> String {
    match u.strip_prefix("https://") {
        Some(r) => r.strip_suffix('/').filter(|r| !r.contains('/')).unwrap_or(r).to_string(),
        None => u.to_string(),
    }
}

/// Plain http to anywhere but this computer or the local network.
pub fn insecure(u: &str) -> bool {
    let Ok(u) = Url::parse(u) else { return false };
    if u.scheme() != "http" {
        return false;
    }
    match u.host() {
        Some(url::Host::Ipv4(a)) => !(a.is_loopback() || a.is_private() || a.is_link_local()),
        Some(url::Host::Ipv6(a)) => {
            !a.is_loopback() && a.segments()[0] & 0xfe00 != 0xfc00 && a.segments()[0] & 0xffc0 != 0xfe80
        }
        Some(url::Host::Domain(d)) => {
            let d = d.trim_end_matches('.');
            d.contains('.') && !d.ends_with(".localhost") && !d.ends_with(".local") && !d.ends_with(".home.arpa")
        }
        None => false,
    }
}
/// The unencrypted form of an address typed without `https://`, offered only if the secure one can't be reached.
pub fn plain(u: &SafeUrl) -> Option<SafeUrl> {
    let mut x = Url::parse(u.as_str()).ok()?;
    if x.scheme() != "https" || x.port().is_some() {
        return None;
    }
    x.set_scheme("http").ok()?;
    SafeUrl::parse(x.as_str())
}
pub fn secure(u: &str) -> Option<SafeUrl> {
    let mut u = Url::parse(u).ok()?;
    if u.port() == Some(80) {
        let _ = u.set_port(None);
    }
    u.set_scheme("https").ok()?;
    SafeUrl::parse(u.as_str())
}

pub const ENGINES: [(&str, &str); 2] =
    [("DuckDuckGo", "https://duckduckgo.com/?q="), ("Google", "https://www.google.com/search?q=")];

/// Turn typed text into an address, or a search when it is not one.
pub fn from_input(text: &str, engine: usize) -> Option<SafeUrl> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let low = t.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") {
        if let Some(u) = SafeUrl::parse(t) {
            return Some(u);
        }
    }
    if !t.contains(char::is_whitespace) && !t.contains('@') {
        let hostport = t.split(['/', '?', '#']).next().unwrap_or("");
        let (h, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (hostport, None),
        };
        let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok());
        let is_ip = h.parse::<std::net::Ipv4Addr>().is_ok();
        let local = h.eq_ignore_ascii_case("localhost") || is_ip;
        let tld_ok = h.rsplit_once('.').is_some_and(|(a, tld)| {
            !a.is_empty() && tld.chars().count() >= 2 && !tld.chars().any(|c| c.is_ascii_digit())
        });
        let tld_ok = tld_ok || h.rsplit('.').next().is_some_and(|l| l.starts_with("xn--")) && h.contains('.');
        if port_ok && (local || tld_ok) {
            if let Some(u) = SafeUrl::parse(&format!("{}://{t}", if local { "http" } else { "https" })) {
                return Some(u);
            }
        }
    }
    let q: String = url::form_urlencoded::byte_serialize(t.as_bytes()).collect();
    SafeUrl::parse(&format!("{}{q}", ENGINES[engine.min(1)].1))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pop_ads_and_blocks() {
        assert!(
            pop_ad("https://popads.net/x")
                && pop_ad("https://a.magsrv.com/")
                && !pop_ad("https://notpopads.net/")
                && !pop_ad("https://accounts.google.com/")
        );
        assert!(provider_block("restricted.rpz.airtelspam.com") && !provider_block("example.com"));
    }
    #[test]
    fn dangerous_downloads() {
        for n in [
            "setup.exe",
            "Setup.EXE",
            "x.msi",
            "a.hta",
            "run.ps1",
            "a.lnk",
            "disk.iso",
            "tool.jar",
            "jquery.min.js",
            "setup.exe. ",
            "v1.2.exe",
        ] {
            assert_eq!(danger(n), Danger::Program, "{n}");
        }
        for n in [
            "invoice.pdf.exe",
            "invoice.PDF.js",
            "photo.jpg.scr",
            "report.docx   .exe",
            "a\u{202E}gpj.scr",
            "song.mp3.lnk",
            "x                              .exe",
        ] {
            assert_eq!(danger(n), Danger::Disguised, "{n}");
        }
        for n in ["report.pdf", "photo.jpg", "a.zip", "movie.mp4", "exe", "notes.exe.txt", "README", "", "data.json"] {
            assert_eq!(danger(n), Danger::None, "{n}");
        }
    }
    #[test]
    fn other_apps() {
        for u in ["mailto:a@b.c", "zoommtg://zoom.us/join", "tel:+1", "msteams:/l/x", "vscode://file"] {
            assert!(other_app(u), "{u}");
        }
        for u in [
            "file:///c:/x",
            "FILE:x",
            "javascript:1",
            "data:,x",
            "edge://settings",
            "ms-msdt:/id",
            "search-ms:q",
            "C:\\x",
            "c:/x",
            "",
            "mailto:",
            "https://a.com",
            "a b:c",
            " file:x",
        ] {
            assert!(!other_app(u), "{u}");
        }
    }
    #[test]
    fn plain_only_for_default_port() {
        let p = |u: &str| plain(&SafeUrl::parse(u).unwrap()).map(|u| u.as_str().to_string());
        assert_eq!(p("https://a.com/x").as_deref(), Some("http://a.com/x"));
        assert_eq!(p("https://a.com:8443/"), None);
        assert_eq!(p("http://a.com/"), None);
    }
    #[test]
    fn hostile_never_parse() {
        for s in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            " javascript:alert(1)",
            "java\nscript:alert(1)",
            "data:text/html,<script>1</script>",
            "file:///C:/Windows/win.ini",
            "edge://settings",
            "chrome://settings",
            "chrome-extension://abc/x",
            "ms-msdt:/id",
            "search-ms:query=x",
            "about:blank",
            "blob:https://a.com/1",
            "view-source:https://a.com",
            "vbscript:x",
            "http://",
            "",
            "\\\\server\\share",
        ] {
            assert!(SafeUrl::parse(s).is_none(), "{s}");
            if let Some(u) = from_input(s, 0) {
                assert!(u.as_str().starts_with("https://duckduckgo.com/?q="), "{s} -> {}", u.as_str());
            }
        }
    }
    #[test]
    fn typed() {
        let f = |s: &str| from_input(s, 0).unwrap().as_str().to_string();
        assert_eq!(f("example.com"), "https://example.com/");
        assert_eq!(f("example.com/a b"), "https://duckduckgo.com/?q=example.com%2Fa+b");
        assert_eq!(f("localhost:3000/x"), "http://localhost:3000/x");
        assert_eq!(f("192.168.1.1"), "http://192.168.1.1/");
        assert_eq!(f("http://example.com"), "http://example.com/");
        assert_eq!(f("what is rust"), "https://duckduckgo.com/?q=what+is+rust");
        assert_eq!(f("3.14"), "https://duckduckgo.com/?q=3.14");
        assert_eq!(f("me@example.com"), "https://duckduckgo.com/?q=me%40example.com");
    }
    #[test]
    fn insecure_rules() {
        for u in ["http://example.com/", "http://8.8.8.8/", "http://localhost.evil.com/", "http://172.32.0.1/"] {
            assert!(insecure(u), "{u}");
        }
        for u in [
            "https://example.com/",
            "http://localhost:3000/",
            "http://127.0.0.1/",
            "http://192.168.1.1/",
            "http://router/",
            "http://nas.local/",
            "http://[::1]/",
        ] {
            assert!(!insecure(u), "{u}");
        }
        assert_eq!(secure("http://a.com:80/x?y=1").unwrap().as_str(), "https://a.com/x?y=1");
    }
    #[test]
    fn strips_credentials() {
        assert_eq!(SafeUrl::parse("https://bob:pw@example.com/x").unwrap().as_str(), "https://example.com/x");
    }
    #[test]
    fn lookalike_host_is_punycode() {
        assert!(SafeUrl::parse("https://аpple.com").unwrap().as_str().contains("xn--"));
    }
    #[test]
    fn shows_insecure_scheme() {
        assert_eq!(display("http://a.com/"), "http://a.com/");
        assert_eq!(display("https://a.com/"), "a.com");
        assert_eq!(display("https://a.com/b/"), "a.com/b/");
    }
}
