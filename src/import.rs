// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Bring bookmarks and history over from Chrome. Reads copies only; Chrome's files are never written, and
//! nothing encrypted (passwords, cookies, cards) is touched.
use crate::safeurl::SafeUrl;
use rusqlite::{params, Connection, OpenFlags};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Report {
    pub bookmarks: usize,
    pub history: usize,
    pub notes: Vec<String>,
}

pub fn chrome_root() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Google/Chrome/User Data")).filter(|p| p.is_dir())
}

/// Profile folders with their display names.
pub fn profiles(root: &Path) -> Vec<(PathBuf, String)> {
    let names: Value = std::fs::read(root.join("Local State"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null);
    let mut v: Vec<_> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n == "Default" || n.starts_with("Profile "))
                && (p.join("Bookmarks").is_file() || p.join("History").is_file())
        })
        .map(|p| {
            let k = p.file_name().unwrap().to_string_lossy().to_string();
            let n = names["profile"]["info_cache"][&k]["name"].as_str().unwrap_or(&k).to_string();
            (p, n)
        })
        .collect();
    v.sort();
    v
}

fn walk(n: &Value, parent: &str, out: &mut Vec<(String, String, String, Option<String>)>) {
    let title = n["name"].as_str().unwrap_or("").to_string();
    let guid = n["guid"]
        .as_str()
        .filter(|g| !g.is_empty())
        .map(String::from)
        .unwrap_or_else(|| format!("{parent}/{title}/{}", n["url"].as_str().unwrap_or("")));
    match n["type"].as_str() {
        Some("url") => out.push((guid, parent.into(), title, n["url"].as_str().map(String::from))),
        Some("folder") => {
            out.push((guid.clone(), parent.into(), title, None));
            for c in n["children"].as_array().into_iter().flatten() {
                walk(c, &guid, out);
            }
        }
        _ => {}
    }
}

fn write_marks(db: &mut Connection, rows: &[(String, String, String, Option<String>)]) -> rusqlite::Result<usize> {
    let tx = db.transaction()?;
    let mut n = 0;
    {
        let mut s = tx
            .prepare("INSERT INTO bookmark(guid,parent,pos,title,url) VALUES(?1,?2,?3,?4,?5) ON CONFLICT DO NOTHING")?;
        for (i, (g, p, t, u)) in rows.iter().enumerate() {
            // Script bookmarks and other schemes are kept as inert text, never as an address.
            let safe = u
                .as_ref()
                .map(|u| SafeUrl::parse(u).map(|s| s.as_str().to_string()).unwrap_or_else(|| format!("inert:{u}")));
            n += s.execute(params![g, p, i as i64, t, safe])? * u.is_some() as usize;
        }
    }
    tx.commit()?;
    Ok(n)
}

pub fn bookmarks(db: &mut Connection, profile: &Path) -> Result<usize, String> {
    let read = || -> Option<Value> { serde_json::from_slice(&std::fs::read(profile.join("Bookmarks")).ok()?).ok() };
    let v = read().or_else(|| { std::thread::sleep(std::time::Duration::from_millis(300)); read() }).ok_or("Chrome's bookmarks couldn't be read. In Chrome, open Bookmark manager, choose Export bookmarks, then use Import bookmarks file here.")?;
    let mut rows = vec![];
    for k in ["bookmark_bar", "other", "synced"] {
        let r = &v["roots"][k];
        if r["children"].as_array().is_some_and(|c| !c.is_empty()) {
            walk(r, "", &mut rows);
        }
    }
    write_marks(db, &rows).map_err(|e| e.to_string())
}

/// Bookmarks exported as an HTML file by any browser.
pub fn bookmarks_html(db: &mut Connection, text: &str) -> Result<usize, String> {
    let un = |s: &str| {
        s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
    };
    let (mut rows, mut stack, mut pending) = (vec![], vec![String::new()], None::<String>);
    let mut it = text.split('<');
    it.next();
    for seg in it {
        let Some((tag, body)) = seg.split_once('>') else { continue };
        let low = tag.to_ascii_lowercase();
        let parent = stack.last().cloned().unwrap_or_default();
        if low.starts_with("h3") {
            let g = format!("{parent}/{}", un(body));
            rows.push((g.clone(), parent, un(body), None));
            pending = Some(g);
        } else if low.starts_with("dl") {
            stack.push(pending.take().unwrap_or(parent));
        } else if low.starts_with("/dl") {
            stack.pop();
        } else if low.starts_with("a ") {
            if let Some(i) = low.find("href=\"") {
                let h = un(tag[i + 6..].split('"').next().unwrap_or(""));
                rows.push((format!("{parent}/{h}"), parent, un(body), Some(h)));
            }
        }
    }
    if rows.is_empty() {
        return Err("No bookmarks were found in that file.".into());
    }
    write_marks(db, &rows).map_err(|e| e.to_string())
}

