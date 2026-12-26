//! Score history.
//!
//! Asphyxia keeps only the best result of each chart. Its file, however, is a journal: each play
//! appends a line until the next compaction. On every sync we read those lines and keep in our own
//! history the ones we have not seen yet. Here the Asphyxia database is only read; the only thing
//! ever written to it is the change of look, in `custom.rs`.

use crate::custom::{self, Look};
use crate::i18n::{Lang, t};
use crate::tf;
use chrono::{DateTime, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const SAVE_FILE: &str = "savedata/sdvx@asphyxia.db";
const NABLA: i64 = 7;

pub type ChartKey = (u32, u8);

/// State of a chart's best right after a play.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub t: i64,
    pub mid: u32,
    pub ty: u8,
    pub score: u32,
    pub ex: u32,
    pub vf: u32,
    pub clear: u8,
    pub grade: u8,
    /// When the chart was played for the first time.
    pub created: i64,
}

impl Event {
    pub fn key(&self) -> ChartKey {
        (self.mid, self.ty)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// First time on the chart, with a known score.
    First,
    /// The best improved over the previous one.
    Improved,
    /// Played again without beating the best.
    Replay,
    /// Replayed before tracking began: the previous best is unknown.
    Unknown,
}

#[derive(Clone, Copy, Debug)]
pub struct Play {
    pub ev: Event,
    pub prev: Option<Event>,
    pub kind: Kind,
}

impl Play {
    pub fn score_gain(&self) -> u32 {
        self.prev.map_or(0, |p| self.ev.score.saturating_sub(p.score))
    }
    pub fn reached_clear(&self, c: u8) -> bool {
        self.ev.clear >= c && self.prev.is_none_or(|p| p.clear < c)
    }
    pub fn reached_grade(&self, g: u8) -> bool {
        self.ev.grade >= g && self.prev.is_none_or(|p| p.grade < g)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub refid: String,
    pub name: String,
    pub appeal: u32,
    pub credits: u32,
    pub skill: u8,
    /// Look equipped in the game.
    pub look: Look,
}

#[derive(Default)]
pub struct Save {
    pub profiles: Vec<Profile>,
    pub events: HashMap<String, Vec<Event>>,
    pub rates: HashMap<String, Rates>,
}

/// Accuracy (0–10) in buttons, holds and VOL on the best of each chart.
pub type Rates = HashMap<ChartKey, [u8; 3]>;

/// Reads the Asphyxia journal. Incomplete lines (write in progress) are ignored.
pub fn parse_save(text: &str) -> Save {
    let mut save = Save::default();
    let mut profiles: BTreeMap<String, Profile> = BTreeMap::new();
    let mut kinds: HashMap<(String, u32), u32> = HashMap::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let int = |k: &str| v[k].as_i64().unwrap_or(0);
        let date = |k: &str| v[k]["$$date"].as_i64().unwrap_or(0);
        let Some(refid) = v["__refid"].as_str() else { continue };
        if int("version") != NABLA {
            continue;
        }
        match v["collection"].as_str() {
            Some("music") => {
                let t = date("updatedAt");
                if t == 0 {
                    continue;
                }
                let rates = [int("buttonRate"), int("longRate"), int("volRate")].map(|r| r.clamp(0, 10) as u8);
                let key = (int("mid") as u32, int("type") as u8);
                save.rates.entry(refid.to_owned()).or_default().insert(key, rates);
                save.events.entry(refid.to_owned()).or_default().push(Event {
                    t,
                    mid: int("mid") as u32,
                    ty: int("type") as u8,
                    score: int("score") as u32,
                    ex: int("exscore") as u32,
                    vf: int("volforce") as u32,
                    clear: int("clear") as u8,
                    grade: int("grade") as u8,
                    created: if date("createdAt") > 0 { date("createdAt") } else { t },
                });
            }
            Some("profile") => {
                let p = profiles.entry(refid.to_owned()).or_default();
                p.name = v["name"].as_str().unwrap_or("").to_owned();
                p.appeal = int("appeal") as u32;
                p.credits = int("playCount") as u32;
                custom::read(&v, &mut p.look);
            }
            Some("param") => custom::read(&v, &mut profiles.entry(refid.to_owned()).or_default().look),
            Some("item") => {
                if let Some((crew, kind)) = custom::crew_kind(&v) {
                    kinds.insert((refid.to_owned(), crew), kind);
                }
            }
            Some("skill") => {
                profiles.entry(refid.to_owned()).or_default().skill = int("level").clamp(0, 12) as u8;
            }
            _ => {}
        }
    }
    for (refid, p) in &mut profiles {
        let crew = &mut p.look[custom::CREW];
        *crew += kinds.get(&(refid.clone(), *crew)).unwrap_or(&0) * crate::crew::KIND;
    }
    save.profiles = profiles.into_iter().map(|(refid, p)| Profile { refid, ..p }).collect();
    save
}

/// Everything the interface shows, recomputed from scratch on every sync.
#[derive(Default)]
pub struct Derived {
    pub profile: Profile,
    pub plays: Vec<Play>,
    pub best: HashMap<ChartKey, Event>,
    /// VOLFORCE (in thousandths) after each change.
    pub vf: Vec<(i64, u32)>,
    /// Start of the play-by-play record; before that the history is reconstructed.
    pub since: i64,
    pub rates: Rates,
    pub hours: Hours,
}

/// Play time, in ms.
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Hours {
    pub total: i64,
    /// Part measured with the tracker open; the rest is estimated.
    pub measured: i64,
}

impl Hours {
    /// Adds the measured sessions to an estimate for the rest: plays less than 20 minutes apart
    /// count as a single session, which starts one song before the first result.
    pub fn new(times: &[i64], sessions: &[(i64, i64)]) -> Self {
        const GAP: i64 = 20 * 60_000;
        const SONG: i64 = 150_000;
        let measured = sessions.iter().map(|s| s.1 - s.0).sum();
        let inside = |t: i64| sessions.iter().any(|s| (s.0..=s.1 + 60_000).contains(&t));
        let mut total = measured;
        let mut last: Option<i64> = None;
        for t in times.iter().copied().filter(|t| !inside(*t)) {
            total += last.map(|l| t - l).filter(|d| *d <= GAP).unwrap_or(SONG);
            last = Some(t);
        }
        Self { total, measured }
    }
}

fn top50(best: &HashMap<ChartKey, Event>) -> u32 {
    let mut v: Vec<u32> = best.values().map(|e| e.vf).collect();
    if v.len() > 50 {
        v.select_nth_unstable_by(49, |a, b| b.cmp(a));
        v.truncate(50);
    }
    v.iter().sum()
}

impl Derived {
    pub fn build(mut events: Vec<Event>, profile: Profile, since: i64) -> Self {
        events.sort_by_key(|e| (e.t, e.mid, e.ty));
        let mut d = Derived { profile, since, ..Default::default() };
        let mut last = 0;
        for ev in events {
            let prev = d.best.get(&ev.key()).copied();
            let kind = match prev {
                None if ev.created == ev.t => Kind::First,
                None => Kind::Unknown,
                Some(p) if ev.score > p.score || ev.ex > p.ex || ev.clear > p.clear || ev.vf > p.vf => Kind::Improved,
                Some(_) => Kind::Replay,
            };
            d.best.insert(ev.key(), ev);
            d.plays.push(Play { ev, prev, kind });
            if prev.is_none_or(|p| p.vf != ev.vf) {
                let total = top50(&d.best);
                if total != last {
                    d.vf.push((ev.t, total));
                    last = total;
                }
            }
        }
        d
    }

