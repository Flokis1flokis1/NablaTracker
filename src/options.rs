//! OPTIONS tab: the settings of the game's second screen (各種設定), saved by the game itself.
//!
//! Each option is one more slot of `custom::Look`, so it uses the same careful writing: backup,
//! check, and a queue while the game is open. The values were read from the game's own screen.

use crate::app::App;
use crate::custom::{self, Changes, Look, OPTIONS};
use crate::i18n::t;
use crate::pages::{columns, combo};
use crate::store::Derived;
use crate::tf;
use crate::theme::*;
use eframe::egui::{self, Align2, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, pos2, vec2};

pub const POSITION: usize = OPTIONS;
pub const GAUGE: usize = OPTIONS + 1;
pub const ARS: usize = OPTIONS + 2;
pub const MIRROR: usize = OPTIONS + 3;
pub const LINE_L: usize = OPTIONS + 4;
pub const LINE_R: usize = OPTIONS + 5;
pub const EARLY_LATE: usize = OPTIONS + 6;
pub const MS: usize = OPTIONS + 7;
pub const S_CRITICAL: usize = OPTIONS + 8;
pub const VALKYRIE: usize = OPTIONS + 9;
pub const VOICE: usize = OPTIONS + 10;
pub const COLORS: usize = OPTIONS + 11;
pub const BRIGHTNESS: usize = OPTIONS + 12;
pub const RANK: usize = OPTIONS + 13;
pub const SCORE: usize = OPTIONS + 14;
pub const TARGET: usize = OPTIONS + 15;
pub const BEST: usize = OPTIONS + 16;
/// The two timings go from 0 to 32; the game shows -16 to +16.
pub const SOUND: usize = OPTIONS + 17;
pub const DRAW: usize = OPTIONS + 18;
/// Lane speed × 100, or 0 when the game is not told to keep it.
pub const SPEED: usize = OPTIONS + 19;
pub const CHALLENGE: usize = OPTIONS + 20;
pub const COUNT: usize = 21;

pub const TIMING: u32 = 16;
const SPEED_MIN: u32 = 100;
const SPEED_MAX: u32 = 1000;

type Text = (&'static str, &'static str, &'static str);

struct Opt {
    slot: usize,
    /// The Japanese name is the one on the game's screen.
    name: Text,
    hint: Text,
    /// What to write, other values that mean the same, and the label.
    values: &'static [(u32, &'static [u32], Text)],
}

const fn same(s: &'static str) -> Text {
    (s, s, s)
}

const ON: Text = same("ON");
const OFF: Text = same("OFF");
const COLOR: &[(u32, &[u32], Text)] = &[
    (0, &[], ("AZUL", "BLUE", "BLUE")),
    (1, &[], ("VERMELHO", "RED", "RED")),
    (2, &[], ("VERDE", "GREEN", "GREEN")),
    (3, &[], ("AMARELO", "YELLOW", "YELLOW")),
];

