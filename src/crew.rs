//! Navigators (NEMSYS crew): id in the save -> portrait in `data/graphics/crew_icon`.
//! The mapping was extracted from the game's own internal table (soundvoltex.dll).

use crate::i18n::{Lang, lang};
use std::path::{Path, PathBuf};

/// Alternative versions of a navigator have the id `version * KIND + navigator`. The game takes 1 to 3, and
/// closes with an error on a version that does not exist: only the ones in its table can be listed here.
pub const KIND: u32 = 1000;

pub struct Crew {
    pub id: u32,
    icon: &'static str,
    ja: &'static str,
    en: &'static str,
}

impl Crew {
    /// Name in the interface language.
    pub fn name(&self) -> &'static str {
        if lang() == Lang::Ja { self.ja } else { self.en }
    }

    /// Both names, for searching.
    pub fn search(&self) -> String {
        format!("{} {} {}", self.id, self.ja, self.en).to_lowercase()
    }

    pub fn image(&self, dir: &Path) -> PathBuf {
        dir.join(format!("data/graphics/crew_icon/psd_crew_{}.png", self.icon))
    }
}

pub fn find(id: u32) -> Option<&'static Crew> {
    CREW.iter().find(|c| c.id == id)
}

/// The game uses the NABLA Rasis while no navigator has been chosen.
pub fn equipped(id: u32) -> Option<&'static Crew> {
    match id % KIND {
        0 => find(178),
        base => find(id).or_else(|| find(base)),
    }
}

const fn c(id: u32, icon: &'static str, ja: &'static str, en: &'static str) -> Crew {
    Crew { id, icon, ja, en }
}

