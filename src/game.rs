//! Read-only access to the game files: song catalog and cards.

use crate::i18n::{date_pattern, t};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const RADAR: [&str; 6] = ["NOTES", "PEAK", "TSUMAMI", "TRICKY", "HAND-TRIP", "ONE-HAND"];
pub const VERSIONS: [&str; 7] = [
    "BOOTH",
    "INFINITE INFECTION",
    "GRAVITY WARS",
    "HEAVENLY HAVEN",
    "VIVID WAVE",
    "EXCEED GEAR",
    "NABLA",
];

pub struct Chart {
    /// 0 = novice … 5 = ultimate, same as the server's `music_type`.
    pub slot: u8,
    /// nov, adv, exh, inf, grv, hvn, vvd, xcd, nbl, mxm, ult
    pub key: &'static str,
    /// Level multiplied by 10 (17.5 => 175).
    pub level: u16,
    pub effector: String,
    pub illustrator: String,
    pub max_ex: u32,
    pub radar: [u16; 6],
}

pub struct Song {
    pub id: u32,
    pub title: String,
    pub artist: String,
    pub bpm_min: u32,
    pub bpm_max: u32,
    pub date: u32,
    pub version: u8,
    pub charts: Vec<Chart>,
    pub folder: Option<PathBuf>,
    search: String,
}

impl Song {
    pub fn chart(&self, slot: u8) -> Option<&Chart> {
        self.charts.iter().find(|c| c.slot == slot)
    }

    /// Default jacket of the song. `suffix`: "_s" (108px), "" (medium) or "_b" (large).
    pub fn jacket(&self, suffix: &str) -> Option<PathBuf> {
        let f = self.folder.as_ref()?;
        Some(f.join(format!("jk_{:04}_1{}.png", self.id, suffix)))
    }

    /// Every large jacket that exists, with the number of the difficulty it belongs to.
    pub fn jackets(&self) -> Vec<(u8, PathBuf)> {
        let Some(f) = &self.folder else { return vec![] };
        (1..=6)
            .map(|n| (n, f.join(format!("jk_{:04}_{}_b.png", self.id, n))))
            .filter(|(_, p)| p.is_file())
            .collect()
    }

    pub fn matches(&self, needle: &str) -> bool {
        needle.split_whitespace().all(|w| self.search.contains(w))
    }

    pub fn bpm(&self) -> String {
        let f = |v: u32| {
            if v % 100 == 0 { format!("{}", v / 100) } else { format!("{:.2}", v as f32 / 100.0) }
        };
        if self.bpm_min == self.bpm_max {
            f(self.bpm_max)
        } else {
            format!("{}-{}", f(self.bpm_min), f(self.bpm_max))
        }
    }
}

pub fn fmt_level(level: u16) -> String {
    if level % 10 == 0 { format!("{}", level / 10) } else { format!("{}.{}", level / 10, level % 10) }
}

pub fn fmt_date(d: u32) -> String {
    if d < 1000_00_00 {
        return "—".into();
    }
    let date = chrono::NaiveDate::from_ymd_opt((d / 10000) as i32, d / 100 % 100, d % 100);
    date.map_or("—".into(), |d| d.format(date_pattern()).to_string())
}

/// Konami uses rare kanji as placeholders for letters that do not exist in Shift-JIS.
/// Same table used by the web interface of the Asphyxia plugin.
pub fn fix_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push_str(match c {
            '龕' => "€", '釁' => "🍄", '驩' => "Ø", '曦' => "à", '齷' => "é", '骭' => "ü",
            '齶' => "♡", '彜' => "ū", '罇' => "ê", '雋' => "Ǜ", '鬻' => "♃", '鬥' => "Ã",
            '鬆' => "Ý", '曩' => "è", '驫' => "ā", '齲' => "♥", '騫' => "á", '趁' => "Ǣ",
            '鬮' => "¡", '盥' => "⚙", '隍' => "Ü", '頽' => "ä", '餮' => "Ƶ", '黻' => "*",
            '蔕' => "ũ", '闃' => "Ā", '饌' => "²", '煢' => "ø", '鑷' => "ゔ", '墸' => "=",
            '鹹' => "Ĥ", '瀑' => "À", '鷸' => "♫", '疉' => "Ö", '鑒' => "₩", '麌' => "ó",
            _ => {
                out.push(c);
                continue;
            }
        });
    }
    out
}

