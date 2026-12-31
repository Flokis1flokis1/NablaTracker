//! Customization (navigator, appeal card, NEMSYS…) and game options: reading and writing the save.
//!
//! The Asphyxia save is a journal in which the last line of each `_id` wins. To change something it
//! is enough to append the updated document, the same way Asphyxia itself does. This only works
//! while it is closed: when open, it works from memory and ignores the file.

use crate::crew::KIND;
use crate::game::{self, Game, fix_text};
use crate::i18n::t;
use crate::options;
use crate::tf;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

const NABLA: i64 = 7;
/// How many backups of the save are kept.
const BACKUPS: usize = 10;

pub const CREW: usize = 0;
pub const CARD: usize = 1;
pub const TITLE: usize = 2;
pub const FRAME: usize = 3;
pub const NEMSYS: usize = 4;
pub const SUBBG: usize = 5;
pub const SYSBG: usize = 6;
pub const BGM: usize = 7;
/// Eight stamps: FX-L + A/B/C/D and FX-R + A/B/C/D.
pub const STAMP: usize = 8;
/// From here on, the options of the game's second screen (`options.rs`).
pub const OPTIONS: usize = 16;
pub const SLOTS: usize = OPTIONS + options::COUNT;

/// Everything equipped or chosen in the game, by slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look([u32; SLOTS]);

impl Default for Look {
    fn default() -> Self {
        // An empty list 3 means timing 0, which is in the middle of the scale.
        let mut v = [0; SLOTS];
        (v[options::SOUND], v[options::DRAW]) = (options::TIMING, options::TIMING);
        Self(v)
    }
}

impl std::ops::Index<usize> for Look {
    type Output = u32;
    fn index(&self, slot: usize) -> &u32 {
        &self.0[slot]
    }
}

impl std::ops::IndexMut<usize> for Look {
    fn index_mut(&mut self, slot: usize) -> &mut u32 {
        &mut self.0[slot]
    }
}

/// Position in `Look` -> new value.
pub type Changes = BTreeMap<usize, u32>;

/// Where each item lives in the save.
#[derive(Debug)]
pub enum Place {
    Profile(&'static str),
    /// Type 2 `param`: (id, index in the list).
    Param(i64, usize),
}

fn place(slot: usize) -> Place {
    match slot {
        CREW => Place::Param(1, 24),
        CARD => Place::Profile("appeal"),
        TITLE => Place::Profile("akaname"),
        FRAME => Place::Profile("creatorItem"),
        NEMSYS => Place::Param(2, 2),
        SUBBG => Place::Param(2, 1),
        SYSBG => Place::Param(2, 11),
        BGM => Place::Param(2, 0),
        s if s >= OPTIONS => options::place(s),
        s => Place::Param(2, 3 + (s - STAMP).min(7)),
    }
}

/// Item type with the version in use of each navigator: `id` is the navigator and `param` the version.
const CREW_KIND: i64 = 9;

/// Navigator and version in use, if that is what this save document defines.
pub fn crew_kind(doc: &Value) -> Option<(u32, u32)> {
    let ours = doc["collection"] == "item" && doc["type"] == CREW_KIND;
    ours.then(|| Some((doc["id"].as_u64()? as u32, doc["param"].as_u64()?.min(9) as u32)))?
}

/// Copies into `look` what this save document defines. The navigator comes without its version.
pub fn read(doc: &Value, look: &mut Look) {
    let param = doc["collection"] == "param";
    if param && doc["type"] != 2 {
        return;
    }
    for (slot, v) in look.0.iter_mut().enumerate() {
        let found = match place(slot) {
            Place::Profile(k) if !param => &doc[k],
            Place::Param(id, i) if param && doc["id"] == id => &doc["param"][i],
            _ => continue,
        };
        *v = options::decode(slot, found.as_i64().unwrap_or(0));
    }
}

fn new_id() -> String {
    // Same format as NeDB: 16 letters or digits. Rust's RandomState is already seeded by the system.
    use std::hash::{BuildHasher, Hasher};
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let r = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    (0..16).map(|_| ABC[(r() % ABC.len() as u64) as usize] as char).collect()
}

/// Lines to append to the journal so that the changes take effect.
fn updates(text: &str, refid: &str, ch: &Changes, now: i64) -> Result<Vec<Value>, String> {
    let mut docs: HashMap<String, Value> = HashMap::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let Some(id) = v["_id"].as_str().map(str::to_owned) else { continue };
        if v["$$deleted"] == true {
            docs.remove(&id);
        } else if v["__refid"] == refid && v["version"] == NABLA && (v["collection"] == "profile" || v["collection"] == "param" || crew_kind(&v).is_some())
        {
            docs.insert(id, v);
        }
    }
    let docs: Vec<Value> = docs.into_values().collect();
    let missing = || {
        t(
            "Perfil do NABLA não encontrado no save. Jogue uma vez com o seu cartão antes de fazer mudanças.",
            "NABLA profile not found in the save. Play once with your card before making changes.",
            "セーブにNABLAのプロフィールが見つかりません。一度カードでプレーしてから変更してください。",
        )
        .to_owned()
    };
    let profile = docs.iter().find(|d| d["collection"] == "profile").ok_or_else(missing)?;
    let param = |id: i64| docs.iter().find(|d| d["collection"] == "param" && d["type"] == 2 && d["id"] == id);
    let stamp = json!({ "$$date": now });