pub fn history(db: &mut Connection, profile: &Path, tmp: &Path) -> Result<usize, String> {
    let src = profile.join("History");
    let _ = std::fs::create_dir_all(tmp);
    let copy = tmp.join("chrome-history.tmp");
    let quiet = || {
        ["History-journal", "History-wal"]
            .iter()
            .all(|n| std::fs::metadata(profile.join(n)).map(|m| m.len() == 0).unwrap_or(true))
    };
    let r = (|| {
        // Chrome may be writing. Accept a copy only if two reads agree, no transaction is open, and SQLite says it is sound.
        for attempt in 0..5 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
            if !quiet() {
                continue;
            }
            let (Ok(a), Ok(b)) = (std::fs::read(&src), std::fs::read(&src)) else { continue };
            if a != b || !quiet() {
                continue;
            }
            drop(b);
            std::fs::write(&copy, &a).map_err(|e| e.to_string())?;
            drop(a);
            let c = Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
            if c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0)).is_ok_and(|s| s == "ok") {
                return copy_history(db, &c).map_err(|e| e.to_string());
            }
        }
        Err("Chrome is busy with its history. Close Chrome, then import again.".to_string())
    })();
    let _ = std::fs::remove_file(&copy);
    r
}
fn copy_history(db: &mut Connection, c: &Connection) -> rusqlite::Result<usize> {
    // In small steps, so the window's own saves never wait long.
    let mut n = 0;
    let mut tx = db.transaction()?;
    {
        let mut s = c.prepare("SELECT url,title,visit_count,typed_count,last_visit_time FROM urls WHERE hidden=0")?;
        const PUT: &str = "INSERT INTO page(url,title,c_visits,c_typed,c_last) VALUES(?1,?2,?3,?4,?5) ON CONFLICT DO UPDATE SET c_visits=?3,c_typed=?4,c_last=?5,title=CASE WHEN title='' THEN ?2 ELSE title END";
        let mut rows = s.query([])?;
        while let Some(r) = rows.next()? {
            let u: String = r.get(0)?;
            if u.len() > 2048 {
                continue;
            }
            let Some(u) = SafeUrl::parse(&u) else { continue };
            tx.prepare_cached(PUT)?.execute(params![
                u.as_str(),
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                (r.get::<_, i64>(4)? / 1_000_000 - 11_644_473_600).max(0)
            ])?;
            n += 1;
            if n % 1000 == 0 {
                tx.commit()?;
                std::thread::sleep(std::time::Duration::from_millis(3));
                tx = db.transaction()?;
            }
        }
    }
    tx.commit()?;
    Ok(n)
}