/// `<tag …>…</tag>` pieces of the file, one at a time: the game's XML files are large and building
/// the whole tree would take dozens of MB just for reading.
fn each(raw: &[u8], tag: &str, mut f: impl FnMut(roxmltree::Node)) {
    let (open, close) = (format!("<{tag} "), format!("</{tag}>"));
    let find = |from: usize, pat: &str| {
        // '<' is never the second byte in Shift-JIS, so it is safe to search the raw bytes.
        raw[from..].windows(pat.len()).position(|w| w == pat.as_bytes()).map(|i| from + i)
    };
    let mut at = 0;
    while let Some(a) = find(at, &open) {
        let Some(b) = find(a, &close) else { break };
        at = b + close.len();
        let xml = encoding_rs::SHIFT_JIS.decode_without_bom_handling(&raw[a..at]).0;
        if let Ok(d) = roxmltree::Document::parse(&xml) {
            f(d.root_element());
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn text<'a>(n: roxmltree::Node<'a, '_>, tag: &str) -> &'a str {
    n.children().find(|c| c.has_tag_name(tag)).and_then(|c| c.text()).unwrap_or("").trim()
}

fn num<T: std::str::FromStr + Default>(n: roxmltree::Node, tag: &str) -> T {
    text(n, tag).parse().unwrap_or_default()
}

fn parse_songs(raw: &[u8], folders: &HashMap<u32, PathBuf>) -> Vec<Song> {
    let mut songs = Vec::new();
    each(raw, "music", |m| {
        let Some(id) = m.attribute("id").and_then(|v| v.parse::<u32>().ok()) else { return };
        let Some(info) = m.children().find(|c| c.has_tag_name("info")) else { return };
        let inf = match num::<u8>(info, "inf_ver") {
            3 => "grv",
            4 => "hvn",
            5 => "vvd",
            6 => "xcd",
            7 => "nbl",
            _ => "inf",
        };
        let mut charts = Vec::new();
        for d in m
            .children()
            .filter(|c| c.has_tag_name("difficulty"))
            .flat_map(|d| d.children())
            .filter(|n| n.is_element())
        {
            let (slot, key) = match d.tag_name().name() {
                "novice" => (0, "nov"),
                "advanced" => (1, "adv"),
                "exhaust" => (2, "exh"),
                "infinite" => (3, inf),
                "maximum" => (4, "mxm"),
                "ultimate" => (5, "ult"),
                _ => continue,
            };
            let level: u16 = num(d, "difnum");
            if level == 0 {
                continue;
            }
            let mut radar = [0; 6];
            if let Some(r) = d.children().find(|c| c.has_tag_name("radar")) {
                let tags = ["notes", "peak", "tsumami", "tricky", "hand-trip", "one-hand"];
                for (v, tag) in radar.iter_mut().zip(tags) {
                    *v = num(r, tag);
                }
            }
            charts.push(Chart {
                slot,
                key,
                level,
                effector: fix_text(text(d, "effected_by")),
                illustrator: fix_text(text(d, "illustrator")),
                max_ex: num(d, "max_exscore"),
                radar,
            });
        }
        // MXM/ULT come after the INF slot; sorting by slot already gives the game's visual order.
        charts.sort_by_key(|c| c.slot);
        charts.shrink_to_fit();
        let title = fix_text(text(info, "title_name"));
        let artist = fix_text(text(info, "artist_name"));
        let search = format!("{title} {artist} {} {id}", text(info, "ascii").replace('_', " ")).to_lowercase();
        songs.push(Song {
            id,
            title,
            artist,
            bpm_min: num(info, "bpm_min"),
            bpm_max: num(info, "bpm_max"),
            date: num(info, "distribution_date"),
            version: num(info, "version"),
            charts,
            folder: folders.get(&id).cloned(),
            search,
        });
    });
    songs.shrink_to_fit();
    songs
}

pub struct Asset {
    pub path: PathBuf,
    pub name: String,
    pub song: Option<u32>,
    search: String,
}

impl Asset {
    fn new(path: PathBuf, name: String, song: Option<u32>, extra: &str) -> Self {
        let file = path.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
        let search = format!("{} {} {file}", name.to_lowercase(), extra.to_lowercase());
        Self { path, name, song, search }
    }

    pub fn matches(&self, needle: &str) -> bool {
        needle.split_whitespace().all(|w| self.search.contains(w))
    }
}

pub struct Category {
    /// Portuguese, English and Japanese.
    names: [&'static str; 3],
    pub items: Vec<Asset>,
}

impl Category {
    pub fn name(&self) -> &'static str {
        t(self.names[0], self.names[1], self.names[2])
    }
}

pub struct Game {
    pub dir: PathBuf,
    pub songs: Vec<Song>,
    by_id: HashMap<u32, usize>,
    /// Built only when the assets tab is opened.
    assets: OnceLock<Vec<Category>>,
    /// appeal card id -> texture name.
    cards: HashMap<u32, String>,
}

impl Game {
    pub fn song(&self, id: u32) -> Option<&Song> {
        self.by_id.get(&id).map(|i| &self.songs[*i])
    }

    pub fn card_image(&self, id: u32) -> Option<PathBuf> {
        Some(self.dir.join("data/graphics/ap_card").join(format!("{}.png", self.cards.get(&id)?)))
    }

    pub fn assets(&self) -> &[Category] {
        self.assets.get_or_init(|| scan_assets(&self.dir, &self.songs, &read_cards(&self.dir)))
    }

    pub fn load(dir: &Path) -> Result<Self, String> {
        let raw = read(&dir.join("data/others/music_db.xml"))?;
        let mut folders = HashMap::new();
        if let Ok(rd) = std::fs::read_dir(dir.join("data/music")) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if let Some(id) = name.split('_').next().and_then(|n| n.parse().ok()) {
                    folders.insert(id, e.path());
                }
            }
        }
        let songs = parse_songs(&raw, &folders);
        if songs.is_empty() {
            return Err(format!("{}: music_db.xml", dir.display()));
        }
        let by_id = songs.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        let cards = read_cards(dir).into_iter().map(|c| (c.id, c.texture)).collect();
        Ok(Self { dir: dir.to_path_buf(), songs, by_id, assets: OnceLock::new(), cards })
    }
}

pub struct Card {
    pub id: u32,
    pub texture: String,
    pub title: String,
}

fn scan_assets(dir: &Path, songs: &[Song], cards: &[Card]) -> Vec<Category> {
    let gfx = dir.join("data/graphics");
    let mut cats = vec![Category {
        names: ["Capas das músicas", "Song jackets", "ジャケット"],
        items: songs
            .iter()
            .filter_map(|s| Some(Asset::new(s.jacket("_b")?, s.title.clone(), Some(s.id), &s.artist)))
            .collect(),
    }];
    let titles: HashMap<&str, &str> =
        cards.iter().filter(|c| !c.title.is_empty()).map(|c| (c.texture.as_str(), c.title.as_str())).collect();
    for (sub, pt, en, ja) in [
        ("ap_card", "Appeal cards", "Appeal cards", "アピールカード"),
        ("submonitor_bg", "Fundos do submonitor", "Submonitor backgrounds", "サブモニター背景"),
        ("select_bg", "Fundos de seleção", "Song select backgrounds", "選曲背景"),
        ("crew_portrait", "Tripulação", "Crew", "クルー"),
        ("crew_icon", "Ícones da tripulação", "Crew icons", "クルーアイコン"),
        ("game_nemsys", "Nemsys", "Nemsys", "ネメシス"),
        ("board_base", "Appeal boards", "Appeal boards", "アピールボード"),
        ("board_sticker", "Adesivos", "Stickers", "ステッカー"),
        ("stamp_bonus", "Bônus de carimbo", "Stamp bonus", "スタンプボーナス"),
        ("valgene_item", "Itens do Valkyrie Generator", "Valkyrie Generator items", "ヴァルキリージェネレーター景品"),
        ("valgene_banner", "Banners do Generator", "Generator banners", "ジェネレーターバナー"),
        ("info", "Avisos e eventos", "News and events", "お知らせ・イベント"),
        ("tamaadv_map", "Mapas", "Maps", "マップ"),
        ("game_tex", "Texturas de jogo", "Gameplay textures", "ゲーム画面テクスチャ"),
    ] {
        let mut items: Vec<Asset> = std::fs::read_dir(gfx.join(sub))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
            .map(|p| {
                let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let name = titles.get(stem.as_str()).map_or(stem.clone(), |t| t.to_string());
                Asset::new(p, name, None, "")
            })
            .collect();
        items.sort_by(|a, b| a.path.cmp(&b.path));
        if !items.is_empty() {
            cats.push(Category { names: [pt, en, ja], items });
        }
    }
    cats
}

pub fn read_cards(dir: &Path) -> Vec<Card> {
    let mut out = vec![];
    each(&read(&dir.join("data/others/appeal_card.xml")).unwrap_or_default(), "card", |c| {
        let id = c.attribute("id").and_then(|v| v.parse().ok());
        if let (Some(id), Some(i)) = (id, c.children().find(|n| n.has_tag_name("info"))) {
            out.push(Card { id, texture: text(i, "texture").to_owned(), title: fix_text(text(i, "title")) });
        }
    });
    out
}

/// Titles shown under the player's name: (id, text).
pub fn read_titles(dir: &Path) -> Vec<(u32, String)> {
    let mut out = vec![];
    each(&read(&dir.join("data/others/akaname_parts.xml")).unwrap_or_default(), "part", |p| {
        if let Some(id) = p.attribute("id").and_then(|v| v.parse().ok()) {
            out.push((id, fix_text(text(p, "word"))));
        }
    });
    out
}

/// Goes up from `start` looking for the game folder.
pub fn find_game_dir(start: &Path) -> Option<PathBuf> {
    start.ancestors().find(|p| is_game_dir(p)).map(Path::to_path_buf)
}

pub fn is_game_dir(p: &Path) -> bool {
    p.is_absolute() && p.join("data/others/music_db.xml").is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_songs_and_names_the_infinite_slot() {
        let xml = r#"<?xml version="1.0" encoding="shift-jis"?><mdb><music id="7"><info>
            <title_name>Caf齷</title_name><artist_name>X</artist_name><ascii>cafe_x</ascii>
            <bpm_max>20050</bpm_max><bpm_min>10000</bpm_min><inf_ver>4</inf_ver></info>
            <difficulty><novice><difnum>50</difnum></novice><infinite><difnum>175</difnum></infinite>
            <maximum><difnum>0</difnum></maximum></difficulty></music></mdb>"#;
        let raw = encoding_rs::SHIFT_JIS.encode(xml).0;
        let s = parse_songs(&raw, &HashMap::new());
        assert_eq!(s[0].title, "Café");
        assert_eq!(s[0].bpm(), "100-200.50");
        assert_eq!(s[0].charts.len(), 2);
        assert_eq!(s[0].chart(3).unwrap().key, "hvn");
        assert_eq!(fmt_level(s[0].chart(3).unwrap().level), "17.5");
        assert!(s[0].matches("café x"));
    }
}
