// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! One SQLite file: history, bookmarks, open pages, settings, icons.
use crate::safeurl::SafeUrl;
use rusqlite::{params, Connection, OptionalExtension, Result};
use std::path::Path;

/// Where the pages are kept. Folders from when the browser was called Ebb keep their old file name.
pub fn file(dir: &std::path::Path) -> std::path::PathBuf {
    let old = dir.join("ebb.db");
    if old.exists() {
        old
    } else {
        dir.join("igris.db")
    }
}
pub struct Store {
    pub db: Connection,
    saved: Option<Vec<Saved>>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub id: i64,
    pub url: Option<SafeUrl>,
    pub title: String,
    pub pinned: bool,
    pub keep: bool,
    pub active: bool,
    pub last: i64,
    pub scroll: (f64, f64),
    pub back: Vec<String>,
    pub fwd: Vec<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub guid: String,
    pub parent: String,
    pub title: String,
    pub url: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub url: String,
    pub title: String,
    pub bookmarked: bool,
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

const SCHEMA: &str = "
PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA cache_size=-2000; PRAGMA secure_delete=ON; PRAGMA busy_timeout=3000;
CREATE TABLE IF NOT EXISTS page(url TEXT PRIMARY KEY, title TEXT NOT NULL DEFAULT '', visits INT NOT NULL DEFAULT 0, typed INT NOT NULL DEFAULT 0, last INT NOT NULL DEFAULT 0,
  c_visits INT NOT NULL DEFAULT 0, c_typed INT NOT NULL DEFAULT 0, c_last INT NOT NULL DEFAULT 0) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS bookmark(guid TEXT PRIMARY KEY, parent TEXT NOT NULL, pos INT NOT NULL, title TEXT NOT NULL, url TEXT, deleted INT NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS open_page(id INTEGER PRIMARY KEY, pos INT, url TEXT, title TEXT, pinned INT, keep INT, active INT, last INT, sx REAL, sy REAL, back TEXT, fwd TEXT);
CREATE TABLE IF NOT EXISTS setting(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS icon(host TEXT PRIMARY KEY, png BLOB NOT NULL);";

fn like(w: &str) -> String {
    format!("%{}%", w.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

impl Store {
    pub fn open(p: &Path) -> Result<Store> {
        let db = Connection::open(p)?;
        db.execute_batch(SCHEMA)?;
        Ok(Store { db, saved: None })
    }
    /// A file that can't be read is set aside, never deleted, and Igris starts with a new one. The second value is where the old one went.
    pub fn open_or_start_over(p: &Path) -> Result<(Store, Option<std::path::PathBuf>)> {
        let sound = |s: &Store| {
            s.db.query_row("SELECT count(*) FROM open_page", [], |r| r.get::<_, i64>(0))
                .and_then(|_| s.db.query_row("SELECT count(*) FROM setting", [], |r| r.get::<_, i64>(0)))
        };
        let e = match Store::open(p).and_then(|s| sound(&s).map(|_| s)) {
            Ok(s) => return Ok((s, None)),
            Err(e) => e,
        };
        if !matches!(
            e.sqlite_error_code(),
            Some(rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt)
        ) {
            return Err(e);
        }
        let aside = p.with_extension(format!("damaged-{}.db", now()));
        if std::fs::rename(p, &aside).is_err() {
            return Err(e);
        }
        for x in ["-wal", "-shm"] {
            let f = |q: &Path| {
                let mut o = q.as_os_str().to_owned();
                o.push(x);
                std::path::PathBuf::from(o)
            };
            let _ = std::fs::rename(f(p), f(&aside));
        }
        Ok((Store::open(p)?, Some(aside)))
    }
    pub fn get(&self, k: &str) -> Option<String> {
        self.db.query_row("SELECT value FROM setting WHERE key=?1", [k], |r| r.get(0)).optional().ok().flatten()
    }
    pub fn set(&self, k: &str, v: &str) {
        let _ = self.db.execute("INSERT INTO setting VALUES(?1,?2) ON CONFLICT DO UPDATE SET value=?2", [k, v]);
    }

    pub fn visit(&self, u: &SafeUrl, title: &str, typed: bool) {
        let _ = self.db.execute("INSERT INTO page(url,title,visits,typed,last) VALUES(?1,?2,1,?3,?4)
            ON CONFLICT DO UPDATE SET title=CASE WHEN ?2='' THEN title ELSE ?2 END, visits=visits+1, typed=typed+?3, last=?4", params![u.as_str(), title, typed as i64, now()]);
    }
    pub fn retitle(&self, u: &SafeUrl, title: &str) {
        let _ = self.db.execute("UPDATE page SET title=?2 WHERE url=?1 AND title<>?2", [u.as_str(), title]);
    }

    /// Page ids only grow, so they are the order too. Only pages that changed are written.
    pub fn save_session(&mut self, pages: &[Saved]) -> Result<()> {
        let old = self.saved.take();
        if old.as_deref() == Some(pages) {
            self.saved = old;
            return Ok(());
        }
        let tx = self.db.transaction()?;
        match &old {
            None => {
                tx.execute("DELETE FROM open_page", [])?;
            }
            Some(o) => {
                for p in o.iter().filter(|p| !pages.iter().any(|q| q.id == p.id)) {
                    tx.prepare_cached("DELETE FROM open_page WHERE id=?1")?.execute([p.id])?;
                }
            }
        }
        {
            let was: std::collections::HashMap<i64, &Saved> = old.iter().flatten().map(|p| (p.id, p)).collect();
            let mut s =
                tx.prepare_cached("INSERT OR REPLACE INTO open_page VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)")?;
            for p in pages.iter().filter(|p| was.get(&p.id) != Some(p)) {
                s.execute(params![
                    p.id,
                    p.id,
                    p.url.as_ref().map(|u| u.as_str()),
                    p.title,
                    p.pinned,
                    p.keep,
                    p.active,
                    p.last,
                    p.scroll.0,
                    p.scroll.1,
                    serde_json::to_string(&p.back).unwrap_or_default(),
                    serde_json::to_string(&p.fwd).unwrap_or_default()
                ])?;
            }
        }
        tx.commit()?;
        self.saved = Some(pages.to_vec());
        Ok(())
    }
    pub fn load_session(&self) -> Result<Vec<Saved>> {
        let list = |s: String| -> Vec<String> {
            serde_json::from_str::<Vec<String>>(&s)
                .unwrap_or_default()
                .into_iter()
                .filter(|u| SafeUrl::parse(u).is_some())
                .collect()
        };
        let mut s = self
            .db
            .prepare("SELECT id,url,title,pinned,keep,active,last,sx,sy,back,fwd FROM open_page ORDER BY pos")?;
        // One damaged row costs that row at most, never the list.
        let mut rows = s.query([])?;
        let mut v = vec![];
        while let Some(r) = rows.next()? {
            let Ok(id) = r.get(0) else { continue };
            let t = |i| r.get::<_, String>(i).unwrap_or_default();
            let b = |i| r.get::<_, bool>(i).unwrap_or(false);
            let n = |i| r.get::<_, f64>(i).unwrap_or(0.0);
            v.push(Saved {
                id,
                url: SafeUrl::parse(&t(1)),
                title: t(2),
                pinned: b(3),
                keep: b(4),
                active: b(5),
                last: r.get(6).unwrap_or(0),
                scroll: (n(7), n(8)),
                back: list(t(9)),
                fwd: list(t(10)),
            });
        }
        Ok(v)
    }

    pub fn bookmarks(&self) -> Vec<Mark> {
        let f = || -> Result<Vec<Mark>> {
            self.db
                .prepare("SELECT guid,parent,title,url FROM bookmark WHERE deleted=0 ORDER BY pos")?
                .query_map([], |r| Ok(Mark { guid: r.get(0)?, parent: r.get(1)?, title: r.get(2)?, url: r.get(3)? }))?
                .collect()
        };
        f().unwrap_or_default()
    }
    pub fn delete_bookmark(&self, guid: &str) {
        let _ = self.db.execute("UPDATE bookmark SET deleted=1 WHERE guid=?1", [guid]);
    }

    /// Address-box suggestions: every word must match; ranked by use, freshness and where it matched.
    pub fn suggest(&self, q: &str, limit: usize) -> Vec<Hit> {
        let words: Vec<String> = q.split_whitespace().take(5).map(|w| w.to_lowercase()).collect();
        if words.is_empty() {
            return self.recent(limit);
        }
        let cond: Vec<String> =
            (1..=words.len()).map(|i| format!("(url LIKE ?{i} ESCAPE '\\' OR title LIKE ?{i} ESCAPE '\\')")).collect();
        let cond = cond.join(" AND ");
        let likes: Vec<String> = words.iter().map(|w| like(w)).collect();
        let mut hits: std::collections::HashMap<String, (f64, Hit)> = Default::default();
        let t = now() as f64;
        let score = |url: &str, title: &str, visits: f64, typed: f64, last: f64, b: bool| {
            let w = &words[0];
            let h = url.split('/').nth(2).unwrap_or("").trim_start_matches("www.");
            let m = if h.starts_with(w.trim_start_matches("www.")) {
                4.0
            } else if title.to_lowercase().split_whitespace().any(|x| x.starts_with(w.as_str())) {
                2.0
            } else {
                1.0
            };
            let age = ((t - last) / 86400.0).max(0.0);
            let root = if url.matches('/').count() <= 3 { 0.5 } else { 0.0 };
            m * (1.0 + b as i32 as f64 + root + (1.0 + visits + 3.0 * typed).ln() * 2f64.powf(-age / 30.0))
        };
        let mut run = || -> Result<()> {
            let mut s = self.db.prepare_cached(&format!(
                "SELECT url,title,visits+c_visits,typed+c_typed,max(last,c_last) FROM page WHERE {cond}
                ORDER BY max(last,c_last) + 1728000*min(visits+c_visits+3*(typed+c_typed),60) DESC LIMIT 200"
            ))?;
            let mut rows = s.query(rusqlite::params_from_iter(likes.iter()))?;
            while let Some(r) = rows.next()? {
                let (u, ti): (String, String) = (r.get(0)?, r.get(1)?);
                let sc = score(
                    &u,
                    &ti,
                    r.get::<_, i64>(2)? as f64,
                    r.get::<_, i64>(3)? as f64,
                    r.get::<_, i64>(4)? as f64,
                    false,
                );
                hits.insert(u.clone(), (sc, Hit { url: u, title: ti, bookmarked: false }));
            }
            let mut s = self.db.prepare_cached(&format!(
                "SELECT url,title FROM bookmark WHERE deleted=0 AND url IS NOT NULL AND {cond}"
            ))?;
            let mut rows = s.query(rusqlite::params_from_iter(likes.iter()))?;
            while let Some(r) = rows.next()? {
                let (u, ti): (String, String) = (r.get(0)?, r.get(1)?);
                if SafeUrl::parse(&u).is_none() {
                    continue;
                }
                let extra = score(&u, &ti, 0.0, 0.0, 0.0, true);
                let e = hits.entry(u.clone()).or_insert((0.0, Hit { url: u, title: ti, bookmarked: true }));
                e.0 += extra;
                e.1.bookmarked = true;
            }
            Ok(())
        };
        let _ = run();
        let mut v: Vec<_> = hits.into_values().collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.url.len().cmp(&b.1.url.len())));
        v.into_iter().take(limit).map(|x| x.1).collect()
    }
    pub fn recent(&self, limit: usize) -> Vec<Hit> {
        let f = || -> Result<Vec<Hit>> {
            self.db
                .prepare_cached("SELECT url,title FROM page ORDER BY max(last,c_last) DESC LIMIT ?1")?
                .query_map([limit as i64], |r| Ok(Hit { url: r.get(0)?, title: r.get(1)?, bookmarked: false }))?
                .collect()
        };
        f().unwrap_or_default()
    }
    pub fn clear_history(&self) -> Result<()> {
        self.db.execute_batch("DELETE FROM page; DELETE FROM icon; PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")
    }
    pub fn icon(&self, h: &str) -> Option<Vec<u8>> {
        self.db.query_row("SELECT png FROM icon WHERE host=?1", [h], |r| r.get(0)).optional().ok().flatten()
    }
    pub fn set_icon(&self, h: &str, png: &[u8]) {
        if !h.is_empty() && png.len() < 65536 {
            let _ = self.db.execute(
                "INSERT INTO icon VALUES(?1,?2) ON CONFLICT DO UPDATE SET png=?2 WHERE png<>?2",
                params![h, png],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn tmp(n: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("igris-test-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn session_roundtrip_drops_hostile() {
        let d = tmp("sess");
        let mut s = Store::open(&d.join("a.db")).unwrap();
        let p = Saved {
            id: 3,
            url: SafeUrl::parse("https://a.com/x"),
            title: "A".into(),
            pinned: true,
            scroll: (0.0, 812.5),
            back: vec!["https://b.com/".into()],
            last: 5,
            ..Default::default()
        };
        s.save_session(&[p.clone()]).unwrap();
        assert_eq!(s.load_session().unwrap(), vec![p]);
        s.db.execute(
            "UPDATE open_page SET url='javascript:alert(1)', back='[\"file:///c:/x\",\"https://ok.com/\"]'",
            [],
        )
        .unwrap();
        let v = s.load_session().unwrap();
        assert!(v[0].url.is_none());
        assert_eq!(v[0].back, vec!["https://ok.com/"]);
    }
    #[test]
    fn damage_never_costs_the_other_pages() {
        let d = tmp("dmg");
        let f = d.join("igris.db");
        let p = |id: i64| Saved {
            id,
            url: SafeUrl::parse(&format!("https://s{id}.com/")),
            title: "T".into(),
            ..Default::default()
        };
        let mut s = Store::open(&f).unwrap();
        s.save_session(&[p(1), p(2), p(3)]).unwrap();
        s.db.execute("UPDATE open_page SET title=NULL, sx='junk', back=x'00ff' WHERE id=1", []).unwrap();
        assert_eq!(s.load_session().unwrap().len(), 3);
        drop(s);
        std::fs::write(&f, b"this is not a database, it is a power cut").unwrap();
        let _ = std::fs::remove_file(d.join("igris.db-wal"));
        let (s, aside) = Store::open_or_start_over(&f).unwrap();
        assert!(s.load_session().unwrap().is_empty());
        assert!(std::fs::read(aside.unwrap()).unwrap().starts_with(b"this is not"));
    }
    #[test]
    fn only_changes_are_written() {
        let d = tmp("diff");
        let mut s = Store::open(&d.join("a.db")).unwrap();
        let mut v: Vec<Saved> = (1..=500)
            .map(|id| Saved { id, url: SafeUrl::parse(&format!("https://s{id}.com/")), ..Default::default() })
            .collect();
        s.save_session(&v).unwrap();
        let n = |s: &Store| s.db.query_row("SELECT total_changes()", [], |r| r.get::<_, i64>(0)).unwrap();
        let a = n(&s);
        s.save_session(&v).unwrap();
        assert_eq!(n(&s), a);
        v[7].title = "new".into();
        v.remove(100);
        s.save_session(&v).unwrap();
        assert!(n(&s) - a <= 3, "{}", n(&s) - a);
        assert_eq!(s.load_session().unwrap(), v);
    }
    #[test]
    fn suggestions_rank_and_escape() {
        let d = tmp("sug");
        let s = Store::open(&d.join("a.db")).unwrap();
        for _ in 0..5 {
            s.visit(&SafeUrl::parse("https://github.com/").unwrap(), "GitHub", true);
        }
        s.visit(&SafeUrl::parse("https://news.com/github-story").unwrap(), "A story", false);
        assert_eq!(s.suggest("git", 5)[0].url, "https://github.com/");
        assert_eq!(s.suggest("git story", 5).len(), 1);
        assert!(s.suggest("%", 5).is_empty());
        assert!(s.suggest("' OR 1=1 --", 5).is_empty());
    }
    #[test]
    fn suggestions_are_fast_at_50k() {
        let d = tmp("big");
        let mut s = Store::open(&d.join("a.db")).unwrap();
        let tx = s.db.transaction().unwrap();
        for i in 0..50_000 {
            tx.execute(
                "INSERT INTO page(url,title,visits,last) VALUES(?1,?2,1,?3)",
                params![
                    format!("https://site{}.example.com/articles/{i}/some-long-path", i % 900),
                    format!("Article number {i} about things"),
                    now() - i
                ],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        let mut worst = 0u128;
        for q in ["s", "si", "site12", "article 4999", "zzz"] {
            let t = std::time::Instant::now();
            s.suggest(q, 8);
            let e = t.elapsed().as_millis();
            println!("{q:?}: {e} ms");
            worst = worst.max(e);
        }
        println!("worst {worst} ms");
        assert!(worst < 60, "suggestions too slow: {worst} ms");
    }
}
