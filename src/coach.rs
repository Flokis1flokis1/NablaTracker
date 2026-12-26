//! Analyses: most played, musical taste, weak points and what to play next.
//!
//! The save only keeps bests. So nothing here pretends to know the score of a bad attempt: the
//! comparisons use the best of each chart at the time of the play.

use crate::game::{Chart, Game, Song};
use crate::store::{ChartKey, Derived, Event, Kind, Play, local};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

const DAY: i64 = 86_400_000;
pub const AXES: usize = 6;

fn chart_of<'a>(g: &'a Game, k: ChartKey) -> Option<(&'a Song, &'a Chart)> {
    let s = g.song(k.0)?;
    Some((s, s.chart(k.1)?))
}

// ---------------------------------------------------------------- most played

pub struct Most {
    pub mid: u32,
    pub plays: u32,
    pub days: u32,
    pub last: i64,
    /// Most played chart of the song.
    pub key: ChartKey,
}

/// Songs by number of known plays in [from, to).
pub fn most_played(d: &Derived, from: i64, to: i64) -> Vec<Most> {
    let mut by: HashMap<u32, HashMap<u8, Vec<i64>>> = HashMap::new();
    let mut add = |e: &Event, t: i64| {
        if (from..to).contains(&t) {
            by.entry(e.mid).or_default().entry(e.ty).or_default().push(t);
        }
    };
    for p in &d.plays {
        add(&p.ev, p.ev.t);
        if p.kind == Kind::Unknown {
            add(&p.ev, p.ev.created);
        }
    }
    let mut out: Vec<Most> = by
        .into_iter()
        .map(|(mid, charts)| {
            let all: Vec<i64> = charts.values().flatten().copied().collect();
            let top = charts.iter().max_by_key(|(ty, v)| (v.len(), v.iter().max().copied(), **ty));
            Most {
                mid,
                plays: all.len() as u32,
                days: all.iter().map(|t| local(*t).date_naive()).collect::<HashSet<_>>().len() as u32,
                last: all.iter().max().copied().unwrap_or(0),
                key: (mid, top.map_or(0, |t| *t.0)),
            }
        })
        .collect();
    out.sort_by_key(|m| Reverse((m.plays, m.days, m.last, m.mid)));
    out
}

// ---------------------------------------------------------------- recommendations by taste

#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    /// Another song by an artist the player often plays (name, songs of theirs already played).
    Artist(String, u32),
    /// Same chart author.
    Effector(String),
    /// Chart similar to one they play a lot.
    Like(ChartKey),
    /// Strong characteristic (axis, value, % of the charts of that level it beats).
    Axis(usize, u16, u8),
    Level,
}

#[derive(Clone, Debug)]
pub struct Rec {
    pub key: ChartKey,
    pub reason: Reason,
}

/// Splits "A feat. B" and "A vs B" to recognize the artist in collaborations.
fn artists(s: &str) -> Vec<String> {
    let mut v = vec![s.trim().to_owned()];
    let mut rest = s.to_owned();
    for sep in [" feat.", " feat ", " vs. ", " vs ", " VS ", " × ", "×", " & ", "&", " + ", " / ", "/", ", ", "、", "(", ")"] {
        rest = rest.replace(sep, "\u{1}");
    }
    v.extend(rest.split('\u{1}').map(|p| p.trim().to_owned()).filter(|p| p.chars().count() > 1));
    v.sort();
    v.dedup();
    v
}

pub struct Taste {
    /// Artists and how many songs of each were already played.
    pub artists: Vec<(String, u32)>,
    /// Level range where the player spends most of their time (×10).
    pub levels: (u16, u16),
    pub recs: Vec<Rec>,
}

fn distance(a: &Chart, b: &Chart) -> f32 {
    let r: f32 = a.radar.iter().zip(&b.radar).map(|(x, y)| (*x as f32 - *y as f32).powi(2)).sum();
    (r / AXES as f32).sqrt() / 40.0 + (a.level as f32 - b.level as f32).abs() / 10.0
}