    let mut out: Vec<Value> = vec![];
    let mut p = profile.clone();
    for (slot, v) in ch {
        if let Place::Profile(k) = place(*slot) {
            p[k] = json!(v);
        }
    }
    if p != *profile {
        p["updatedAt"] = stamp.clone();
        out.push(p);
    }
    for id in [1, 2, 3] {
        let wanted: Vec<(usize, i64)> = ch
            .iter()
            .filter_map(|(s, v)| match place(*s) {
                Place::Param(i, at) if i == id => Some((at, if *s == CREW { (v % KIND) as i64 } else { options::encode(*s, *v) })),
                _ => None,
            })
            .chain(ch.iter().filter_map(|(s, v)| options::extra(*s, *v)).filter(|x| x.0 == id).map(|x| (x.1, x.2)))
            .collect();
        if wanted.is_empty() {
            continue;
        }
        let mut d = match param(id) {
            Some(d) => d.clone(),
            // Lists 1 and 3 have fields only the game knows how to fill in.
            None if id != 2 => return Err(missing()),
            None => json!({
                "collection": "param", "type": 2, "id": 2, "version": NABLA, "__s": profile["__s"], "__refid": refid,
                "param": [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], "dbver": 1, "_id": new_id(), "createdAt": stamp,
            }),
        };
        let list = d["param"].as_array_mut().ok_or_else(missing)?;
        for (at, v) in wanted {
            if list.len() <= at {
                list.resize(at + 1, json!(0));
            }
            list[at] = json!(v);
        }
        if param(id) != Some(&d) {
            d["updatedAt"] = stamp.clone();
            out.push(d);
        }
    }
    if let Some((crew, kind)) = ch.get(&CREW).map(|v| (v % KIND, v / KIND)) {
        match docs.iter().find_map(|d| crew_kind(d).filter(|k| k.0 == crew).map(|k| (d, k.1))) {
            Some((d, now)) if now != kind => {
                let mut d = d.clone();
                d["param"] = json!(kind);
                d["updatedAt"] = stamp;
                out.push(d);
            }
            None if kind > 0 => out.push(json!({
                "collection": "item", "type": CREW_KIND, "id": crew, "version": NABLA, "__s": profile["__s"], "__refid": refid,
                "param": kind, "dbver": 1, "_id": new_id(), "createdAt": stamp, "updatedAt": stamp,
            })),
            _ => {}
        }
    }
    Ok(out)
}