const LIST: &[Opt] = &[
    Opt {
        slot: POSITION,
        name: ("POSIÇÃO DO JULGAMENTO", "JUDGMENT POSITION", "判定表示位置"),
        hint: (
            "Altura em que CRITICAL, NEAR e ERROR aparecem na pista.",
            "How high CRITICAL, NEAR and ERROR appear on the lane.",
            "レーン上の判定文字の高さです。",
        ),
        values: &[(2, &[], same("UPPER PLUS")), (1, &[], same("UPPER")), (0, &[], same("STANDARD")), (4, &[], same("LOWER")), (3, &[], OFF)],
    },
    Opt {
        slot: MS,
        name: ("DIFERENÇA EM ±ms", "±ms DISPLAY", "±ms判定表示"),
        hint: (
            "Mostra quantos milissegundos você errou. CRITICAL inclui CRITICAL e NEAR.",
            "Shows how many milliseconds you were off. CRITICAL includes CRITICAL and NEAR.",
            "ズレをミリ秒で表示します。",
        ),
        values: &[
            (2, &[], same("ALL")),
            (1, &[], ("CRITICAL OU PIOR", "CRITICAL OR WORSE", "CRITICAL以下")),
            (0, &[], ("NEAR OU PIOR", "NEAR OR WORSE", "NEAR以下")),
            (3, &[], OFF),
        ],
    },
    Opt {
        slot: EARLY_LATE,
        name: ("EARLY / LATE", "EARLY / LATE", "EARLY/LATE判定表示"),
        hint: (
            "Avisa se você apertou cedo ou tarde.",
            "Tells whether you pressed too early or too late.",
            "早い・遅いを表示します。",
        ),
        values: &[
            (1, &[], ("CRITICAL OU PIOR", "CRITICAL OR WORSE", "CRITICAL以下")),
            (0, &[], ("NEAR OU PIOR", "NEAR OR WORSE", "NEAR以下")),
            (2, &[], OFF),
        ],
    },
    Opt {
        slot: COLORS,
        name: ("TROCAR CORES EARLY/LATE", "SWAP EARLY/LATE COLORS", "EARLY/LATE表示色反転"),
        hint: (
            "OFF: EARLY rosa e LATE azul. ON: o contrário.",
            "OFF: EARLY pink and LATE blue. ON: the other way around.",
            "EARLYとLATEの色を入れ替えます。",
        ),
        values: &[(1, &[], ON), (2, &[0], OFF)],
    },
    Opt {
        slot: BRIGHTNESS,
        name: ("BRILHO DO FUNDO", "BACKGROUND BRIGHTNESS", "ゲーム背景明るさ調整"),
        hint: ("Brilho do fundo durante a música.", "How bright the background is during a song.", "プレー中の背景の明るさです。"),
        values: &[(0, &[], same("100%")), (1, &[], same("75%")), (2, &[], same("50%"))],
    },
    Opt {
        slot: MIRROR,
        name: ("RANDOM / MIRROR", "RANDOM / MIRROR", "ランダム・ミラー"),
        hint: ("Embaralha ou espelha as notas.", "Shuffles or mirrors the notes.", "譜面の配置を変更します。"),
        values: &[
            (0, &[], OFF),
            (1, &[], same("RANDOM")),
            (2, &[], same("MIRROR")),
            (3, &[], same("RANDOM + MIRROR")),
            (4, &[], same("S-RANDOM")),
        ],
    },
    Opt {
        slot: GAUGE,
        name: ("MEDIDOR", "GAUGE", "レートスタイル"),
        hint: (
            "EXCESSIVE RATE começa cheio e a música acaba se ele chegar a zero.",
            "EXCESSIVE RATE starts full and the song ends if it reaches zero.",
            "EXCESSIVE RATEは0%で終了します。",
        ),
        values: &[(0, &[], same("EFFECTIVE RATE")), (1, &[], same("EXCESSIVE RATE"))],
    },
    Opt {
        slot: ARS,
        name: ("ARS", "ARS", "ARS"),
        hint: (
            "Se o medidor difícil acabar, a música continua no normal. Não funciona no LIGHT START.",
            "If the hard gauge runs out, the song goes on with the normal one. Not available in LIGHT START.",
            "ゲージが0%になると通常ゲージで続行します。LIGHT STARTでは使えません。",
        ),
        values: &[(1, &[], ON), (0, &[], OFF)],
    },
    Opt {
        slot: LINE_L,
        name: ("LINHA DO VOL-L", "VOL-L LINE", "ラインカラー L"),
        hint: ("Cor da linha do botão giratório esquerdo.", "Color of the left knob's line.", "左つまみのラインの色です。"),
        values: COLOR,
    },
    Opt {
        slot: LINE_R,
        name: ("LINHA DO VOL-R", "VOL-R LINE", "ラインカラー R"),
        hint: ("Cor da linha do botão giratório direito.", "Color of the right knob's line.", "右つまみのラインの色です。"),
        values: COLOR,
    },
    Opt {
        slot: S_CRITICAL,
        name: ("S-CRITICAL", "S-CRITICAL", "S-CRITICAL"),
        hint: (
            "Mostra o CRITICAL mais preciso em separado. Não funciona no LIGHT START.",
            "Shows the most precise CRITICAL separately. Not available in LIGHT START.",
            "より正確なCRITICALを区別します。LIGHT STARTでは使えません。",
        ),
        values: &[(2, &[], ON), (1, &[0], OFF)],
    },
    Opt {
        slot: SCORE,
        name: ("PONTUAÇÃO", "SCORE STYLE", "スコア表示"),
        hint: ("EX SCORE só aparece com o S-CRITICAL ligado.", "EX SCORE needs S-CRITICAL to be on.", "EX SCOREはS-CRITICALがONのときだけ使えます。"),
        values: &[(1, &[0], same("NORMAL SCORE")), (2, &[], same("EX SCORE"))],
    },
    Opt {
        slot: VOICE,
        name: ("VOZ DO SISTEMA", "SYSTEM VOICE", "システムボイス"),
        hint: ("A navigator fala nos menus.", "The navigator talks in the menus.", "ナビゲーターのボイスです。"),
        values: &[(2, &[0], ON), (1, &[], OFF)],
    },
    Opt {
        slot: VALKYRIE,
        name: ("VALKYRIE EFFECT", "VALKYRIE EFFECT", "VALKYRIE EFFECT"),
        hint: ("Efeitos próprios do gabinete Valkyrie.", "Effects of the Valkyrie cabinet.", "Valkyrie modelの専用エフェクトです。"),
        values: &[(2, &[0], ON), (1, &[], OFF)],
    },
    Opt {
        slot: RANK,
        name: ("MOSTRAR COLOCAÇÃO", "SHOW RANKING", "順位表示"),
        hint: ("Sua colocação contra os adversários na música.", "Your place against the opponents during the song.", "プレー中の順位を表示します。"),
        values: &[(1, &[0], ON), (2, &[], OFF)],
    },
    Opt {
        slot: TARGET,
        name: ("SCORE ALVO", "TARGET SCORE", "ターゲットスコア"),
        hint: ("Com o que o seu score é comparado durante a música.", "What your score is compared with during the song.", "プレー中に比較するスコアです。"),
        values: &[
            (0, &[], ("ADVERSÁRIO", "OPPONENT", "マッチング相手")),
            (1, &[], ("SEU RECORDE", "YOUR BEST", "ベストスコア")),
            (2, &[], same("S")),
            (3, &[], same("AAA+")),
            (4, &[], same("AAA")),
        ],
    },
    Opt {
        slot: CHALLENGE,
        name: ("DESAFIO", "CHALLENGE", "チャレンジオプション"),
        hint: (
            "Encerra a música quando a meta não dá mais para alcançar. Só no PREMIUM TIME.",
            "Ends the song once the goal is out of reach. Only in PREMIUM TIME.",
            "目標を達成できなくなると演奏を終了します。プレミアムタイム限定です。",
        ),
        values: &[
            (0, &[], OFF),
            (6, &[], ("SCORE ALVO", "TARGET SCORE", "ターゲットスコアを参照")),
            (5, &[], same("PUC")),
            (4, &[], same("UC")),
        ],
    },
    Opt {
        slot: BEST,
        name: ("RECORDE MOSTRADO", "BEST SCORE SOURCE", "ベストスコア切替"),
        hint: (
            "De quais versões do jogo vem o recorde mostrado.",
            "Which versions of the game the best score comes from.",
            "表示するベストスコアの範囲です。",
        ),
        values: &[
            (1, &[], ("SÓ ESTA VERSÃO", "THIS VERSION ONLY", "最新バージョン")),
            (3, &[], ("TODA A SÉRIE", "WHOLE SERIES", "シリーズ全体")),
            (4, &[0], ("SÉRIE + KONASTE", "SERIES + KONASTE", "シリーズ全体(+コナステ)")),
        ],
    },
];