pub fn taste(g: &Game, d: &Derived, now: i64) -> Taste {
    // Weight of each play: recent ones say more about today's taste.
    let weight = |t: i64| 0.15 + (-((now - t).max(0) as f32) / (45.0 * DAY as f32)).exp();
    let mut charts: HashMap<ChartKey, f32> = HashMap::new();
    for p in &d.plays {
        *charts.entry(p.ev.key()).or_default() += weight(p.ev.t);
    }
    let mut levels: Vec<(u16, f32)> = vec![];
    let (mut art, mut art_songs): (HashMap<String, f32>, HashMap<String, HashSet<u32>>) = Default::default();
    let mut eff: HashMap<&str, f32> = HashMap::new();
    let mut fav: Vec<(ChartKey, f32)> = vec![];
    for (k, w) in &charts {
        let Some((s, c)) = chart_of(g, *k) else { continue };
        // Only what they can finish, or insist on playing, counts as taste.
        levels.push((c.level, *w));
        for a in artists(&s.artist) {
            *art.entry(a.clone()).or_default() += w;
            art_songs.entry(a).or_default().insert(s.id);
        }
        *eff.entry(c.effector.as_str()).or_default() += w;
        fav.push((*k, *w));
    }
    let total: f32 = levels.iter().map(|l| l.1).sum();
    levels.sort_by_key(|l| l.0);
    let at = |q: f32| {
        let mut acc = 0.0;
        levels.iter().find(|l| {
            acc += l.1;
            acc >= total * q
        })
    };
    let range = (at(0.35).map_or(10, |l| l.0), at(0.9).map_or(100, |l| l.0));
    fav.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    fav.truncate(60);
    let fav: Vec<(ChartKey, &Chart)> = fav.iter().filter_map(|f| Some((f.0, chart_of(g, f.0)?.1))).collect();

    // An artist only counts as a favorite with at least two songs played.
    let songs_of = |a: &str| art_songs.get(a).map_or(0, |s| s.len() as u32);
    let best_art = art.iter().filter(|a| songs_of(a.0) > 1).map(|a| *a.1).fold(1.0, f32::max);
    let best_eff = eff.values().copied().fold(1.0, f32::max);
    let known: HashSet<u32> = d.best.keys().map(|k| k.0).collect();

    let mut cand: Vec<(f32, Rec, String)> = vec![];
    for s in g.songs.iter().filter(|s| !known.contains(&s.id)) {
        let from_artist = artists(&s.artist)
            .into_iter()
            .filter(|a| songs_of(a) > 1)
            .map(|a| (art.get(&a).copied().unwrap_or(0.0), a))
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
        for c in s.charts.iter().filter(|c| (range.0..=range.1).contains(&c.level)) {
            let near = fav.iter().map(|(k, f)| (distance(c, f), *k)).min_by(|a, b| a.0.total_cmp(&b.0));
            let a = from_artist.as_ref().map_or(0.0, |a| (a.0 / best_art).sqrt());
            let e = eff.get(c.effector.as_str()).map_or(0.0, |e| (e / best_eff).sqrt());
            let l = near.map_or(0.0, |n| 1.0 / (1.0 + n.0));
            let score = a * 1.1 + e * 0.5 + l;
            let reason = match (&from_artist, near) {
                (Some(x), _) if a * 1.1 >= l * 0.8 => Reason::Artist(x.1.clone(), songs_of(&x.1)),
                (_, Some(n)) if n.0 < 0.5 => Reason::Like(n.1),
                _ if e > 0.35 => Reason::Effector(c.effector.clone()),
                (_, Some(n)) => Reason::Like(n.1),
                _ => Reason::Level,
            };
            cand.push((score, Rec { key: (s.id, c.slot), reason }, s.artist.clone()));
        }
    }
    cand.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.key.cmp(&b.1.key)));
    // Variety: one difficulty per song and at most two songs per artist.
    let (mut songs, mut per): (HashSet<u32>, HashMap<String, u32>) = Default::default();
    let mut recs = vec![];
    for (_, r, artist) in cand {
        let n = per.entry(artist).or_default();
        if *n < 2 && songs.insert(r.key.0) {
            *n += 1;
            recs.push(r);
        }
    }
    let mut artists: Vec<(String, f32)> = art.into_iter().filter(|a| songs_of(&a.0) > 1).collect();
    artists.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let artists = artists.into_iter().take(5).map(|a| (a.0.clone(), songs_of(&a.0))).collect();
    Taste { artists, levels: range, recs }
}

// ---------------------------------------------------------------- weak points

/// Distribution of each characteristic per half-level range.
struct Field(HashMap<(u16, usize), Vec<u16>>);