pub fn run(dbfile: &Path, profile: &Path, tmp: &Path) -> Report {
    let mut r = Report::default();
    let mut db = match crate::store::Store::open(dbfile) {
        Ok(s) => s.db,
        Err(e) => {
            r.notes.push(e.to_string());
            return r;
        }
    };
    match bookmarks(&mut db, profile) {
        Ok(n) => r.bookmarks = n,
        Err(e) => r.notes.push(e),
    }
    match history(&mut db, profile, tmp) {
        Ok(n) => r.history = n,
        Err(e) => r.notes.push(e),
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fake(n: &str) -> (PathBuf, PathBuf) {
        let d = std::env::temp_dir().join(format!("igris-imp-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("Default");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("Bookmarks"), r#"{"roots":{"bookmark_bar":{"type":"folder","name":"Bookmarks bar","guid":"bar","children":[{"type":"url","name":"A","guid":"g1","url":"https://a.com/"},{"type":"folder","name":"F","guid":"g2","children":[{"type":"url","name":"Evil","guid":"g3","url":"javascript:alert(1)"}]}]},"other":{"type":"folder","name":"Other","guid":"o","children":[]},"synced":{"type":"folder","name":"M","guid":"m","children":[]}}}"#).unwrap();
        let c = Connection::open(p.join("History")).unwrap();
        c.execute_batch("CREATE TABLE urls(id INTEGER PRIMARY KEY,url LONGVARCHAR,title LONGVARCHAR,visit_count INTEGER,typed_count INTEGER,last_visit_time INTEGER,hidden INTEGER);
          INSERT INTO urls VALUES(1,'https://a.com/','A',7,2,13400000000000000,0),(2,'file:///c:/secret.txt','S',1,0,13400000000000000,0),(3,'https://hid.com/','H',1,0,13400000000000000,1);").unwrap();
        (d, p)
    }
    #[test]
    fn imports_twice_identically_and_leaves_chrome_alone() {
        let (d, p) = fake("a");
        let before = (std::fs::read(p.join("History")).unwrap(), std::fs::read(p.join("Bookmarks")).unwrap());
        let dbf = d.join("igris.db");
        let r = run(&dbf, &p, &d.join("t"));
        assert_eq!((r.bookmarks, r.history, r.notes.len()), (2, 1, 0), "{r:?}");
        let dump = || {
            let s = crate::store::Store::open(&dbf).unwrap();
            let h: Vec<(String, i64, i64)> =
                s.db.prepare("SELECT url,c_visits,c_last FROM page")
                    .unwrap()
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .unwrap()
                    .map(|x| x.unwrap())
                    .collect();
            (s.bookmarks(), h)
        };
        let one = dump();
        run(&dbf, &p, &d.join("t"));
        assert_eq!(one, dump());
        assert_eq!(one.1, vec![("https://a.com/".to_string(), 7, 13400000000 - 11644473600)]);
        assert_eq!(before, (std::fs::read(p.join("History")).unwrap(), std::fs::read(p.join("Bookmarks")).unwrap()));
        assert_eq!(std::fs::read_dir(d.join("t")).unwrap().count(), 0, "temp copy left behind");
        assert_eq!(std::fs::read_dir(&p).unwrap().count(), 2);
        assert!(one
            .0
            .iter()
            .all(|m| m.url.as_deref().is_none_or(|u| SafeUrl::parse(u).is_some() || u.starts_with("inert:"))));
    }
    #[test]
    fn deleted_bookmark_stays_deleted() {
        let (d, p) = fake("b");
        let f = d.join("e.db");
        run(&f, &p, &d.join("t"));
        let s = crate::store::Store::open(&f).unwrap();
        s.delete_bookmark("g1");
        drop(s);
        run(&f, &p, &d.join("t"));
        assert!(crate::store::Store::open(&f).unwrap().bookmarks().iter().all(|m| m.guid != "g1"));
    }
    #[test]
    fn works_while_chrome_holds_its_lock() {
        let (d, p) = fake("c");
        let c = Connection::open(p.join("History")).unwrap();
        c.execute_batch("PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT; SELECT * FROM urls;").unwrap();
        let r = run(&d.join("e.db"), &p, &d.join("t"));
        assert_eq!(r.history, 1, "{r:?}");
    }
    #[test]
    fn refuses_mid_transaction() {
        let (d, p) = fake("d");
        std::fs::write(p.join("History-journal"), b"busy").unwrap();
        let r = run(&d.join("e.db"), &p, &d.join("t"));
        assert_eq!(r.history, 0);
        assert!(r.notes[0].contains("Close Chrome"));
    }
    #[test]
    fn html_file() {
        let d = fake("e").0;
        let mut s = crate::store::Store::open(&d.join("e.db")).unwrap();
        let n = bookmarks_html(&mut s.db, r#"<DL><p><DT><H3 ADD_DATE="1">Work</H3><DL><p><DT><A HREF="https://x.com/?a=1&amp;b=2">X &amp; Y</A></DL><p><DT><A HREF="javascript:1">j</A></DL>"#).unwrap();
        assert_eq!(n, 2);
        let b = s.bookmarks();
        assert_eq!(b[1].title, "X & Y");
        assert_eq!(b[1].parent, b[0].guid);
        assert_eq!(b[2].parent, "");
        assert_eq!(b[2].url.as_deref(), Some("inert:javascript:1"));
    }
}