    pub fn volforce(&self) -> u32 {
        self.vf.last().map_or(0, |v| v.1)
    }

    pub fn volforce_at(&self, t: i64) -> u32 {
        let i = self.vf.partition_point(|v| v.0 < t);
        if i == 0 { 0 } else { self.vf[i - 1].1 }
    }

    pub fn between(&self, from: i64, to: i64) -> &[Play] {
        let a = self.plays.partition_point(|p| p.ev.t < from);
        let b = self.plays.partition_point(|p| p.ev.t < to);
        &self.plays[a..b.max(a)]
    }

    /// Times of every known play in the range. Includes the first play of charts whose initial
    /// result was lost (we know the date, but not the score).
    pub fn activity(&self, from: i64, to: i64) -> Vec<i64> {
        let lost = self.plays.iter().filter(|p| p.kind == Kind::Unknown).map(|p| p.ev.created);
        let mut v: Vec<i64> =
            self.plays.iter().map(|p| p.ev.t).chain(lost).filter(|t| (from..to).contains(t)).collect();
        v.sort_unstable();
        v
    }

    pub fn stats(&self, from: i64, to: i64) -> Stats {
        let plays = self.between(from, to);
        let act = self.activity(from, to);
        let sum: u64 = plays.iter().map(|p| p.ev.score as u64).sum();
        Stats {
            plays: act.len() as u32,
            days: act.iter().map(|t| local(*t).date_naive()).collect::<HashSet<_>>().len() as u32,
            new_charts: self.best.values().filter(|e| (from..to).contains(&e.created)).count() as u32,
            improved: plays.iter().filter(|p| p.kind == Kind::Improved).count() as u32,
            vf_from: self.volforce_at(from),
            vf_to: self.volforce_at(to),
            uc: plays.iter().filter(|p| p.reached_clear(5)).count() as u32,
            puc: plays.iter().filter(|p| p.reached_clear(6)).count() as u32,
            s: plays.iter().filter(|p| p.reached_grade(10)).count() as u32,
            avg_score: if plays.is_empty() { 0 } else { (sum / plays.len() as u64) as u32 },
        }
    }