fn backup(db: &Path, dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let name = format!("sdvx@asphyxia-{}.db", chrono::Local::now().format("%Y%m%d-%H%M%S%3f"));
    std::fs::copy(db, dir.join(name))?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            n.starts_with("sdvx@asphyxia-") && n.ends_with(".db")
        })
        .collect();
    old.sort();
    for p in old.iter().rev().skip(BACKUPS) {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

/// Writes the changes. Makes a copy first and, if the check fails, leaves the file as it was.
pub fn apply(db: &Path, refid: &str, ch: &Changes, backups: &Path) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| {
        tf!(
            "As mudanças não foram gravadas: {}",
            "The changes were not saved: {}",
            "変更を保存できませんでした: {}",
            e
        )
    };
    let raw = std::fs::read(db).map_err(|e| fail(&e))?;
    let text = String::from_utf8_lossy(&raw);
    let lines = updates(&text, refid, ch, chrono::Local::now().timestamp_millis()).map_err(|e| fail(&e))?;
    if lines.is_empty() {
        return Ok(());
    }
    backup(db, backups).map_err(|e| fail(&e))?;

    let mut buf = String::from(if raw.is_empty() || raw.ends_with(b"\n") { "" } else { "\n" });
    for l in &lines {
        buf += &l.to_string();
        buf.push('\n');
    }
    let mut f = std::fs::OpenOptions::new().append(true).open(db).map_err(|e| fail(&e))?;
    let res = f.write_all(buf.as_bytes()).and_then(|_| f.sync_data()).map_err(|e| fail(&e)).and_then(|_| {
        let now = std::fs::read(db).map_err(|e| fail(&e))?;
        let save = crate::store::parse_save(&String::from_utf8_lossy(&now));
        let look = save.profiles.iter().find(|p| p.refid == refid).map(|p| p.look).unwrap_or_default();
        let ok = now.starts_with(&raw) && ch.iter().all(|(s, v)| look[*s] == *v);
        if ok { Ok(()) } else { Err(fail(&t("a conferência falhou", "verification failed", "確認に失敗しました"))) }
    });
    if res.is_err() {
        let undo = std::fs::OpenOptions::new().write(true).open(db);
        let _ = undo.and_then(|f| f.set_len(raw.len() as u64));
    }
    res
}

pub struct Choice {
    pub id: u32,
    pub name: String,
    pub image: Option<PathBuf>,
    pub search: String,
}

/// Options for each type of item, in the order they show on screen.
pub struct Options {
    pub list: [Vec<Choice>; STAMP + 1],
}

impl Options {
    /// Choices for one position of the look; the eight stamps share the same list.
    pub fn of(&self, slot: usize) -> &[Choice] {
        &self.list[slot.min(STAMP)]
    }

    pub fn find(&self, slot: usize, id: u32) -> Option<&Choice> {
        self.of(slot).iter().find(|c| c.id == id)
    }