impl Field {
    fn new(g: &Game) -> Self {
        let mut m: HashMap<(u16, usize), Vec<u16>> = HashMap::new();
        for c in g.songs.iter().flat_map(|s| &s.charts) {
            for a in 0..AXES {
                m.entry((c.level / 5, a)).or_default().push(c.radar[a]);
            }
        }
        m.values_mut().for_each(|v| v.sort_unstable());
        Self(m)
    }

    /// Fraction of the charts in the same range with a lower value than this one.
    fn above(&self, c: &Chart, a: usize) -> f32 {
        let Some(v) = self.0.get(&(c.level / 5, a)) else { return 0.0 };
        v.partition_point(|x| *x < c.radar[a]) as f32 / v.len() as f32
    }

    /// The minimum of 5 exists because in HAND-TRIP and TRICKY almost every chart has zero.
    fn strong(&self, c: &Chart, a: usize) -> bool {
        c.radar[a] >= 5 && self.above(c, a) >= 0.75
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Axis {
    pub axis: usize,
    /// Charts played, in the training zone, in which this characteristic is strong.
    pub charts: u32,
    /// What percentage of them were cleared, and what would be normal for the player at those levels.
    pub clear: f32,
    pub usual: f32,
    /// -50 (worse than all of your charts of that level) to +50.
    pub rank: f32,
}

impl Axis {
    /// The higher, the more of a weak point this is.
    pub fn weakness(&self) -> f32 {
        (self.usual - self.clear) * 0.6 - self.rank
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    VolforceGain,
    Plays,
    Days,
    Records,
    NewClears,
    NewUc,
    NewS,
    /// Performance on charts that are strong in this axis.
    Axis(usize),
    /// % of charts cleared at the level.
    Level(u8),
}

#[derive(Clone, Copy, Debug)]
pub struct Change {
    pub what: What,
    pub now: f32,
    pub before: f32,
}

#[derive(Clone, Debug)]
pub enum Focus {
    Axis(Axis),
    /// Moving up a level: (mastered level, % cleared in it, % cleared in the next one).
    Level(u8, f32, f32),
}

pub struct Near {
    pub key: ChartKey,
    pub gain: u32,
    pub goal: Goal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// Points missing for the grade.
    Grade(u8, u32),
    /// Medal: 2 clear, 5 Ultimate Chain, 6 Perfect.
    Clear(u8),
}

pub struct Report {
    /// Actual end of the comparison: for a week in progress, only up to now.
    pub partial: bool,
    pub better: Vec<Change>,
    pub worse: Vec<Change>,
    /// Plays of the week that went up the most.
    pub best: Vec<Play>,
    /// Charts repeated in the week without beating the best: (chart, attempts).
    pub stuck: Vec<(ChartKey, u32)>,
    pub zone: u8,
    pub axes: Vec<Axis>,
    /// Average accuracy (0–10) in buttons, holds and VOL on the cleared charts of the zone.
    pub rates: Option<[f32; 3]>,
    pub focus: Vec<(Focus, Vec<Rec>)>,
    pub near: Vec<Near>,
}

fn level(c: &Chart) -> u8 {
    (c.level / 10) as u8
}

fn share(v: impl Iterator<Item = bool>) -> Option<(f32, u32)> {
    let (mut yes, mut n) = (0, 0);
    v.for_each(|b| {
        n += 1;
        yes += b as u32;
    });
    (n > 0).then(|| (yes as f32 * 100.0 / n as f32, n))
}

fn mean(v: &[f32]) -> f32 {
    v.iter().sum::<f32>() / v.len().max(1) as f32
}

/// Compares each result only with the player's own results on charts of a similar level (±0.5).
struct Own(Vec<(u16, u32)>);

impl Own {
    /// -50 to +50: position of the score among those of the same level.
    fn rank(&self, lv: u16, score: u32) -> f32 {
        let a = self.0.partition_point(|x| x.0 + 5 < lv);
        let b = self.0.partition_point(|x| x.0 <= lv + 5);
        let v = &self.0[a..b];
        let below = v.iter().filter(|x| x.1 < score).count() as f32;
        let same = v.iter().filter(|x| x.1 == score).count() as f32;
        (below + same / 2.0) * 100.0 / v.len().max(1) as f32 - 50.0
    }
}

/// VOLFORCE of the chart in thousandths. Matches every value saved by the game.
pub fn volforce(level: u16, score: u32, grade: u8, clear: u8) -> u32 {
    const GRADE: [u64; 11] = [0, 80, 82, 85, 88, 91, 94, 97, 100, 102, 105];
    const CLEAR: [u64; 7] = [0, 50, 100, 102, 104, 106, 110];
    let g = GRADE[(grade as usize).min(10)];
    let c = CLEAR[(clear as usize).min(6)];
    (level as u64 * score as u64 * g * c * 2 / 100_000_000_000) as u32
}

/// Minimum score of each grade.
const GRADE_AT: [u32; 11] =
    [0, 0, 6_500_000, 7_500_000, 8_700_000, 9_000_000, 9_300_000, 9_500_000, 9_700_000, 9_800_000, 9_900_000];

/// Next step that raises VOLFORCE the most with the least effort on each chart already played.
fn near(g: &Game, d: &Derived) -> Vec<Near> {
    let mut top: Vec<u32> = d.best.values().map(|e| e.vf).collect();
    top.sort_unstable_by_key(|v| Reverse(*v));
    let floor = top.get(49).copied().unwrap_or(0);
    let mut out: Vec<(f32, Near)> = vec![];
    for e in d.best.values() {
        let Some((_, c)) = chart_of(g, e.key()) else { continue };
        let old = e.vf.max(floor);
        let mut steps: Vec<(f32, u32, Goal)> = vec![];
        if (2..10).contains(&e.grade) && e.clear > 1 {
            let (next, at) = (e.grade + 1, GRADE_AT[e.grade as usize + 1]);
            let gap = at.saturating_sub(e.score);
            steps.push((gap as f32 / 40_000.0, volforce(c.level, at, next, e.clear), Goal::Grade(next, gap)));
        }
        let miss = (10_000_000 - e.score.min(10_000_000)) as f32;
        match e.clear {
            1 if e.score > 8_500_000 => steps.push((2.0 + miss / 700_000.0, volforce(c.level, e.score, e.grade, 2), Goal::Clear(2))),
            2..=4 if e.score > 9_700_000 => steps.push((0.5 + miss / 60_000.0, volforce(c.level, e.score, e.grade, 5), Goal::Clear(5))),
            5 if e.score > 9_950_000 => steps.push((1.0 + miss / 8_000.0, volforce(c.level, 10_000_000, 10, 6), Goal::Clear(6))),
            _ => {}
        }
        let best = steps
            .into_iter()
            .filter(|s| s.1 > old)
            .map(|(effort, v, goal)| ((v - old) as f32 / (0.6 + effort), Near { key: e.key(), gain: v - old, goal }))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        out.extend(best);
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.key.cmp(&b.1.key)));
    out.into_iter().take(6).map(|o| o.1).collect()
}

/// Highest level with at least 8 charts played in which they clear half or more.
fn zone(played: &[(&Chart, &Event)]) -> u8 {
    let ok = |l: u8| share(played.iter().filter(|p| level(p.0) == l).map(|p| p.1.clear > 1)).is_some_and(|s| s.1 >= 8 && s.0 >= 50.0);
    (1..=20).rev().find(|l| ok(*l)).or_else(|| played.iter().filter(|p| p.1.clear > 1).map(|p| level(p.0)).max()).unwrap_or(1)
}

/// `from..to` is the week; `now` cuts the one still in progress.
pub fn report(g: &Game, d: &Derived, from: i64, to: i64, now: i64) -> Report {
    let field = Field::new(g);
    let played: Vec<(&Chart, &Event)> = d.best.values().filter_map(|e| Some((chart_of(g, e.key())?.1, e))).collect();
    let mut own: Vec<(u16, u32)> = played.iter().map(|p| (p.0.level, p.1.score)).collect();
    own.sort_unstable();
    let own = Own(own);
    let zone = zone(&played);

    // Axes, looking only at the levels around the training zone.
    let clear_at: HashMap<u8, f32> = (1..=20)
        .filter_map(|l| Some((l, share(played.iter().filter(|p| level(p.0) == l).map(|p| p.1.clear > 1))?.0)))
        .collect();
    let around: Vec<&(&Chart, &Event)> = played.iter().filter(|p| level(p.0).abs_diff(zone) <= 1).collect();
    let axes: Vec<Axis> = (0..AXES)
        .map(|a| {
            let v: Vec<_> = around.iter().filter(|p| field.strong(p.0, a)).collect();
            let of = |f: &dyn Fn(&(&Chart, &Event)) -> f32| mean(&v.iter().map(|p| f(p)).collect::<Vec<_>>());
            Axis {
                axis: a,
                charts: v.len() as u32,
                clear: of(&|p| if p.1.clear > 1 { 100.0 } else { 0.0 }),
                usual: of(&|p| clear_at[&level(p.0)]),
                rank: of(&|p| own.rank(p.0.level, p.1.score)),
            }
        })
        .collect();
    let rates: Vec<[u8; 3]> =
        around.iter().filter(|p| p.1.clear > 1).filter_map(|p| d.rates.get(&p.1.key()).copied()).collect();
    let rates = (rates.len() >= 5).then(|| [0, 1, 2].map(|i| mean(&rates.iter().map(|r| r[i] as f32).collect::<Vec<_>>())));

    // Week against the previous one; if it is not over yet, against the same part of the previous one.
    let partial = (from..to).contains(&now);
    let end = if partial { now } else { to };
    let (pf, pt) = (from - 7 * DAY, from - 7 * DAY + (end - from));
    let (s, o) = (d.stats(from, end), d.stats(pf, pt));
    let count = |a: i64, b: i64, f: fn(&Play) -> bool| d.between(a, b).iter().filter(|p| f(p)).count() as f32;
    let mut changes = vec![
        (What::VolforceGain, s.vf_gain() as f32, o.vf_gain() as f32),
        (What::Plays, s.plays as f32, o.plays as f32),
        (What::Days, s.days as f32, o.days as f32),
        (What::NewClears, count(from, end, |p| p.kind != Kind::Unknown && p.reached_clear(2)), count(pf, pt, |p| p.kind != Kind::Unknown && p.reached_clear(2))),
        (What::NewUc, count(from, end, |p| p.kind != Kind::Unknown && p.reached_clear(5)), count(pf, pt, |p| p.kind != Kind::Unknown && p.reached_clear(5))),
        (What::NewS, count(from, end, |p| p.kind != Kind::Unknown && p.reached_grade(10)), count(pf, pt, |p| p.kind != Kind::Unknown && p.reached_grade(10))),
    ];
    // Before tracking began there is no way to know which plays were new bests.
    if pf >= d.since {
        changes.push((What::Records, s.improved as f32, o.improved as f32));
    }
    // Performance of the week against the four before it, with a minimum of plays on both sides.
    let look = |a: i64, b: i64| -> Vec<(&Chart, Event)> {
        d.between(a, b).iter().filter_map(|p| Some((chart_of(g, p.ev.key())?.1, p.ev))).collect()
    };
    let (week, past) = (look(from, end), look(from - 28 * DAY, from));
    for a in 0..AXES {
        let of = |v: &[(&Chart, Event)]| -> Vec<f32> {
            v.iter().filter(|p| field.strong(p.0, a)).map(|p| own.rank(p.0.level, p.1.score)).collect()
        };
        let (x, y) = (of(&week), of(&past));
        if x.len() >= 3 && y.len() >= 3 && (mean(&x) - mean(&y)).abs() >= 4.0 {
            changes.push((What::Axis(a), mean(&x), mean(&y)));
        }
    }
    for l in 1..=20u8 {
        let of = |v: &[(&Chart, Event)]| share(v.iter().filter(|p| level(p.0) == l).map(|p| p.1.clear > 1));
        if let (Some(x), Some(y)) = (of(&week), of(&past))
            && x.1 >= 3
            && y.1 >= 3
            && (x.0 - y.0).abs() >= 8.0
        {
            changes.push((What::Level(l), x.0, y.0));
        }
    }
    let changes = changes.into_iter().map(|(what, now, before)| Change { what, now, before });
    let (better, worse): (Vec<Change>, Vec<Change>) =
        changes.filter(|c| c.now != c.before).partition(|c| c.now > c.before);

    let plays = d.between(from, to);
    let mut best: Vec<Play> = plays.iter().filter(|p| p.kind == Kind::Improved).copied().collect();
    best.sort_by_key(|p| Reverse((p.score_gain(), p.ev.t)));
    best.truncate(4);
    let mut tries: HashMap<ChartKey, (u32, bool)> = HashMap::new();
    for p in plays {
        let e = tries.entry(p.ev.key()).or_default();
        e.0 += (p.kind == Kind::Replay) as u32;
        e.1 |= matches!(p.kind, Kind::Improved | Kind::First);
    }
    let mut stuck: Vec<(ChartKey, u32)> = tries.into_iter().filter(|t| t.1.0 >= 2 && !t.1.1).map(|t| (t.0, t.1.0)).collect();
    stuck.sort_by_key(|s| (Reverse(s.1), s.0));
    stuck.truncate(4);

    // What to train: the two weakest axes and the next level.
    let mut weak: Vec<Axis> = axes.iter().copied().filter(|a| a.charts >= 5 && a.weakness() > 1.5).collect();
    weak.sort_by(|a, b| b.weakness().total_cmp(&a.weakness()));
    let mut used: HashSet<u32> = HashSet::new();
    let mut focus = vec![];
    for a in weak.into_iter().take(2) {
        let recs = drills(g, d, &field, zone, Some(a.axis), &mut used);
        focus.push((Focus::Axis(a), recs));
    }
    let rate = |l: u8| clear_at.get(&l).copied().unwrap_or(0.0);
    if zone < 20 && rate(zone + 1) < 70.0 {
        let recs = drills(g, d, &field, zone, None, &mut used);
        focus.push((Focus::Level(zone, rate(zone), rate(zone + 1)), recs));
    }
    focus.retain(|f| !f.1.is_empty());

    Report { partial, better, worse, best, stuck, zone, axes, rates, focus, near: near(g, d) }
}

/// Charts to train an axis (`Some`) or to enter the next level (`None`).
fn drills(g: &Game, d: &Derived, field: &Field, zone: u8, axis: Option<usize>, used: &mut HashSet<u32>) -> Vec<Rec> {
    let z = zone as u16 * 10;
    let range = if axis.is_some() { z - 5..=z + 9 } else { z + 10..=z + 14 };
    let mut v: Vec<(f32, Rec)> = vec![];
    for s in g.songs.iter().filter(|s| !used.contains(&s.id)) {
        for c in s.charts.iter().filter(|c| range.contains(&c.level)) {
            // Without radar data there is no telling what the chart trains.
            if c.radar.iter().all(|v| *v == 0) {
                continue;
            }
            // Whoever already has an Ultimate Chain has nothing left to train there. The best target is one
            // that was close to a clear; a very low score means it is still far away.
            let state = match d.best.get(&(s.id, c.slot)) {
                Some(e) if e.clear >= 5 => continue,
                Some(e) if e.clear == 1 => e.score as f32 / 10_000_000.0 - 0.3,
                Some(_) => 0.25,
                None => 0.3,
            };
            let above: Vec<f32> = (0..AXES).map(|a| field.above(c, a)).collect();
            let (score, reason) = match axis {
                Some(a) => {
                    if !field.strong(c, a) {
                        continue;
                    }
                    // A chart that is extreme in everything does not isolate the difficulty being trained.
                    let others = above.iter().enumerate().filter(|o| o.0 != a).map(|o| (o.1 - 0.8).max(0.0)).sum::<f32>();
                    let far = c.level.abs_diff(z + 2) as f32 / 25.0;
                    (above[a] * 2.5 + state - others - far, Reason::Axis(a, c.radar[a], (above[a] * 100.0) as u8))
                }
                None => {
                    // Balanced: a little below average in everything, without being an empty chart.
                    let off = above.iter().map(|a| (a - 0.35).abs()).sum::<f32>() / 2.0;
                    (state - off - (c.level - z - 10) as f32 / 12.0, Reason::Level)
                }
            };
            v.push((score, Rec { key: (s.id, c.slot), reason }));
        }
    }
    v.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.key.cmp(&b.1.key)));
    v.into_iter().map(|r| r.1).filter(|r| used.insert(r.key.0)).take(4).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Profile;