fn tr(x: Text) -> &'static str {
    t(x.0, x.1, x.2)
}

impl Opt {
    /// Position in `values` of what is saved.
    fn find(&self, v: u32) -> Option<usize> {
        self.values.iter().position(|(w, more, _)| *w == v || more.contains(&v))
    }
}

fn speed_text(v: u32) -> String {
    if v == 0 { OFF.0.to_owned() } else { format!("{:.2}", v as f32 / 100.0) }
}

fn timing_text(v: u32) -> String {
    let n = v as i32 - TIMING as i32;
    if n == 0 { "0".into() } else { format!("{n:+}") }
}

/// Card with its title; the control goes in the returned area.
fn frame(ui: &mut Ui, w: f32, h: f32, name: Text, hint: Text, was: Option<String>) -> Rect {
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let q = ui.painter();
    cut_rect(q, r, 10.0, PANEL, Stroke::new(1.0, if was.is_some() { LIME } else { LINE }));
    let x = r.left() + 12.0;
    let used = text_fit(q, pos2(x, r.top() + 16.0), Align2::LEFT_CENTER, tr(name), bold(13.0), TEXT, r.width() - 24.0);
    if let Some(was) = was {
        let s = tf!("no jogo: {}", "in game: {}", "現在: {}", was);
        text_fit(q, pos2(r.right() - 12.0, r.top() + 16.0), Align2::RIGHT_CENTER, &s, body(11.0), GOLD, (r.width() - used - 34.0).max(1.0));
    }
    let area = Rect::from_min_max(pos2(x, r.top() + 30.0), r.max - vec2(12.0, 10.0));
    let game = if name.2 == tr(name) { String::new() } else { format!("\n{}", name.2) };
    resp.on_hover_text(format!("{}{game}", tr(hint)));
    area
}