    pub fn load(g: &Game, refid: &str) -> Self {
        let dir = &g.dir;
        let gfx = dir.join("data/graphics");
        let files = |sub: &str| -> HashSet<String> {
            let rd = std::fs::read_dir(gfx.join(sub));
            rd.into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()
        };
        let (items, icons, ap, nem, sub) =
            (files("valgene_item"), files("crew_icon"), files("ap_card"), files("game_nemsys"), files("submonitor_bg"));
        let pick = |set: &HashSet<String>, sub: &str, name: String| set.contains(&name).then(|| gfx.join(sub).join(name));

        let web = dir.join("plugins/sdvx@asphyxia/webui/asset/json");
        let json = |f: &str| -> Value {
            std::fs::read(web.join(f)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
        };
        let data = json("data.json");
        let names = |v: &Value| -> Vec<(u32, String)> {
            let num = |v: &Value| v.as_u64().or_else(|| v.as_str()?.parse().ok()).map(|n| n as u32);
            let all = v.as_array().into_iter().flatten();
            all.filter_map(|e| Some((num(&e["value"]).or_else(|| num(&e["id"]))?, fix_text(e["name"].as_str()?)))).collect()
        };
        let locks = Locks::read(dir, refid);
        let make = |slot: usize, id: u32, name: String, image: Option<PathBuf>| {
            let name = if name.is_empty() || name.eq_ignore_ascii_case("default") {
                if id == 0 { t("Padrão", "Default", "デフォルト").to_owned() } else { format!("#{id}") }
            } else {
                name
            };
            locks.allows(slot, id).then(|| Choice { search: format!("{id} {name}").to_lowercase(), id, name, image })
        };
        let newest = |mut v: Vec<Choice>| {
            v.sort_by_key(|c| (c.id != 0, std::cmp::Reverse(c.id)));
            v
        };

        let crew = crate::crew::CREW.iter().filter_map(|c| {
            let image = pick(&icons, "crew_icon", c.image(dir).file_name()?.to_string_lossy().into_owned())?;
            let mut o = make(CREW, c.id, c.name().to_owned(), Some(image))?;
            o.search = c.search();
            Some(o)
        });
        let cards = game::read_cards(dir).into_iter().filter_map(|c| {
            make(CARD, c.id, c.title, Some(pick(&ap, "ap_card", format!("{}.png", c.texture))?))
        });
        let titles = game::read_titles(dir).into_iter().filter_map(|(id, n)| make(TITLE, id, n, None));
        let frames = names(&json("customize_data_ext.json")["appeal_frame"]);
        let frames = frames.into_iter().filter_map(|(id, n)| make(FRAME, id, n, None));
        // 8 to 11 are models the game no longer has.
        let nemsys = names(&data["nemsys"]).into_iter().filter(|n| !(8..=11).contains(&n.0)).filter_map(|(id, n)| {
            make(NEMSYS, id, n, Some(pick(&nem, "game_nemsys", format!("nemsys_{id:04}.png"))?))
        });
        let subbg = names(&data["subbg"]).into_iter().filter_map(|(id, n)| {
            let image = pick(&items, "valgene_item", format!("item_bg_{id}.png"))
                .or_else(|| pick(&sub, "submonitor_bg", format!("subbg_{id:04}.png")));
            // Videos come with the file name only.
            let n = if n.ends_with(".mp4") { t("Vídeo", "Video", "ムービー").to_owned() + &format!(" {id}") } else { n };
            (id == 0 || image.is_some()).then(|| make(SUBBG, id, n, image))?
        });
        let sysbg = names(&data["sysbg"])
            .into_iter()
            .filter_map(|(id, n)| make(SYSBG, id, n, pick(&items, "valgene_item", format!("item_sysbg_{id}.png"))));
        let bgm = names(&data["bgm"])
            .into_iter()
            .filter_map(|(id, n)| make(BGM, id, n, pick(&items, "valgene_item", format!("item_bgm_{id}.png"))));
        let stamps = names(&data["stamp"]).into_iter().filter_map(|(id, n)| {
            let g = (id.max(1) - 1) / 4 + 1;
            let p = gfx.join(format!("chat_stamp/stamp_{g:04}/stamp_{g:04}_{:02}.png", (id.max(1) - 1) % 4 + 1));
            make(STAMP, id, if id == 0 { t("Nenhum", "None", "なし").into() } else { n }, (id > 0).then_some(p))
        });
        Self {
            list: [
                crew.collect(),
                newest(cards.collect()),
                titles.collect(),
                frames.collect(),
                newest(nemsys.collect()),
                newest(subbg.collect()),
                newest(sysbg.collect()),
                newest(bgm.collect()),
                stamps.collect(),
            ],
        }
    }
}

/// What Asphyxia unlocks. Without the "unlock all" options, only items the player owns are listed.
struct Locks {
    crew: bool,
    cards: bool,
    items: bool,
    owned: HashSet<(i64, u32)>,
}

impl Locks {
    fn read(dir: &Path, refid: &str) -> Self {
        let ini = std::fs::read_to_string(dir.join("config.ini")).unwrap_or_default();
        let on = |k: &str| ini.lines().any(|l| l.split_once('=').is_some_and(|(a, b)| a.trim() == k && b.trim() == "true"));
        let mut s = Self {
            crew: on("unlock_all_navigators"),
            cards: on("unlock_all_appeal_cards"),
            items: on("unlock_all_valk_items"),
            owned: HashSet::new(),
        };
        if !(s.crew && s.cards && s.items) {
            let raw = std::fs::read(dir.join(crate::store::SAVE_FILE)).unwrap_or_default();
            for l in String::from_utf8_lossy(&raw).lines().filter(|l| l.contains("\"item\"")) {
                let Ok(v) = serde_json::from_str::<Value>(l) else { continue };
                if v["collection"] == "item" && v["__refid"] == refid && v["version"] == NABLA {
                    s.owned.insert((v["type"].as_i64().unwrap_or(-1), v["id"].as_u64().unwrap_or(0) as u32));
                }
            }
        }
        s
    }