    fn ev(mid: u32, t: i64, score: u32, clear: u8, created: i64) -> Event {
        Event { t, mid, ty: 2, score, ex: 0, vf: 100, clear, grade: 5, created }
    }

    /// 70 songs of level 12, one in four strong in TSUMAMI, and 10 of level 13.
    fn game() -> Game {
        let songs: String = (1..=80)
            .map(|i| {
                let (lv, tsu) = if i > 70 { (130, 50) } else { (120, if i % 4 == 0 { 150 + i } else { 40 }) };
                format!(
                    "<music id=\"{i}\"><info><title_name>S{i}</title_name><artist_name>{}</artist_name></info><difficulty><exhaust><difnum>{lv}</difnum><radar><notes>{}</notes><tsumami>{tsu}</tsumami></radar></exhaust></difficulty></music>",
                    if i % 3 == 0 { "Ana feat. Bia" } else { "Outro" },
                    50 + i % 7,
                )
            })
            .collect();
        let d = std::env::temp_dir().join(format!("nabla-coach-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(d.join("data/others")).unwrap();
        std::fs::write(d.join("data/others/music_db.xml"), format!("<mdb>{songs}</mdb>")).unwrap();
        let g = Game::load(&d).unwrap();
        std::fs::remove_dir_all(d).unwrap();
        g
    }

    fn derived() -> Derived {
        let t0 = 100 * DAY;
        let ev = (1..=60).map(|i| {
            let bad = i % 4 == 0;
            ev(i, t0 + i as i64, if bad { 8_000_000 } else { 9_600_000 + i }, if bad { 1 } else { 2 }, t0 + i as i64)
        });
        Derived::build(ev.collect(), Profile::default(), 0)
    }

    #[test]
    fn finds_the_weak_axis_and_suggests_charts_that_train_it() {
        let (g, d) = (game(), derived());
        let r = report(&g, &d, 98 * DAY, 105 * DAY, 200 * DAY);
        assert_eq!(r.zone, 12);
        let (Focus::Axis(a), recs) = &r.focus[0] else { panic!() };
        assert_eq!((a.axis, a.charts, a.clear), (2, 15, 0.0));
        assert!(a.usual > 70.0 && a.rank < -30.0);
        assert!(!recs.is_empty() && recs.iter().all(|r| r.key.0 % 4 == 0 && r.key.0 <= 70));
        assert!(r.focus.iter().any(|f| matches!(f.0, Focus::Level(12, ..)) && f.1.iter().all(|r| r.key.0 > 70)));
        // The same song does not show up in two training sets.
        let all: Vec<u32> = r.focus.iter().flat_map(|f| &f.1).map(|r| r.key.0).collect();
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
    }

    #[test]
    fn repeated_failures_are_stuck_and_better_scores_are_not() {
        let w = 7 * DAY;
        let e = vec![
            ev(1, w, 9_000_000, 2, w),
            ev(2, w + 1, 9_000_000, 2, w + 1),
            ev(1, 2 * w, 9_000_000, 2, w),
            ev(1, 2 * w + 1, 9_000_000, 2, w),
            ev(2, 2 * w + 2, 9_000_000, 2, w + 1),
            ev(2, 2 * w + 3, 9_000_000, 2, w + 1),
            ev(2, 2 * w + 4, 9_400_000, 2, w + 1),
        ];
        let d = Derived::build(e, Profile::default(), 0);
        let r = report(&game(), &d, 2 * w, 3 * w, 9 * w);
        assert_eq!(r.stuck, [((1, 2), 2)]);
        assert_eq!(r.best[0].score_gain(), 400_000);
        assert!(r.better.iter().any(|c| c.what == What::Plays && (c.now, c.before) == (5.0, 2.0)));
        let m = most_played(&d, 0, i64::MAX);
        assert_eq!((m[0].mid, m[0].plays, m[0].key), (2, 4, (2, 2)));
    }

    #[test]
    fn taste_suggests_only_songs_never_played() {
        let (g, d) = (game(), derived());
        let t = taste(&g, &d, 101 * DAY);
        assert!(!t.recs.is_empty() && t.recs.iter().all(|r| r.key.0 > 60));
        assert!(t.artists.iter().any(|a| a.0 == "Ana" && a.1 == 20));
        assert_eq!(artists("A1 feat. B2"), ["A1", "A1 feat. B2", "B2"]);
    }

    #[test]
    fn volforce_formula_matches_the_game() {
        // First case: a value saved by the game.
        assert_eq!(volforce(100, 9_894_847, 9, 5), 213);
        assert_eq!(volforce(100, 10_000_000, 10, 6), 231);
        assert_eq!(volforce(130, 9_900_000, 10, 5), 286);
        assert_eq!(volforce(170, 0, 1, 1), 0);
    }
}