pub static CREW: &[Crew] = &[
    c(200, "0091", "ピリカ(ミニ)", "Pilica (Mini)"),
    c(199, "0089", "ピリカ(サイハテ)", "Pilica (Saihate)"),
    c(1199, "0090", "ピリカ 別ver.(サイハテ)", "Pilica Alt (Saihate)"),
    c(196, "0087", "グリム・アロエ(QMA)", "Grim Aloe (QMA)"),
    c(1196, "0088", "グリム・アロエ 別ver.(QMA)", "Grim Aloe Alt (QMA)"),
    c(193, "0086", "Noisy.A", "Noisy.A"),
    c(192, "0085", "キサ=キジモト", "Kisa Kijimoto"),
    c(191, "0084", "火琉毘 煉", "Ren Hiryubi"),
    c(190, "0083", "ハーレクイン", "Harlequin"),
    c(189, "0082", "プロフェッサー識苑", "Professor Shion"),
    c(188, "0081", "シャトー・ロワーレ", "Chateau Loire"),
    c(187, "0080", "猫男爵ガンガラ卿", "Baron Gangara"),
    c(186, "0079", "椿", "Tsubaki"),
    c(185, "0078", "かなで(*Feels Seasickness...*)", "Kanade (*Feels Seasickness...*)"),
    c(184, "0077", "烈風刀・雷刀(ΣmbryØ)", "Left & Right (ΣmbryØ)"),
    c(183, "0076", "不知火フレア(ホロライブ)", "Shiranui Flare (hololive)"),
    c(182, "0074", "恋刃(KISKIL-LILLA)", "Konoha (KISKIL-LILLA)"),
    c(1182, "0075", "恋刃 別ver.(KISKIL-LILLA)", "Konoha Alt (KISKIL-LILLA)"),
    c(181, "0072", "グレイス(ミニ・BPLS5)", "Grace (Mini, BPLS5)"),
    c(180, "0073", "レイシス(ミニ・BPLS5)", "Rasis (Mini, BPLS5)"),
    c(179, "0071", "初音ミク", "Hatsune Miku"),
    c(178, "0070", "レイシス(∇)", "Rasis (∇)"),
    c(177, "0069", "グレイス(∇)", "Grace (∇)"),
    c(176, "0068", "璃音(ひまわり*パンチ)", "Rion (Himawari*Punch)"),
    c(175, "0067", "空澄セナ(ぶいすぽっ!)", "Asumi Sena (VSPO!)"),
    c(174, "0062", "花芽すみれ(ぶいすぽっ!)", "Kaga Sumire (VSPO!)"),
    c(173, "0063", "グレイス(コメブキ)", "Grace (Komebuki)"),
    c(1173, "0064", "グレイス 別ver.1(コメブキ)", "Grace Alt 1 (Komebuki)"),
    c(2173, "0065", "グレイス 別ver.2(コメブキ)", "Grace Alt 2 (Komebuki)"),
    c(3173, "0066", "グレイス 別ver.3(コメブキ)", "Grace Alt 3 (Komebuki)"),
    c(172, "0059", "いちか", "Ichika"),
    c(1172, "0060", "いちか 別ver.1", "Ichika Alt 1"),
    c(2172, "0061", "いちか 別ver.2", "Ichika Alt 2"),
    c(171, "0058", "まそれいしす", "Maso Rasis"),
    c(170, "0057", "胡桃のあ(ぶいすぽっ!)", "Kurumi Noah (VSPO!)"),
    c(169, "0056", "嬬武器烈風刀(ミニ)", "Left (Mini)"),
    c(168, "0055", "嬬武器雷刀(ミニ)", "Right (Mini)"),
    c(167, "0054", "兎田ぺこら(ホロライブ)", "Usada Pekora (hololive)"),
    c(166, "0053", "芽兎めう", "Meu Meu"),
    c(165, "0052", "雛&桃&蒼", "Hina, Momo & Ao"),
    c(164, "0051", "宝鐘マリン(ホロライブ)", "Houshou Marine (hololive)"),
    c(163, "0050", "ダクネス", "Darkness (KonoSuba)"),
    c(162, "0049", "めぐみん", "Megumin (KonoSuba)"),
    c(161, "0047", "ニアノア(EXCEED GEAR)", "Near & Noah (EXCEED GEAR)"),
    c(2161, "0048", "ニアノア 別ver.(EXCEED GEAR)", "Near & Noah Alt (EXCEED GEAR)"),
    c(160, "0046", "角巻わため(ホロライブ)", "Tsunomaki Watame (hololive)"),
    c(159, "0045", "グレイス(ミニ)", "Grace (Mini)"),
    c(152, "0044", "烈風刀(Hexathlon)", "Left (Hexathlon)"),
    c(151, "0043", "雷刀(Hexathlon)", "Right (Hexathlon)"),
    c(150, "0042", "レイシス(Hexathlon)", "Rasis (Hexathlon)"),
    c(149, "0041", "猫又おかゆ(ホロライブ)", "Nekomata Okayu (hololive)"),
    c(148, "0039", "オルトリンデ(Λkasha)", "Ortlinde (Λkasha)"),
    c(2148, "0040", "オルトリンデ 別ver.(Λkasha)", "Ortlinde Alt (Λkasha)"),
    c(147, "0038", "東雲心菜(バニー)", "Cocona Shinonome (Bunny)"),
    c(146, "0037", "東雲夏陽(バニー)", "Natsuhi Shinonome (Bunny)"),
    c(143, "0036", "白上フブキ(ホロライブ)", "Shirakami Fubuki (hololive)"),
    c(142, "0035", "野増菜かなで", "Kanade Nozomina"),
    // Same picture: only how she addresses the player changes ("onii-chan" or "onee-chan").
    c(2142, "0035", "野増菜かなで(お姉ちゃん)", "Kanade Nozomina (Onee-chan)"),
    c(141, "0034", "京終始果", "Haruka Kyobate"),
    c(140, "0033", "エミリア", "Emilia (Re:Zero)"),
    c(139, "0032", "レム", "Rem (Re:Zero)"),
    c(138, "0031", "つまぶき(setu-O)", "Tsumabuki (setu-O)"),
    c(137, "0030", "マキシマ", "Maxima"),
    c(136, "0029", "グレイス(SuddeИDeath)", "Grace (SuddeИDeath)"),
    c(134, "0028", "紅刃(EXCEED GEAR)", "Kureha (EXCEED GEAR)"),
    c(133, "0027", "レイシス(エナジー)", "Rasis (Energy)"),
    c(131, "0026", "アクア", "Aqua (KonoSuba)"),
    c(130, "0025", "オルトリンデ", "Ortlinde"),
    c(129, "0024", "グレイス(MixxioN)", "Grace (MixxioN)"),
    c(128, "0023", "レイシス&ミオン(Xronièr)", "Rasis & Mion (Xronièr)"),
    c(124, "0022", "氷雪ちゃん(クリスマス)", "Hiyuki-chan (Christmas)"),
    c(123, "0021", "鈴木ヒナ", "Suzuki Hina"),
    c(122, "0020", "田中ヒメ", "Tanaka Hime"),
    c(121, "0019", "カヲル&アシタ(ハロウィン)", "Kaworu & Ashita (Halloween)"),
    c(120, "0018", "ニアノア(ビーチサイド)", "Near & Noah (Beachside)"),
    c(119, "0017", "つまぶき", "Tsumabuki"),
    c(118, "0016", "グレイス(サングラス)", "Grace (Sunglasses)"),
    c(117, "0015", "グレイス(EXCEED GEAR)", "Grace (EXCEED GEAR)"),
    c(116, "0001", "グレイス(VIVID WAVE)", "Grace (VIVID WAVE)"),
    c(115, "o_0005", "レイシス(HEAVENLY HAVEN)", "Rasis (HEAVENLY HAVEN)"),
    c(114, "o_0001", "レイシス(クラシック)", "Rasis (Classic)"),
    c(113, "0014", "レイシス(EXCEED GEAR)", "Rasis (EXCEED GEAR)"),
    c(112, "0013", "恋刃(VIVID WAVE)", "Konoha (VIVID WAVE)"),
    c(109, "0012", "紅刃(666)", "Kureha (666)"),
    c(107, "0011", "東雲心菜(大人)", "Cocona Shinonome (Adult)"),
    c(106, "0010", "東雲夏陽(大人)", "Natsuhi Shinonome (Adult)"),
    c(105, "0009", "烈風刀(VIVID WAVE)", "Left (VIVID WAVE)"),
    c(104, "0008", "ナナ(VIVID WAVE)", "Nana (VIVID WAVE)"),
    c(103, "0007", "ニアノア(VIVID WAVE)", "Near & Noah (VIVID WAVE)"),
    c(102, "0006", "グレイス(浴衣)", "Grace (Yukata)"),
    c(101, "0005", "雷刀(VIVID WAVE)", "Right (VIVID WAVE)"),
    c(100, "0004", "博麗霊夢(VIVID WAVE)", "Reimu Hakurei (VIVID WAVE)"),
    c(96, "0003", "紅刃(VIVID WAVE)", "Kureha (VIVID WAVE)"),
    c(95, "0002", "レイシス(VIVID WAVE)", "Rasis (VIVID WAVE)"),
    c(93, "o_0029", "オルトリンデ(浴衣)", "Ortlinde (Yukata)"),
    c(88, "o_0010", "レイシス&因幡", "Rasis & Inaba"),
    c(86, "o_0034", "ナナ", "Nana"),
    c(84, "o_0035", "たま猫", "Tama-neko"),
    c(83, "o_0013", "グレイス(サンタ)", "Grace (Santa)"),
    c(82, "o_0032", "かなで(ハロウィン)", "Kanade (Halloween)"),
    c(81, "o_0030", "オルトリンデ(水着)", "Ortlinde (Swimsuit)"),
    c(80, "o_0026", "恋刃(浴衣)", "Konoha (Yukata)"),
    c(79, "o_0028", "氷雪ちゃん(水着)", "Hiyuki-chan (Swimsuit)"),
    c(78, "o_0039", "茉莉花", "Marika"),
    c(72, "o_0037", "霧雨魔理沙", "Marisa Kirisame"),
    c(70, "o_0009", "レイシス&グレイス(KAC)", "Rasis & Grace (KAC)"),
    c(68, "o_0040", "咲子", "Sakiko"),
    c(67, "o_0019", "ニアノア(KAC)", "Near & Noah (KAC)"),
    c(66, "o_0024", "紅刃(巫女)", "Kureha (Miko)"),
    c(65, "o_0008", "レイシス&グレイス", "Rasis & Grace"),
    c(59, "o_0012", "グレイス(GRAVITY WARS)", "Grace (GRAVITY WARS)"),
    c(56, "o_0027", "氷雪ちゃん", "Hiyuki-chan"),
    c(53, "o_0041", "いぶき", "Ibuki"),
    c(52, "o_0023", "紅刃(浴衣)", "Kureha (Yukata)"),
    c(51, "o_0011", "レイシス(フィギュア)", "Rasis (Figure)"),
    c(46, "o_0042", "凛", "Rin"),
    c(40, "o_0033", "ソウル", "Soul"),
    c(39, "o_0036", "ミツル", "Mitsuru"),
    c(36, "o_0044", "東雲心菜", "Cocona Shinonome"),
    c(35, "o_0045", "東雲夏陽", "Natsuhi Shinonome"),
    c(34, "o_0020", "マキシマ(GRAVITY WARS)", "Maxima (GRAVITY WARS)"),
    c(30, "o_0025", "恋刃", "Konoha"),
    c(29, "o_0018", "ニアノア(サンタ)", "Near & Noah (Santa)"),
    c(24, "o_0038", "博麗霊夢", "Reimu Hakurei"),
    c(19, "o_0043", "めう(軍服)", "Meu (Uniform)"),
    c(17, "o_0007", "レイシス(水着)", "Rasis (Swimsuit)"),
    c(10, "o_0031", "かなで", "Kanade"),
    c(8, "o_0004", "レイシス(浴衣)", "Rasis (Yukata)"),
    c(7, "o_0017", "ニアノア", "Near & Noah"),
    c(6, "o_0022", "紅刃", "Kureha"),
    c(4, "o_0002", "レイシス(バトル)", "Rasis (Battle)"),
    c(3, "o_0015", "烈風刀", "Left"),
    c(2, "o_0014", "雷刀", "Right"),
];