    pub fn first_time(&self) -> Option<i64> {
        self.best.values().map(|e| e.created).min()
    }

    pub fn last_time(&self) -> Option<i64> {
        self.plays.last().map(|p| p.ev.t)
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Stats {
    pub plays: u32,
    pub days: u32,
    pub new_charts: u32,
    pub improved: u32,
    pub vf_from: u32,
    pub vf_to: u32,
    pub uc: u32,
    pub puc: u32,
    pub s: u32,
    pub avg_score: u32,
}

impl Stats {
    pub fn vf_gain(&self) -> i64 {
        self.vf_to as i64 - self.vf_from as i64
    }
}

pub fn local(ms: i64) -> DateTime<Local> {
    DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&Local)
}

/// Local midnight. If daylight saving time skips midnight, uses the first valid hour.
pub fn day_start(d: NaiveDate) -> i64 {
    (0..4)
        .find_map(|h| Local.from_local_datetime(&d.and_hms_opt(h, 0, 0)?).earliest())
        .map_or(0, |t| t.timestamp_millis())
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub game_dir: PathBuf,
    pub refid: String,
    pub auto_sync: bool,
    /// refid -> start of play-by-play tracking.
    pub since: HashMap<String, i64>,
    pub lang: Lang,
    /// refid -> look changes requested and not yet written to the save.
    pub pending: HashMap<String, custom::Changes>,
    /// Shows on Discord what is being played.
    pub discord: bool,
    #[cfg(windows)]
    pub record: crate::record::Options,
}

impl Default for Config {
    fn default() -> Self {
        Self { game_dir: PathBuf::new(), refid: String::new(), auto_sync: true, since: HashMap::new(), lang: Lang::default(), pending: HashMap::new(), discord: true, #[cfg(windows)] record: Default::default() }
    }
}

pub struct Store {
    dir: PathBuf,
    pub cfg: Config,
    pub profiles: Vec<Profile>,
}

pub struct Synced {
    pub derived: Derived,
    pub added: usize,
    pub first_import: bool,
}

impl Store {
    pub fn open(dir: PathBuf) -> Self {
        let cfg = std::fs::read(dir.join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self { dir, cfg, profiles: vec![] }
    }

    pub fn save_config(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let tmp = self.dir.join("config.json.tmp");
        let body = serde_json::to_vec_pretty(&self.cfg).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, self.dir.join("config.json")).map_err(|e| e.to_string())
    }

    /// One of our files in the data folder.
    #[cfg(windows)]
    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn history_path(&self, refid: &str) -> PathBuf {
        let safe: String = refid.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        self.dir.join(format!("history-{safe}.jsonl"))
    }