/// Draws in an area that is already reserved, without moving what comes next.
fn inside(ui: &mut Ui, area: Rect, slot: usize, add: impl FnOnce(&mut Ui)) {
    add(&mut ui.new_child(UiBuilder::new().max_rect(area).id_salt(slot)));
}

impl App {
    pub fn options(&mut self, ui: &mut Ui, d: &Derived) {
        let (refid, pending) = {
            let s = self.shared.store();
            (s.cfg.refid.clone(), s.cfg.pending.get(&s.cfg.refid).cloned().unwrap_or_default())
        };
        let look = d.profile.look;
        ui.horizontal(|ui| {
            let n = self.option_draft.len();
            let w = ui.available_width() - if n > 0 { 190.0 + 130.0 + 16.0 } else { 0.0 };
            ui.allocate_ui(vec2(w, 34.0), |ui| {
                heading(ui, t("SEGUNDA TELA", "SECOND SCREEN", "各種設定"), "");
            });
            if n > 0 {
                if tab(ui, &tf!("APLICAR ({})", "APPLY ({})", "適用 ({})", n), true, 190.0).clicked() {
                    let draft = std::mem::take(&mut self.option_draft);
                    self.queue(&refid, &look, draft);
                }
                if tab(ui, t("DESCARTAR", "DISCARD", "取り消し"), false, 130.0).clicked() {
                    self.option_draft.clear();
                }
            }
        });
        if !pending.is_empty() {
            self.pending_banner(ui, &refid, pending.len());
        }
        let note = t(
            "As mudanças valem a partir da próxima vez que você entrar no jogo com o cartão.",
            "Changes take effect the next time you card in.",
            "変更は次回のカード認証から反映されます。",
        );
        ui.label(egui::RichText::new(note).color(DIM));
        let draft = &mut self.option_draft;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - 12.0);
            sliders(ui, &look, &pending, draft);
            let (cols, w) = columns(ui, 250.0, 4);
            for row in LIST.chunks(cols) {
                ui.horizontal(|ui| {
                    for o in row {
                        choice(ui, w, o, &look, &pending, draft);
                    }
                });
            }
            ui.add_space(4.0);
        });
    }
}

/// Keeps the draft only when it differs from what is already saved or queued.
fn set(draft: &mut Changes, slot: usize, base: u32, v: u32) {
    if v == base {
        draft.remove(&slot);
    } else {
        draft.insert(slot, v);
    }
}

fn values(slot: usize, look: &Look, pending: &Changes, draft: &Changes) -> (u32, u32) {
    let base = pending.get(&slot).copied().unwrap_or(look[slot]);
    (base, draft.get(&slot).copied().unwrap_or(base))
}