    fn allows(&self, slot: usize, id: u32) -> bool {
        // Whoever has a navigator has all of its versions.
        let id = if slot == CREW { id % KIND } else { id };
        let (all, kind) = match slot {
            CREW => (self.crew, 11),
            CARD => (self.cards, 1),
            NEMSYS => (self.items, 20),
            SUBBG => (self.items, 18),
            SYSBG => (self.items, 21),
            BGM => (self.items, 19),
            STAMP.. => (self.items, 17),
            _ => return true,
        };
        // 47 is NABLA's initial NEMSYS and 178 the initial navigator.
        all || id == 0 || (slot, id) == (NEMSYS, 47) || (slot, id) == (CREW, 178) || self.owned.contains(&(kind, id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFILE: &str = r#"{"collection":"profile","version":7,"name":"A","appeal":5,"akaname":1,"creatorItem":1,"packets":9,"__s":"plugins_profile","__refid":"AB","_id":"p","updatedAt":{"$$date":1}}"#;

    fn param(id: i64, list: &str) -> String {
        format!(r#"{{"collection":"param","type":2,"id":{id},"version":7,"__s":"plugins_profile","__refid":"AB","param":[{list}],"_id":"q{id}"}}"#)
    }

    fn save() -> String {
        let one: Vec<String> = (0..30).map(|i| i.to_string()).collect();
        // The first profile line is old: the last one wins. "XY" is another player.
        let old = PROFILE.replace(r#""packets":9"#, r#""packets":1"#);
        let other = PROFILE.replace(r#""AB""#, r#""XY""#).replace(r#""_id":"p""#, r#""_id":"z""#);
        [old, PROFILE.into(), param(1, &one.join(",")), param(2, "14,6,5"), other].join("\n")
    }

    fn look(text: &str) -> Look {
        crate::store::parse_save(text).profiles.iter().find(|p| p.refid == "AB").unwrap().look
    }

    #[test]
    fn reads_the_equipped_look() {
        let l = look(&save());
        assert_eq!((l[CREW], l[CARD], l[TITLE], l[NEMSYS], l[SUBBG], l[BGM], l[SYSBG], l[STAMP]), (24, 5, 1, 5, 6, 14, 0, 0));
    }

    #[test]
    fn apply_appends_only_what_changed_and_keeps_the_rest() {
        let d = std::env::temp_dir().join(format!("nabla-look-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (db, bk) = (d.join("s.db"), d.join("backups"));
        std::fs::write(&db, save()).unwrap(); // no \n at the end, on purpose
        let ch = Changes::from([(CREW, 143), (CARD, 77), (STAMP + 7, 12)]);
        apply(&db, "AB", &ch, &bk).unwrap();
        let after = std::fs::read_to_string(&db).unwrap();
        assert!(after.starts_with(&save()));
        assert_eq!(after.lines().count(), save().lines().count() + 3);
        let l = look(&after);
        assert_eq!((l[CREW], l[CARD], l[STAMP + 7], l[BGM], l[TITLE]), (143, 77, 12, 14, 1));
        let p: Value = after.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).rfind(|v| v["_id"] == "p").unwrap();
        assert_eq!((p["packets"].as_i64(), p["name"].as_str()), (Some(9), Some("A")));
        let q: Value = after.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).rfind(|v| v["_id"] == "q1").unwrap();
        assert_eq!((q["param"][23].as_i64(), q["param"][25].as_i64(), q["param"].as_array().unwrap().len()), (Some(23), Some(25), 30));
        // The copy is the previous file, and repeating the same change writes nothing.
        let copy = std::fs::read_dir(&bk).unwrap().next().unwrap().unwrap().path();
        assert_eq!(std::fs::read_to_string(copy).unwrap(), save());
        apply(&db, "AB", &ch, &bk).unwrap();
        assert_eq!(std::fs::read_to_string(&db).unwrap(), after);
        for i in 0..14 {
            apply(&db, "AB", &Changes::from([(CARD, i)]), &bk).unwrap();
        }
        assert_eq!(std::fs::read_dir(&bk).unwrap().count(), BACKUPS);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn game_options_go_to_their_own_fields() {
        let d = std::env::temp_dir().join(format!("nabla-options-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (db, bk) = (d.join("s.db"), d.join("backups"));
        // Real list 3: speed 6.14, visual +11, sound -3. The second field is only the game's business.
        let text = [save(), param(3, "1,470000028,614,27500,-3,1,44,-12")].join("\n") + "\n";
        std::fs::write(&db, &text).unwrap();
        let l = look(&text);
        assert_eq!((l[options::SPEED], l[options::DRAW], l[options::SOUND]), (614, 27, 13));
        // Without that list the timings are 0, and it cannot be invented.
        let l = look(&save());
        assert_eq!((l[options::SPEED], l[options::DRAW], l[options::SOUND]), (0, 16, 16));
        assert!(updates(&save(), "AB", &Changes::from([(options::DRAW, 20)]), 0).is_err());

        let ch = Changes::from([
            (options::SPEED, 700),
            (options::DRAW, 20),
            (options::SOUND, 14),
            (options::COLORS, 1),
            (options::BEST, 3),
            (options::POSITION, 4),
        ]);
        apply(&db, "AB", &ch, &bk).unwrap();
        let after = std::fs::read_to_string(&db).unwrap();
        let new: Vec<Value> = after[text.len()..].lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(new.len(), 3);
        assert_eq!((&new[0]["earlyLateDisp"], &new[0]["packets"]), (&json!(4), &json!(9)));
        let one = new[1]["param"].as_array().unwrap();
        // The list grows with zeros up to the field, and what was there stays.
        assert_eq!((one.len(), &one[29], &one[30], &one[79], &one[80], &one[116]), (117, &json!(29), &json!(0), &json!(1), &json!(2), &json!(3)));
        assert_eq!(new[2]["param"], json!([1, 470000028, 700, 10000, -2, 1, 16, -8]));
        let l = look(&after);
        assert!(ch.iter().all(|(s, v)| l[*s] == *v));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn navigator_versions() {
        let d = std::env::temp_dir().join(format!("nabla-kind-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (db, bk) = (d.join("s.db"), d.join("backups"));
        // Another player's version and another item type with the same number must not get in the way.
        let item = |ty: i64, id: u32, param: u32, who: &str| {
            format!(r#"{{"collection":"item","type":{ty},"id":{id},"version":7,"__s":"plugins_profile","param":{param},"__refid":"{who}","_id":"i{ty}{id}{who}"}}"#)
        };
        let text = [save(), item(9, 182, 0, "AB"), item(9, 24, 3, "XY"), item(11, 182, 15, "AB")].join("\n") + "\n";
        std::fs::write(&db, &text).unwrap();
        assert_eq!(look(&text)[CREW], 24);
        let set = |v: u32| {
            let before = std::fs::read_to_string(&db).unwrap();
            apply(&db, "AB", &Changes::from([(CREW, v)]), &bk).unwrap();
            let after = std::fs::read_to_string(&db).unwrap();
            assert_eq!(look(&after)[CREW], v);
            after[before.len()..].lines().map(|l| serde_json::from_str::<Value>(l).unwrap()).collect::<Vec<_>>()
        };
        // Existing record: updated. The parameter only gets the navigator.
        let new = set(1182);
        assert_eq!((new.len(), &new[0]["param"][24], &new[1]["_id"], &new[1]["param"]), (2, &json!(182), &json!("i9182AB"), &json!(1)));
        assert_eq!(set(182).len(), 1);
        // New record, and only when there is something to say.
        let new = set(3173);
        assert_eq!((new.len(), &new[1]["type"], &new[1]["id"], &new[1]["param"], &new[1]["__refid"]), (2, &json!(9), &json!(173), &json!(3), &json!("AB")));
        assert_eq!(set(143).len(), 1);
        std::fs::remove_dir_all(d).unwrap();
        // Each version belongs to a listed navigator, and an unknown one shows the original.
        for c in crate::crew::CREW.iter().filter(|c| c.id >= KIND) {
            assert!(c.id / KIND <= 3 && crate::crew::find(c.id % KIND).is_some());
        }
        assert_eq!(crate::crew::equipped(3182).unwrap().id, 182);
    }

    #[test]
    fn unknown_player_changes_nothing() {
        assert!(updates(&save(), "NOPE", &Changes::from([(CARD, 1)]), 0).is_err());
        assert_eq!(new_id().len(), 16);
    }
}
