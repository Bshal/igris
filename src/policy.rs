// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which background pages keep running. Pure, so the rules can be tested exhaustively.
#[derive(Clone, Debug)]
pub struct P {
    pub id: i64,
    pub visible: bool,
    pub protected: bool,
    pub busy: bool,
    pub hidden: u64,
    pub probe: Probe,
    pub suspended: bool,
    pub mb: usize,
    pub returns: usize,
}
/// Result of asking a page "would closing you lose anything?"
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Probe {
    None,
    Running,
    Safe,
    Keep,
    /// Used a moment ago but holding nothing now (a chat after sending). Left alone, and asked again later.
    Recent,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Probe(i64),
    Suspend(i64),
    Close(i64),
}
#[derive(Clone, Copy)]
pub struct Limits {
    pub budget: usize,
    pub grace: u64,
    pub suspend: u64,
    pub close: u64,
    /// How long a heavy page may sit hidden.
    pub nap: u64,
    /// The PC is short of memory.
    pub tight: bool,
}

/// Seconds a hidden page keeps running. The more memory it holds, the sooner it sleeps; pages the person keeps coming back to
/// get longer, and everything gets less while the PC is short of memory.
pub fn patience(p: &P, l: Limits) -> u64 {
    let base = match p.mb {
        150.. => l.nap,
        60..=149 => l.nap * 3,
        _ => l.close,
    };
    let t = (base * (1 + p.returns.min(4) as u64)).min(l.close);
    if l.tight {
        (t / 4).max(l.grace)
    } else {
        t
    }
}

pub fn plan(pages: &[P], l: Limits) -> Vec<Act> {
    let mut out = vec![];
    let mut over = pages.len().saturating_sub(l.budget);
    let mut hidden: Vec<&P> = pages.iter().filter(|p| !p.visible).collect();
    hidden.sort_by_key(|p| std::cmp::Reverse(p.hidden * 1000 / patience(p, l).max(1))); // most overdue first: weight and time together
    for p in hidden {
        let want_close =
            !p.protected && p.probe != Probe::Keep && ((over > 0 && p.hidden >= l.grace) || p.hidden >= patience(p, l));
        let want_suspend = !p.suspended && !p.busy && p.hidden >= l.suspend;
        match p.probe {
            Probe::None if want_close || want_suspend => {
                out.push(Act::Probe(p.id));
                over = over.saturating_sub(want_close as usize);
            }
            Probe::Running => over = over.saturating_sub(!p.protected as usize),
            Probe::Safe if want_close => {
                out.push(Act::Close(p.id));
                over = over.saturating_sub(1);
            }
            Probe::Safe | Probe::Keep if want_suspend => out.push(Act::Suspend(p.id)),
            _ => {}
        }
    }
    out
}

/// How much less memory is in use than if the resting pages ran too, in percent.
pub fn saving(used: usize, rested: usize) -> usize {
    if used == 0 {
        0
    } else {
        rested * 100 / (used + rested)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const L: Limits = Limits { budget: 4, grace: 10, suspend: 60, close: 600, nap: 60, tight: false };
    fn p(id: i64, hidden: u64, probe: Probe) -> P {
        P {
            id,
            visible: hidden == 0,
            protected: false,
            busy: false,
            hidden,
            probe,
            suspended: false,
            mb: 20,
            returns: 0,
        }
    }
    #[test]
    fn saving_is_never_invented() {
        assert_eq!(saving(640, 2200), 77);
        assert_eq!(saving(640, 0), 0);
        assert_eq!(saving(0, 500), 0);
        assert_eq!(saving(500, 500), 50);
    }
    #[test]
    fn closes_oldest_over_budget() {
        let v = vec![
            p(1, 0, Probe::None),
            p(2, 20, Probe::Safe),
            p(3, 50, Probe::Safe),
            p(4, 40, Probe::Safe),
            p(5, 30, Probe::Safe),
        ];
        assert_eq!(plan(&v, L), vec![Act::Close(3)]);
    }
    #[test]
    fn never_closes_visible_protected_or_unsafe() {
        // every combination, extreme age, budget 1
        for vis in [false, true] {
            for prot in [false, true] {
                for probe in [Probe::None, Probe::Running, Probe::Safe, Probe::Keep, Probe::Recent] {
                    for susp in [false, true] {
                        let x = P {
                            id: 1,
                            visible: vis,
                            protected: prot,
                            busy: false,
                            hidden: 99999,
                            probe,
                            suspended: susp,
                            mb: 900,
                            returns: 0,
                        };
                        let acts = plan(&[x, p(2, 0, Probe::None)], Limits { budget: 1, ..L });
                        assert_eq!(acts.contains(&Act::Close(1)), !vis && !prot && probe == Probe::Safe);
                    }
                }
            }
        }
    }
    #[test]
    fn heavy_pages_sleep_sooner() {
        let w = |mb, returns, tight| patience(&P { mb, returns, ..p(1, 1, Probe::Safe) }, Limits { tight, ..L });
        assert_eq!((w(400, 0, false), w(100, 0, false), w(20, 0, false)), (60, 180, 600));
        assert_eq!((w(400, 2, false), w(400, 99, false), w(100, 99, false)), (180, 300, 600)); // used often: longer, never past the limit
        assert_eq!((w(400, 0, true), w(20, 0, true), w(400, 4, true)), (15, 150, 75));
        for mb in [0, 60, 150, 5000] {
            for n in 0..9 {
                for t in [false, true] {
                    assert!((L.grace..=L.close).contains(&w(mb, n, t)));
                }
            }
        }
        let mut v = vec![p(1, 0, Probe::None), p(2, 61, Probe::Safe), p(3, 61, Probe::Safe)];
        v[1].mb = 300;
        assert_eq!(plan(&v, L)[0], Act::Close(2));
        assert!(!plan(&v, L).contains(&Act::Close(3)));
        let mut v = vec![p(1, 0, Probe::None), p(2, 40, Probe::Safe), p(3, 30, Probe::Safe)];
        v[2].mb = 300;
        assert_eq!(plan(&v, Limits { budget: 2, ..L }), vec![Act::Close(3)]); // one too many: the heavy one goes, not the oldest
    }
    #[test]
    fn recently_used_page_is_left_alone() {
        assert!(plan(&[p(1, 700, Probe::Recent)], L).is_empty());
    }
    #[test]
    fn asks_before_closing() {
        assert_eq!(plan(&[p(1, 700, Probe::None)], L), vec![Act::Probe(1)]);
    }
    #[test]
    fn under_budget_keeps_warm() {
        assert!(plan(&[p(1, 0, Probe::None), p(2, 30, Probe::Safe)], L).is_empty());
    }
    #[test]
    fn suspends_kept_pages_but_not_busy() {
        assert_eq!(plan(&[p(1, 700, Probe::Keep)], L), vec![Act::Suspend(1)]);
        let mut b = p(1, 700, Probe::Keep);
        b.busy = true;
        assert!(plan(&[b], L).is_empty());
    }
}