fn choice(ui: &mut Ui, w: f32, o: &Opt, look: &Look, pending: &Changes, draft: &mut Changes) {
    let (base, now) = values(o.slot, look, pending, draft);
    let label = |i: Option<usize>| i.map_or("—", |i| tr(o.values[i].2));
    let old = o.find(now);
    let was = (old != o.find(look[o.slot])).then(|| label(o.find(look[o.slot])).to_owned());
    let area = frame(ui, w, 76.0, o.name, o.hint, was);
    let mut pick = old;
    inside(ui, area, o.slot, |ui| {
        if let [a, b] = o.values {
            ui.spacing_mut().item_spacing.x = 6.0;
            let w = ((area.width() - 6.0) / 2.0).floor();
            ui.horizontal(|ui| {
                for (i, v) in [a, b].into_iter().enumerate() {
                    if tab(ui, tr(v.2), old == Some(i), w).clicked() {
                        pick = Some(i);
                    }
                }
            });
        } else {
            ui.spacing_mut().interact_size.y = 32.0;
            let names: Vec<_> = (0..o.values.len()).map(|i| (Some(i), tr(o.values[i].2))).collect();
            combo(ui, "value", area.width(), &mut pick, &names);
        }
    });
    if let Some(i) = pick.filter(|_| pick != old) {
        // Going back to what was there must not count as a change.
        let v = if o.find(base) == Some(i) { base } else { o.values[i].0 };
        set(draft, o.slot, base, v);
    }
}

fn sliders(ui: &mut Ui, look: &Look, pending: &Changes, draft: &mut Changes) {
    let (cols, w) = columns(ui, 300.0, 3);
    let list = [SOUND, DRAW, SPEED];
    for row in list.chunks(cols) {
        ui.horizontal(|ui| {
            for &slot in row {
                let (name, hint): (Text, Text) = match slot {
                    SOUND => (
                        ("TEMPO DO SOM", "SOUND TIMING", "判定タイミング(音)"),
                        (
                            "Ajuste do julgamento em relação à música, de -16 a +16.",
                            "Judgment offset against the music, from -16 to +16.",
                            "音に対する判定の調整です(-16～+16)。",
                        ),
                    ),
                    DRAW => (
                        ("TEMPO DA IMAGEM", "VISUAL TIMING", "判定タイミング(描画)"),
                        (
                            "Ajuste das notas desenhadas em relação à música, de -16 a +16.",
                            "Offset of the drawn notes against the music, from -16 to +16.",
                            "描画に対する判定の調整です(-16～+16)。",
                        ),
                    ),
                    _ => (
                        ("VELOCIDADE DA PISTA", "LANE SPEED", "レーンスピード"),
                        (
                            "Velocidade com que você começa. Com SALVAR desligado o jogo começa em 1.00.",
                            "The speed you start with. With KEEP off the game starts at 1.00.",
                            "開始時の速度です。保存がOFFのときは1.00から始まります。",
                        ),
                    ),
                };
                let (base, now) = values(slot, look, pending, draft);
                let show = |v| if slot == SPEED { speed_text(v) } else { timing_text(v) };
                let was = (now != look[slot]).then(|| show(look[slot]));
                let area = frame(ui, w, 76.0, name, hint, was);
                let mut v = now;
                inside(ui, area, slot, |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.horizontal(|ui| {
                        let keep = if slot == SPEED { 96.0 } else { 0.0 };
                        let (lo, hi) = if slot == SPEED { (SPEED_MIN, SPEED_MAX) } else { (0, 2 * TIMING) };
                        let off = slot == SPEED && now == 0;
                        let shown = now.clamp(lo, hi);
                        let mut n = shown;
                        ui.add_enabled_ui(!off, |ui| {
                            if tab(ui, "−", false, 34.0).clicked() {
                                n = n.saturating_sub(1).max(lo);
                            }
                            ui.spacing_mut().slider_width = (area.width() - keep - 2.0 * 34.0 - 72.0 - 18.0).max(40.0);
                            ui.spacing_mut().interact_size = vec2(66.0, 32.0);
                            if slot == SPEED {
                                let mut x = n as f64 / 100.0;
                                ui.add(egui::Slider::new(&mut x, 1.0..=10.0).step_by(0.01).fixed_decimals(2));
                                n = (x * 100.0).round() as u32;
                            } else {
                                let mut x = n as i32 - TIMING as i32;
                                let format = |x: f64, _| timing_text((x + TIMING as f64) as u32);
                                ui.add(egui::Slider::new(&mut x, -(TIMING as i32)..=TIMING as i32).custom_formatter(format));
                                n = (x + TIMING as i32) as u32;
                            }
                            if tab(ui, "+", false, 34.0).clicked() {
                                n = (n + 1).min(hi);
                            }
                        });
                        if n != shown {
                            v = n;
                        }
                        if slot == SPEED && tab(ui, t("SALVAR", "KEEP", "保存"), !off, 90.0).clicked() {
                            v = match (off, look[slot]) {
                                (false, _) => 0,
                                (true, 0) => SPEED_MIN,
                                (true, old) => old,
                            };
                        }
                    });
                });
                if v != now {
                    set(draft, slot, base, v);
                }
            }
        });
    }
}