    fn load_history(path: &Path) -> Result<Vec<Event>, String> {
        match std::fs::read_to_string(path) {
            Ok(s) => Ok(s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Reads the Asphyxia save and adds to the history the plays not recorded yet.
    pub fn sync(&mut self) -> Result<Synced, String> {
        let path = self.cfg.game_dir.join(SAVE_FILE);
        let raw = std::fs::read(&path).map_err(|e| tf!("Não consegui ler {}: {}", "Could not read {}: {}", "{} を読み込めません: {}", path.display(), e))?;
        let mut save = parse_save(&String::from_utf8_lossy(&raw));
        if !save.events.contains_key(&self.cfg.refid) {
            // Picks the profile with the most charts played.
            let pick = save.events.iter().max_by_key(|(_, e)| e.len()).map(|(r, _)| r.clone());
            self.cfg.refid = pick.ok_or_else(|| {
                t(
                    "Nenhum score do NABLA encontrado no save do Asphyxia.",
                    "No NABLA scores found in the Asphyxia save.",
                    "AsphyxiaのセーブにNABLAのスコアが見つかりません。",
                )
                .to_owned()
            })?;
        }
        let refid = self.cfg.refid.clone();
        self.profiles = std::mem::take(&mut save.profiles);
        let incoming = save.events.remove(&refid).unwrap_or_default();

        let hist = self.history_path(&refid);
        let mut events = Self::load_history(&hist)?;
        let first_import = events.is_empty();
        let mut seen: HashSet<(ChartKey, i64)> = events.iter().map(|e| (e.key(), e.t)).collect();
        let fresh: Vec<Event> = incoming.into_iter().filter(|e| seen.insert((e.key(), e.t))).collect();
        if !fresh.is_empty() {
            std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
            // Starts with '\n' so it does not join a line cut short by a power failure.
            let mut buf = String::from(if first_import { "" } else { "\n" });
            for e in &fresh {
                buf += &serde_json::to_string(e).map_err(|e| e.to_string())?;
                buf.push('\n');
            }
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&hist)
                .map_err(|e| format!("{}: {e}", hist.display()))?;
            f.write_all(buf.as_bytes()).and_then(|_| f.sync_data()).map_err(|e| e.to_string())?;
        }
        let added = fresh.len();
        events.extend(fresh);
        let since = *self.cfg.since.entry(refid.clone()).or_insert_with(|| Local::now().timestamp_millis());
        self.save_config()?;
        let profile = self.profiles.iter().find(|p| p.refid == refid).cloned().unwrap_or_default();
        let mut derived = Derived::build(events, profile, since);
        derived.rates = save.rates.remove(&refid).unwrap_or_default();
        derived.hours = Hours::new(&derived.activity(0, i64::MAX), &self.sessions());
        Ok(Synced { derived, added, first_import })
    }

    fn sessions(&self) -> Vec<(i64, i64)> {
        let text = std::fs::read_to_string(self.dir.join("sessions.jsonl")).unwrap_or_default();
        text.lines().filter_map(|l| serde_json::from_str(l).ok()).filter(|(a, b)| b > a).collect()
    }

    /// Records how long the game was open.
    pub fn log_session(&self, start: i64, end: i64) -> Result<(), String> {
        if end - start < 60_000 {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join("sessions.jsonl"))
            .map_err(|e| e.to_string())?;
        writeln!(f, "[{start},{end}]").map_err(|e| e.to_string())
    }

    /// Writes pending look changes to the save. Only call with the game and Asphyxia closed.
    pub fn apply_pending(&mut self) -> Result<bool, String> {
        let refid = self.cfg.refid.clone();
        let Some(ch) = self.cfg.pending.get(&refid).filter(|c| !c.is_empty()) else { return Ok(false) };
        let res = custom::apply(&self.cfg.game_dir.join(SAVE_FILE), &refid, ch, &self.dir.join("backups"));
        // On error it also leaves the queue: retrying every 2 seconds would not solve anything.
        self.cfg.pending.remove(&refid);
        self.save_config()?;
        res.map(|()| true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(t: i64, created: i64, score: u32, clear: u8, vf: u32) -> String {
        format!(
            r#"{{"collection":"music","version":7,"mid":1,"type":2,"score":{score},"exscore":1,"volforce":{vf},"clear":{clear},"grade":5,"__refid":"AB","_id":"x","createdAt":{{"$$date":{created}}},"updatedAt":{{"$$date":{t}}}}}"#
        )
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nabla-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("savedata")).unwrap();
        d
    }

    fn store(d: &Path) -> Store {
        let mut s = Store::open(d.join("user"));
        s.cfg.game_dir = d.to_path_buf();
        s
    }

    #[test]
    fn sync_records_each_play_once_and_survives_compaction() {
        let d = temp("sync");
        let db = d.join(SAVE_FILE);
        std::fs::write(&db, line(1000, 1000, 9_000_000, 2, 100) + "\n").unwrap();
        let r = store(&d).sync().unwrap();
        assert!(r.first_import);
        assert_eq!((r.added, r.derived.plays[0].kind), (1, Kind::First));

        // Two plays in one session + a line cut in the middle of writing.
        let body = [
            line(1000, 1000, 9_000_000, 2, 100),
            line(2000, 1000, 9_500_000, 5, 120),
            line(3000, 1000, 9_500_000, 5, 120),
        ]
        .join("\n");
        std::fs::write(&db, body + "\n{\"collection\":\"mus").unwrap();
        let r = store(&d).sync().unwrap();
        assert_eq!(r.added, 2);
        let k: Vec<_> = r.derived.plays.iter().map(|p| p.kind).collect();
        assert_eq!(k, [Kind::First, Kind::Improved, Kind::Replay]);
        assert_eq!(r.derived.plays[1].score_gain(), 500_000);
        assert_eq!(r.derived.volforce(), 120);

        // Asphyxia compacted: only the last line exists, but nothing is lost from the history.
        std::fs::write(&db, line(3000, 1000, 9_500_000, 5, 120)).unwrap();
        let r = store(&d).sync().unwrap();
        assert_eq!((r.added, r.derived.plays.len()), (0, 3));
        let s = r.derived.stats(1500, 2500);
        assert_eq!((s.plays, s.improved, s.uc, s.vf_gain()), (1, 1, 1, 20));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn replayed_before_tracking_is_unknown_not_a_gain() {
        let s = parse_save(&line(5000, 1000, 9_000_000, 5, 100));
        let d = Derived::build(s.events["AB"].clone(), Profile::default(), 9000);
        assert_eq!(d.plays[0].kind, Kind::Unknown);
        assert_eq!(d.plays[0].score_gain(), 0);
        assert_eq!(d.activity(0, 9000), [1000, 5000]);
    }

    #[test]
    fn missing_save_is_an_error_and_keeps_history() {
        let d = temp("missing");
        assert!(store(&d).sync().is_err());
        assert!(!d.join("user").exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn hours_mix_measured_and_estimated_time() {
        let m = 60_000;
        // 3 plays close together + 1 alone = 2 estimated sessions; the 500 min one is in the measured session.
        let h = Hours::new(&[0, 5 * m, 10 * m, 200 * m, 500 * m], &[(480 * m, 540 * m)]);
        assert_eq!(h, Hours { total: 10 * m + 2 * 150_000 + 60 * m, measured: 60 * m });
        assert_eq!(Hours::new(&[], &[]), Hours::default());
    }

    #[test]
    fn old_config_still_loads() {
        let c: Config = serde_json::from_str(r#"{"game_dir":"X","refid":"AB","auto_sync":false,"since":{"AB":5}}"#).unwrap();
        assert_eq!((c.refid.as_str(), c.auto_sync, c.lang, c.pending.len()), ("AB", false, Lang::En, 0));
    }

    #[test]
    fn volforce_uses_only_the_best_fifty() {
        let ev = |i: u32| Event { t: i as i64, mid: i, ty: 0, score: 0, ex: 0, vf: i, clear: 1, grade: 1, created: i as i64 };
        let d = Derived::build((1..=60).map(ev).collect(), Profile::default(), 0);
        assert_eq!(d.volforce(), (11..=60).sum::<u32>());
        assert_eq!(d.volforce_at(3), 1 + 2);
    }
}