/// What each slot becomes in the save, beyond its main place: (list, position, value).
pub fn extra(slot: usize, v: u32) -> Option<(i64, usize, i64)> {
    let n = v as i64 - TIMING as i64;
    match slot {
        // The colors of EARLY and LATE are two fields, always different.
        COLORS => Some((1, 80, 3 - v as i64)),
        SOUND => Some((3, 7, n * 4)),
        DRAW => Some((3, 3, n * 2500)),
        _ => None,
    }
}

pub fn encode(slot: usize, v: u32) -> i64 {
    match slot {
        SOUND => v as i64 - TIMING as i64,
        DRAW => (v as i64 - TIMING as i64) * 4,
        _ => v as i64,
    }
}

pub fn decode(slot: usize, raw: i64) -> u32 {
    let timing = |n: i64| (n.clamp(-(TIMING as i64), TIMING as i64) + TIMING as i64) as u32;
    match slot {
        SOUND => timing(raw),
        DRAW => timing(raw / 4),
        SPEED if raw > 0 => (raw as u32).clamp(SPEED_MIN, SPEED_MAX),
        _ => raw.clamp(0, u32::MAX as i64) as u32,
    }
}

/// Where the main value of each option lives.
pub fn place(slot: usize) -> custom::Place {
    use custom::Place::{Param, Profile};
    match slot {
        POSITION => Profile("earlyLateDisp"),
        GAUGE => Profile("gaugeOption"),
        ARS => Profile("arsOption"),
        MIRROR => Profile("notesOption"),
        LINE_L => Profile("effCLeft"),
        LINE_R => Profile("effCRight"),
        EARLY_LATE => Param(1, 56),
        MS => Param(1, 57),
        S_CRITICAL => Param(1, 64),
        VALKYRIE => Param(1, 65),
        VOICE => Param(1, 67),
        COLORS => Param(1, 79),
        BRIGHTNESS => Param(1, 81),
        RANK => Param(1, 85),
        SCORE => Param(1, 86),
        TARGET => Param(1, 103),
        BEST => Param(1, 116),
        CHALLENGE => Param(1, 53),
        SPEED => Param(3, 2),
        SOUND => Param(3, 4),
        _ => Param(3, 6),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slot_has_one_card_and_one_place() {
        let mut slots: Vec<usize> = LIST.iter().map(|o| o.slot).chain([SOUND, DRAW, SPEED]).collect();
        slots.sort();
        assert_eq!(slots, (OPTIONS..OPTIONS + COUNT).collect::<Vec<_>>());
        let mut places: Vec<String> = slots.iter().map(|s| format!("{:?}", place(*s))).collect();
        places.sort();
        places.dedup();
        assert_eq!(places.len(), COUNT);
        for o in LIST {
            // No value may belong to two choices, or the screen would show the wrong one.
            let mut all: Vec<u32> = o.values.iter().flat_map(|v| v.1.iter().copied().chain([v.0])).collect();
            let n = all.len();
            all.sort();
            all.dedup();
            assert_eq!(all.len(), n, "{}", o.name.1);
            // An untouched save (all zeros) always means something.
            assert!(o.find(0).is_some(), "{}", o.name.1);
        }
    }

    #[test]
    fn timings_and_speed_survive_the_round_trip() {
        for v in 0..=2 * TIMING {
            assert_eq!((decode(SOUND, encode(SOUND, v)), decode(DRAW, encode(DRAW, v))), (v, v));
        }
        assert_eq!((encode(DRAW, 27), extra(DRAW, 27), extra(SOUND, 13)), (44, Some((3, 3, 27500)), Some((3, 7, -12))));
        assert_eq!((decode(SPEED, 0), decode(SPEED, 614), decode(SPEED, 9999)), (0, 614, 1000));
        assert_eq!((speed_text(614), speed_text(0), timing_text(13), timing_text(27)), ("6.14".into(), "OFF".into(), "-3".into(), "+11".into()));
    }
}
