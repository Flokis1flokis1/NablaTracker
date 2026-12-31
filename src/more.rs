//! FOR YOU, TRAINING and LOOK tabs.

use crate::app::App;
use crate::coach::{self, Axis, Change, Focus, Goal, Near, Reason, Rec, What};
use crate::custom::{self, Choice, Options};
use crate::game::{Game, RADAR, fmt_level};
use crate::i18n::{self, t};
use crate::pages::{clickable, columns, signed_vf};
use crate::period::{Period, Span};
use crate::procs::Busy;
use crate::store::{ChartKey, Derived, local};
use crate::tf;
use crate::theme::*;
use chrono::Local;
use eframe::egui::{self, Align2, Color32, Rect, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2};
use std::sync::atomic::Ordering;

const MONTH: i64 = 30 * 86_400_000;
const PAGE: usize = 8;

fn para(ui: &mut Ui, s: impl Into<String>, color: Color32) {
    ui.add(egui::Label::new(RichText::new(s).font(body(13.0)).color(color)).wrap());
}

fn plays(n: u32) -> String {
    if n == 1 { t("1 jogada", "1 play", "1プレー").into() } else { tf!("{} jogadas", "{} plays", "{}プレー", n) }
}

fn why(g: &Game, r: &Reason) -> String {
    match r {
        Reason::Artist(a, n) => tf!(
            "Você já jogou {1} músicas de {0}",
            "You have played {1} songs by {0}",
            "{0}の曲を{1}曲プレー済み",
            a,
            n
        ),
        Reason::Effector(e) => {
            tf!("Chart de {}, que você joga bastante", "Chart by {}, whose charts you play a lot", "よくプレーする{}の譜面", e)
        }
        Reason::Like(k) => {
            let name = g.song(k.0).map_or("—", |s| &s.title);
            tf!("Chart parecido com {}", "Similar chart to {}", "{}に似た譜面", name)
        }
        Reason::Axis(a, v, p) => tf!(
            "{} {}: mais que {}% dos charts deste nível",
            "{} {}: higher than {}% of charts at this level",
            "{} {}: 同レベル譜面の{}%より高い",
            RADAR[*a],
            v,
            p
        ),
        Reason::Level => t(
            "Chart equilibrado, bom para entrar neste nível",
            "Balanced chart, good for getting into this level",
            "バランスの良い、このレベルの入門向け譜面",
        )
        .into(),
    }
}

/// What each radar characteristic measures and how to practice it.
fn axis_tip(a: usize) -> &'static str {
    match a {
        0 => t(
            "NOTES mede a quantidade de notas. Treine resistência: mantenha o ritmo sem acelerar e escolha uma velocidade em que consiga ler tudo.",
            "NOTES measures how many notes there are. Train stamina: keep a steady rhythm and pick a speed at which you can read everything.",
            "NOTESはノーツ量です。一定のリズムを保ち、読みやすい速度で体力をつけましょう。",
        ),
        1 => t(
            "PEAK mede o trecho mais denso. Pratique rajadas curtas e rápidas, sem travar as mãos.",
            "PEAK measures the densest section. Practice short fast bursts while keeping your hands loose.",
            "PEAKは最も密度の高い部分です。力まずに短い高速配置を練習しましょう。",
        ),
        2 => t(
            "TSUMAMI mede o uso dos knobs. Siga os lasers com movimentos curtos e acerte os giros secos (slams) no tempo da música.",
            "TSUMAMI measures knob usage. Follow the lasers with small movements and hit the slams on the beat.",
            "TSUMAMIはつまみの量です。小さな動きでレーザーを追い、直角をリズムに合わせましょう。",
        ),
        3 => t(
            "TRICKY mede truques: mudanças de velocidade, giros de tela e padrões irregulares. Repetir o mesmo chart ajuda a decorar os trechos.",
            "TRICKY measures gimmicks: speed changes, screen spins and irregular patterns. Repeating the same chart helps you memorize them.",
            "TRICKYは速度変化や画面回転、変則配置です。同じ譜面を繰り返して覚えましょう。",
        ),
        4 => t(
            "HAND-TRIP mede o quanto as mãos trocam de lado. Decida antes qual mão cobre cada trecho e treine as trocas devagar.",
            "HAND-TRIP measures how much your hands swap sides. Decide beforehand which hand covers each section and practice the swaps slowly.",
            "HAND-TRIPは手の移動量です。どちらの手で取るかを先に決め、移動をゆっくり練習しましょう。",
        ),
        _ => t(
            "ONE-HAND mede notas tocadas com uma mão enquanto a outra está no knob. Treine a mão que você usa menos.",
            "ONE-HAND measures notes hit with one hand while the other holds a knob. Train the hand you use less.",
            "ONE-HANDは片手でつまみを操作しながらの片手処理です。苦手な方の手を練習しましょう。",
        ),
    }
}

/// Title and value text of each change of the week.
fn change_text(c: &Change) -> (String, String, String) {
    let n = |v: f32| thousands(v.round().max(0.0) as u64);
    let pct = |v: f32| format!("{v:.0}%");
    let (label, now, old) = match c.what {
        What::VolforceGain => (
            t("Ganho de VOLFORCE", "VOLFORCE gain", "VOLFORCE増加").into(),
            signed_vf(c.now as i64),
            signed_vf(c.before as i64),
        ),
        What::Plays => (t("Jogadas", "Plays", "プレー数").into(), n(c.now), n(c.before)),
        What::Days => (t("Dias jogados", "Days played", "プレー日数").into(), n(c.now), n(c.before)),
        What::Records => (t("Recordes superados", "New bests", "自己ベスト更新").into(), n(c.now), n(c.before)),
        What::NewClears => (t("Charts completados pela primeira vez", "First clears", "新規クリア").into(), n(c.now), n(c.before)),
        What::NewUc => (t("Ultimate Chains novas", "New Ultimate Chains", "新規UC").into(), n(c.now), n(c.before)),
        What::NewS => (t("Grades S novas", "New S grades", "新規S").into(), n(c.now), n(c.before)),
        What::Axis(a) => (
            tf!("Resultado em charts de {}", "Results on {} charts", "{}譜面の成績", RADAR[a]),
            n(c.now + 50.0),
            n(c.before + 50.0),
        ),
        What::Level(l) => (
            tf!("Charts completados no nível {}", "Clear rate at level {}", "レベル{}のクリア率", l),
            pct(c.now),
            pct(c.before),
        ),
    };
    (label, now, tf!("antes {}", "was {}", "以前 {}", old))
}

fn change_hint(w: What) -> &'static str {
    match w {
        What::Axis(_) => t(
            "De 0 a 100: a posição dos seus resultados entre todos os seus charts do mesmo nível. 50 é o seu normal. Comparado com as quatro semanas anteriores.",
            "From 0 to 100: where your results rank among all your charts of the same level. 50 is your usual. Compared with the previous four weeks.",
            "0～100: 同レベルの自分の全譜面中での順位。50が普段の水準。直前4週間との比較です。",
        ),
        What::Level(_) => t(
            "Dos charts deste nível jogados na semana, quantos você já completou. Comparado com as quatro semanas anteriores.",
            "Of the charts at this level played this week, how many you have cleared. Compared with the previous four weeks.",
            "今週プレーしたこのレベルの譜面のうちクリア済みの割合。直前4週間との比較です。",
        ),
        _ => t("Comparado com a semana anterior.", "Compared with the previous week.", "前週との比較です。"),
    }
}

fn change_card(ui: &mut Ui, title: &str, color: Color32, items: &[Change], none: &str) {
    egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).inner_margin(14.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).font(display(13.0)).color(color));
        if items.is_empty() {
            para(ui, none, DIM);
        }
        for c in items {
            let (label, now, old) = change_text(c);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
            let q = ui.painter();
            let y = r.center().y;
            let o = text(q, pos2(r.right(), y), Align2::RIGHT_CENTER, old, body(12.0), DIM);
            let n = text(q, pos2(o.left() - 8.0, y), Align2::RIGHT_CENTER, now, bold(14.0), color);
            text_fit(q, pos2(r.left(), y), Align2::LEFT_CENTER, &label, body(13.0), TEXT, n.left() - r.left() - 10.0);
            resp.on_hover_text(change_hint(c.what));
        }
    });
}

/// Bar: % of charts cleared; tick: what is normal for the player at the same levels.
fn axis_row(ui: &mut Ui, a: &Axis, weak: bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let q = ui.painter();
    let y = r.center().y;
    text(q, pos2(r.left(), y), Align2::LEFT_CENTER, RADAR[a.axis], bold(13.0), if weak { WARN } else { TEXT });
    let bar = Rect::from_min_max(pos2(r.left() + 104.0, y - 5.0), pos2((r.right() - 236.0).max(r.left() + 150.0), y + 5.0));
    q.rect_filled(bar, 2.0, PANEL_HI);
    if a.charts == 0 {
        text(q, pos2(r.right(), y), Align2::RIGHT_CENTER, t("nenhum chart jogado", "no charts played", "プレー譜面なし"), body(12.0), DIM);
        return;
    }
    let at = |v: f32| bar.left() + bar.width() * (v / 100.0).clamp(0.0, 1.0);
    q.rect_filled(Rect::from_min_max(bar.min, pos2(at(a.clear), bar.bottom())), 2.0, if weak { WARN } else { LIME });
    let x = at(a.usual);
    q.rect_filled(Rect::from_min_max(pos2(x - 1.5, bar.top() - 5.0), pos2(x + 1.5, bar.bottom() + 5.0)), 0.0, TEXT);
    let s = tf!("{:.0}%, seu normal é {:.0}%", "{:.0}%, your usual is {:.0}%", "{:.0}%(普段 {:.0}%)", a.clear, a.usual);
    text(q, pos2(r.right(), y), Align2::RIGHT_CENTER, s, body(12.5), if weak { TEXT } else { DIM });
    resp.on_hover_text(tf!(
        "{} charts jogados em que {} é forte.\n{}",
        "{} charts played where {} is strong.\n{}",
        "{}譜面({}が高い譜面)\n{}",
        a.charts,
        RADAR[a.axis],
        axis_tip(a.axis)
    ));
}

impl App {
    /// Row with jacket, song, difficulty and a reason; clicking opens the song.
    fn song_line(&mut self, ui: &mut Ui, g: &Game, key: ChartKey, note: &str, side: (&str, Color32), best: Option<u32>) {
        let Some((s, c)) = g.song(key.0).and_then(|s| Some((s, s.chart(key.1)?))) else { return };
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::click());
        if !ui.is_rect_visible(r) {
            return;
        }
        let resp = clickable(resp, &s.title);
        let img = self.jacket(s.jacket("_s"), 108);
        let q = ui.painter();
        let hot = resp.hovered() || resp.has_focus();
        cut_rect(q, r, 9.0, if hot { PANEL_HI } else { PANEL }, Stroke::new(1.0, if hot { LIME } else { LINE }));
        frame_image(q, img.as_ref(), &self.skin, Rect::from_min_size(r.min + vec2(10.0, 6.0), vec2(54.0, 54.0)));
        let badge = Rect::from_min_size(pos2(r.right() - 102.0, r.top() + 9.0), vec2(90.0, 23.0));
        self.skin.badge(q, badge, c.key, c.level);
        let mut edge = badge.left();
        let foot = pos2(r.right() - 12.0, r.bottom() - 9.0);
        if side.0.is_empty() {
            match best {
                Some(b) => score(q, foot, 17.0, b),
                None => {
                    text(q, foot, Align2::RIGHT_BOTTOM, t("nunca jogada", "never played", "未プレー"), body(12.0), DIM);
                }
            }
        } else {
            edge = edge.min(text(q, foot, Align2::RIGHT_BOTTOM, side.0, bold(13.0), side.1).left());
        }
        let x = r.left() + 74.0;
        let w = edge - 12.0 - x;
        text_fit(q, pos2(x, r.top() + 7.0), Align2::LEFT_TOP, &s.title, bold(14.5), TEXT, w);
        text_fit(q, pos2(x, r.top() + 28.0), Align2::LEFT_TOP, &s.artist, body(12.0), DIM, w);
        text_fit(q, pos2(x, r.bottom() - 6.0), Align2::LEFT_BOTTOM, note, body(12.0), LIME, w);
        if resp.on_hover_text(note).clicked() {
            self.open_song(key);
        }
    }

    /// List in one or two columns, depending on the width.
    fn lines<T>(&mut self, ui: &mut Ui, items: &[T], mut f: impl FnMut(&mut Self, &mut Ui, usize, &T)) {
        let (cols, w) = columns(ui, 440.0, 2);
        for (row, chunk) in items.chunks(cols).enumerate() {
            ui.horizontal(|ui| {
                for (i, x) in chunk.iter().enumerate() {
                    ui.allocate_ui(vec2(w, 66.0), |ui| {
                        ui.set_width(w);
                        f(self, ui, row * cols + i, x);
                    });
                }
            });
        }
    }

    fn recs(&mut self, ui: &mut Ui, g: &Game, d: &Derived, recs: &[Rec]) {
        self.lines(ui, recs, |a, ui, _, r| {
            let best = d.best.get(&r.key).map(|b| b.score);
            a.song_line(ui, g, r.key, &why(g, &r.reason), ("", DIM), best);
        });
    }

    pub fn discover(&mut self, ui: &mut Ui, g: &Game, d: &Derived) {
        ui.painter().rect_filled(ui.max_rect().expand(8.0), 0.0, BG.gamma_multiply(0.82));
        if d.plays.is_empty() {
            para(ui, t("Jogue algumas músicas primeiro: as sugestões vêm do seu histórico.", "Play a few songs first: suggestions come from your history.", "まず何曲かプレーしてください。履歴をもとにおすすめを表示します。"), DIM);
            return;
        }
        let ptr: *const Derived = d;
        let now = Local::now().timestamp_millis();
        let most = match self.most.take() {
            Some(m) if m.0 == ptr && m.1 == self.most_recent => m,
            _ => {
                let from = if self.most_recent { now - MONTH } else { 0 };
                let mut v = coach::most_played(d, from, i64::MAX);
                v.truncate(12);
                (ptr, self.most_recent, v)
            }
        };
        let taste = match self.taste.take() {
            Some(x) if x.0 == ptr => x,
            _ => {
                self.rec_page = 0;
                (ptr, coach::taste(g, d, now))
            }
        };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            heading(ui, t("MAIS JOGADAS", "MOST PLAYED", "よくプレーする曲"), "");
            ui.horizontal(|ui| {
                for (r, l) in [(false, t("DESDE O INÍCIO", "ALL TIME", "全期間")), (true, t("ÚLTIMOS 30 DIAS", "LAST 30 DAYS", "直近30日"))] {
                    if tab(ui, l, self.most_recent == r, 170.0).clicked() {
                        self.most_recent = r;
                    }
                }
            });
            para(
                ui,
                t(
                    "O Asphyxia não conta jogadas: antes do tracker, ele só guardava a primeira e a última de cada chart. Por isso os números antigos são o mínimo; daqui em diante cada jogada é contada.",
                    "Asphyxia does not count plays: before the tracker it only kept the first and last play of each chart. Older numbers are therefore a minimum; from now on every play is counted.",
                    "Asphyxiaはプレー回数を記録しません。導入前は各譜面の初回と最終プレーのみのため、過去の数値は最低値です。今後は毎回カウントします。",
                ),
                DIM,
            );
            if most.2.is_empty() {
                para(ui, t("Nenhuma jogada nos últimos 30 dias.", "No plays in the last 30 days.", "直近30日のプレーはありません。"), DIM);
            }
            self.lines(ui, &most.2, |a, ui, i, m| {
                let days = if m.days == 1 { t("1 dia", "1 day", "1日").to_owned() } else { tf!("{} dias", "{} days", "{}日", m.days) };
                let note = tf!("{}º  ·  em {}  ·  última em {}", "#{}  ·  on {}  ·  last on {}", "{}位  ·  {}  ·  最終 {}", i + 1, days, i18n::date(m.last));
                a.song_line(ui, g, m.key, &note, (&plays(m.plays), GOLD), None);
            });

            ui.add_space(6.0);
            let (lo, hi) = taste.1.levels;
            heading(ui, t("RECOMENDADAS PARA VOCÊ", "RECOMMENDED FOR YOU", "あなたへのおすすめ"), t("músicas que você nunca jogou", "songs you have never played", "未プレーの曲"));
            let arts: Vec<String> = taste.1.artists.iter().map(|a| format!("{} ({})", a.0, a.1)).collect();
            para(
                ui,
                tf!(
                    "Baseado no que você mais joga: níveis {} a {}; artistas {}.",
                    "Based on what you play most: levels {} to {}; artists {}.",
                    "よくプレーする傾向: レベル{}～{}、アーティスト {}",
                    fmt_level(lo),
                    fmt_level(hi),
                    if arts.is_empty() { "—".to_owned() } else { arts.join(", ") }
                ),
                DIM,
            );
            let pages = taste.1.recs.len().div_ceil(PAGE).max(1);
            let from = (self.rec_page % pages) * PAGE;
            let shown = &taste.1.recs[from.min(taste.1.recs.len())..(from + PAGE).min(taste.1.recs.len())];
            self.recs(ui, g, d, shown);
            if pages > 1 && tab(ui, t("OUTRAS SUGESTÕES", "MORE SUGGESTIONS", "ほかのおすすめ"), false, 220.0).clicked() {
                self.rec_page += 1;
            }
            ui.add_space(12.0);
        });
        self.most = Some(most);
        self.taste = Some(taste);
    }

    pub fn coach(&mut self, ui: &mut Ui, g: &Game, d: &Derived) {
        ui.painter().rect_filled(ui.max_rect().expand(8.0), 0.0, BG.gamma_multiply(0.82));
        if d.plays.is_empty() {
            para(ui, t("Jogue algumas músicas primeiro: a análise vem do seu histórico.", "Play a few songs first: the analysis comes from your history.", "まず何曲かプレーしてください。履歴をもとに分析します。"), DIM);
            return;
        }
        let today = Local::now().date_naive();
        let since = d.first_time().map_or(today, |x| local(x).date_naive());
        let per = Period::new(Span::Week, self.week, since);
        let (from, to) = per.range();
        ui.horizontal(|ui| {
            ui.add_enabled_ui(per.first > since, |ui| {
                if tab(ui, "◀", false, 40.0).on_hover_text(t("Semana anterior", "Previous week", "前の週")).clicked() {
                    self.week = per.step(true);
                }
            });
            ui.add_sized(vec2(270.0, 34.0), egui::Label::new(RichText::new(per.title()).font(bold(15.0))));
            ui.add_enabled_ui(per.next <= today, |ui| {
                if tab(ui, "▶", false, 40.0).on_hover_text(t("Próxima semana", "Next week", "次の週")).clicked() {
                    self.week = per.step(false);
                }
            });
        });
        let ptr: *const Derived = d;
        let rep = match self.report.take() {
            Some(r) if r.0 == ptr && r.1 == per.first => r,
            _ => (ptr, per.first, coach::report(g, d, from, to, Local::now().timestamp_millis())),
        };
        let r = &rep.2;
        #[allow(unused_mut)]
        let mut sa = ScrollArea::vertical().id_salt(("treino", from)).auto_shrink(false);
        #[cfg(feature = "shots")]
        if self.scroll_end {
            sa = sa.vertical_scroll_offset(1150.0);
        }
        sa.show(ui, |ui| {
            if r.partial {
                para(ui, t("A semana ainda não acabou: a comparação usa o mesmo trecho da semana anterior.", "This week is not over yet: it is compared with the same part of the previous week.", "今週はまだ途中のため、前週の同じ期間と比較しています。"), DIM);
            }
            if d.between(from, to).is_empty() {
                para(ui, t("Nenhuma jogada nesta semana.", "No plays this week.", "この週のプレーはありません。"), TEXT);
            }
            let up = (t("MELHOROU", "IMPROVED", "良くなった点"), LIME, &r.better, t("Nada subiu em relação à semana anterior.", "Nothing went up compared with the previous week.", "前週より良くなった項目はありません。"));
            let down = (t("PIOROU", "WORSENED", "悪くなった点"), WARN, &r.worse, t("Nada piorou. Continue assim!", "Nothing got worse. Keep it up!", "悪くなった項目はありません。この調子で!"));
            if ui.available_width() > 640.0 {
                ui.columns(2, |c| {
                    change_card(&mut c[0], up.0, up.1, up.2, up.3);
                    change_card(&mut c[1], down.0, down.1, down.2, down.3);
                });
            } else {
                change_card(ui, up.0, up.1, up.2, up.3);
                change_card(ui, down.0, down.1, down.2, down.3);
            }
            if from < d.since {
                para(ui, t("Semanas antes da instalação do tracker são aproximadas: o Asphyxia só guardava a primeira e a última jogada de cada chart.", "Weeks before the tracker was installed are approximate: Asphyxia only kept the first and last play of each chart.", "トラッカー導入前の週は概算です。Asphyxiaは各譜面の初回と最終プレーしか保存していません。"), DIM);
            }
            if !r.best.is_empty() {
                ui.add_space(4.0);
                heading(ui, t("MAIORES SALTOS", "BIGGEST JUMPS", "大きく伸びた譜面"), t("recordes que mais subiram na semana", "bests that rose the most this week", "今週最も伸びた自己ベスト"));
                for p in &r.best {
                    self.play_row(ui, g, p);
                }
            }
            if !r.stuck.is_empty() {
                ui.add_space(4.0);
                heading(ui, t("TRAVOU AQUI", "GOT STUCK HERE", "伸び悩んだ譜面"), t("tentativas sem superar o seu recorde", "attempts that did not beat your best", "自己ベストを更新できなかった譜面"));
                self.lines(ui, &r.stuck, |a, ui, _, (k, n)| {
                    let note = tf!("{} tentativas sem recorde", "{} attempts with no new best", "{}回挑戦、更新なし", n);
                    a.song_line(ui, g, *k, &note, ("", DIM), d.best.get(k).map(|b| b.score));
                });
            }

            ui.add_space(4.0);
            heading(ui, t("SEUS PONTOS FORTES E FRACOS", "YOUR STRENGTHS AND WEAKNESSES", "得意・苦手"), &tf!("todos os seus charts perto do nível {}", "all your charts around level {}", "レベル{}前後の全譜面", r.zone));
            let weak: Vec<usize> = r.focus.iter().filter_map(|f| if let Focus::Axis(a) = &f.0 { Some(a.axis) } else { None }).collect();
            egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).inner_margin(14.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                para(ui, t("Quanto você completa dos charts em que cada característica é forte. O traço branco é o seu normal nesses níveis; em laranja, o que mais precisa de treino.", "How many charts you clear when each trait is strong. The white mark is your usual at those levels; in orange, what needs the most training.", "各要素が高い譜面のクリア率。白い線は同レベルでの普段の水準、オレンジは特に練習が必要な要素です。"), DIM);
                for a in &r.axes {
                    axis_row(ui, a, weak.contains(&a.axis));
                }
            });
            if let Some(v) = r.rates {
                let low = v.iter().copied().fold(f32::MAX, f32::min);
                let w = ((ui.available_width() - 16.0) / 3.0).floor();
                ui.horizontal(|ui| {
                    let names = [t("Precisão nos botões", "Button accuracy", "ボタン精度"), t("Precisão nas notas longas", "Long note accuracy", "ロング精度"), t("Precisão nos knobs", "Knob accuracy", "つまみ精度")];
                    for (l, x) in names.into_iter().zip(v) {
                        // Only highlights the weak point when the three are not tied.
                        let note = (x == low && v.iter().any(|y| y - low >= 0.1)).then(|| (t("é a sua mais baixa", "your lowest", "最も低い").to_owned(), false));
                        tile(ui, vec2(w, 82.0), l, &format!("{x:.1} / 10"), note, t("Média nos charts que você completou perto do seu nível.", "Average on the charts you cleared around your level.", "自分のレベル前後でクリアした譜面の平均です。"));
                    }
                });
            }

            ui.add_space(4.0);
            heading(ui, t("O QUE TREINAR AGORA", "WHAT TO TRAIN NOW", "今取り組むこと"), "");
            if r.focus.is_empty() {
                para(ui, t("Ainda não há charts suficientes perto do seu nível para apontar um ponto fraco.", "There are not enough charts around your level yet to point out a weakness.", "苦手を判定するための譜面数がまだ足りません。"), DIM);
            }
            for (i, (f, recs)) in r.focus.iter().enumerate() {
                let (title, tip) = match f {
                    Focus::Axis(a) => (
                        tf!("{}. Melhorar em {}", "{}. Get better at {}", "{}. {}を鍛える", i + 1, RADAR[a.axis]),
                        tf!(
                            "Você completa {:.0}% dos charts assim; o seu normal nesses níveis é {:.0}%. {}",
                            "You clear {:.0}% of these charts; your usual at those levels is {:.0}%. {}",
                            "クリア率{:.0}%(普段は{:.0}%)。{}",
                            a.clear,
                            a.usual,
                            axis_tip(a.axis)
                        ),
                    ),
                    Focus::Level(l, now, next) => (
                        tf!("{}. Subir para o nível {}", "{}. Move up to level {}", "{}. レベル{}に挑戦", i + 1, l + 1),
                        tf!(
                            "Você completa {:.0}% dos charts de nível {} que jogou e {:.0}% dos de nível {}. Estes são os mais acessíveis do próximo nível.",
                            "You clear {:.0}% of the level {} charts you played and {:.0}% of the level {} ones. These are the most approachable of the next level.",
                            "レベル{1}のクリア率は{0:.0}%、レベル{3}は{2:.0}%。次のレベルで取り組みやすい譜面です。",
                            now,
                            l,
                            next,
                            l + 1
                        ),
                    ),
                };
                ui.label(RichText::new(title).font(bold(16.0)).color(LIME));
                para(ui, tip, TEXT);
                self.recs(ui, g, d, recs);
                ui.add_space(6.0);
            }
            if !r.near.is_empty() {
                heading(ui, t("VOLFORCE MAIS PERTO", "CLOSEST VOLFORCE", "VOLFORCEを上げやすい譜面"), t("pequenos avanços que sobem o seu total", "small steps that raise your total", "少しの更新で合計が上がる譜面"));
                self.lines(ui, &r.near, |a, ui, _, n: &Near| {
                    const GRADES: [&str; 11] = ["—", "D", "C", "B", "A", "A+", "AA", "AA+", "AAA", "AAA+", "S"];
                    let note = match n.goal {
                        Goal::Grade(k, gap) => tf!("Faltam {} pontos para a grade {}", "{} points to grade {}", "あと{}点でグレード{}", thousands(gap as u64), GRADES[k as usize]),
                        Goal::Clear(2) => t("Falta completar a música", "Just needs a clear", "クリアすれば上がります").into(),
                        Goal::Clear(6) => t("Falta o Perfect", "Just needs a Perfect", "PUCで上がります").into(),
                        Goal::Clear(_) => t("Falta a Ultimate Chain", "Just needs an Ultimate Chain", "UCで上がります").into(),
                    };
                    a.song_line(ui, g, n.key, &note, (&signed_vf(n.gain as i64), GOLD), None);
                });
            }
            ui.add_space(12.0);
        });
        self.report = Some(rep);
    }

    pub fn look(&mut self, ui: &mut Ui, g: &Game, d: &Derived) {
        let (refid, pending) = {
            let s = self.shared.store();
            (s.cfg.refid.clone(), s.cfg.pending.get(&s.cfg.refid).cloned().unwrap_or_default())
        };
        let opts = match self.custom.take() {
            Some(o) if o.0 == i18n::lang() => o,
            _ => (i18n::lang(), Options::load(g, &refid)),
        };
        let mut look = d.profile.look;
        if look[custom::CREW] == 0 {
            look[custom::CREW] = 178;
        }

        let names = [
            "NAVIGATOR",
            "APPEAL CARD",
            t("TÍTULO", "TITLE", "称号"),
            t("MOLDURA", "FRAME", "フレーム"),
            "NEMSYS",
            t("FUNDO DA TELA 2", "SUB SCREEN", "サブ背景"),
            t("FUNDO DO MENU", "MENU BG", "システム背景"),
            t("MÚSICA DO MENU", "MENU BGM", "システムBGM"),
            t("CARIMBOS", "STAMPS", "スタンプ"),
        ];
        let (cols, w) = columns(ui, 150.0, 9);
        let cols = if cols < 9 { cols.min(5) } else { 9 };
        let w = if cols < 9 { ((ui.available_width() - 8.0 * (cols - 1) as f32) / cols as f32).floor() } else { w };
        for (row, chunk) in names.chunks(cols).enumerate() {
            ui.horizontal(|ui| {
                for (i, n) in chunk.iter().enumerate() {
                    let s = row * cols + i;
                    if tab(ui, n, self.slot.min(custom::STAMP) == s, w).clicked() {
                        self.slot = s;
                        self.look_text.clear();
                    }
                }
            });
        }
        if self.slot >= custom::STAMP {
            let w = ((ui.available_width() - 7.0 * 6.0) / 8.0).floor();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for i in 0..8 {
                    let l = format!("FX-{} + {}", ["L", "R"][i / 4], ["A", "B", "C", "D"][i % 4]);
                    if tab(ui, &l, self.slot == custom::STAMP + i, w).clicked() {
                        self.slot = custom::STAMP + i;
                    }
                }
            });
        }
        let slot = self.slot;
        let base = pending.get(&slot).copied().unwrap_or(look[slot]);
        let chosen = self.draft.get(&slot).copied().unwrap_or(base);

        if !pending.is_empty() {
            self.pending_banner(ui, &refid, pending.len());
        }

        // Equipped now and chosen, side by side.
        let pw = ((ui.available_width() - 8.0) / 2.0).floor();
        let with_image = !matches!(slot, custom::TITLE | custom::FRAME);
        let ph = if with_image { 128.0 } else { 58.0 };
        ui.horizontal(|ui| {
            for (label, id, on) in [(t("EQUIPADO", "EQUIPPED", "装備中"), look[slot], false), (t("ESCOLHIDO", "SELECTED", "選択中"), chosen, chosen != look[slot])] {
                let c = opts.1.find(slot, id);
                let (r, _) = ui.allocate_exact_size(vec2(pw, ph), Sense::hover());
                let q = ui.painter();
                cut_rect(q, r, 10.0, PANEL, Stroke::new(1.0, if on { LIME } else { LINE }));
                let mut x = r.left() + 14.0;
                if with_image {
                    let area = Rect::from_min_size(r.min + vec2(10.0, 8.0), vec2((pw * 0.45).min(176.0), ph - 16.0));
                    if let Some(tex) = c.and_then(|c| c.image.clone()).and_then(|p| self.images.get(&p, 256)) {
                        let s = tex.resolution_vec2();
                        let k = (area.width() / s.x).min(area.height() / s.y);
                        q.image(tex.id(), Rect::from_center_size(area.center(), s * k), FULL_UV, Color32::WHITE);
                    }
                    x = area.right() + 12.0;
                }
                let y = r.center().y;
                text(q, pos2(x, y - 6.0), Align2::LEFT_BOTTOM, label, display(10.0), if on { LIME } else { DIM });
                let name = c.map_or_else(|| format!("#{id}"), |c| c.name.clone());
                text_fit(q, pos2(x, y - 2.0), Align2::LEFT_TOP, &name, bold(16.0), TEXT, r.right() - x - 12.0);
            }
        });

        let hint = RichText::new(t("Buscar por nome ou número", "Search by name or number", "名前・番号で検索")).color(FAINT);
        ui.horizontal(|ui| {
            let n = self.draft.len();
            let bw = 190.0;
            let tw = ui.available_width() - if n > 0 { bw + 130.0 + 16.0 } else { 0.0 };
            ui.add_sized(
                vec2(tw, 34.0),
                egui::TextEdit::singleline(&mut self.look_text).hint_text(hint).margin(egui::Margin::symmetric(10, 8)),
            );
            if n > 0 {
                if tab(ui, &tf!("APLICAR ({})", "APPLY ({})", "適用 ({})", n), true, bw).clicked() {
                    let draft = std::mem::take(&mut self.draft);
                    self.queue(&refid, &look, draft);
                }
                if tab(ui, t("DESCARTAR", "DISCARD", "取り消し"), false, 130.0).clicked() {
                    self.draft.clear();
                }
            }
        });

        let needle = self.look_text.trim().to_lowercase();
        let items: Vec<&Choice> = opts.1.of(slot).iter().filter(|c| c.search.contains(&needle)).collect();
        if items.is_empty() {
            para(ui, t("Nada encontrado com esse nome.", "Nothing found with that name.", "見つかりませんでした。"), DIM);
        }
        let min = match slot {
            custom::CARD => 118.0,
            custom::TITLE | custom::FRAME => 220.0,
            custom::STAMP.. => 104.0,
            _ => 172.0,
        };
        let (cols, w) = columns(ui, min, 14);
        let w = (w - 12.0 / cols as f32).floor();
        let ih = match slot {
            custom::CARD => w * 1.3,
            custom::TITLE | custom::FRAME => 12.0,
            custom::STAMP.. => w - 8.0,
            _ => w * 0.68,
        };
        let h = (ih + 26.0).floor();
        let mut pick = None;
        ScrollArea::vertical().id_salt(("visual", slot.min(custom::STAMP))).auto_shrink(false).show_rows(
            ui,
            h,
            items.len().div_ceil(cols),
            |ui, rows| {
                for row in rows {
                    ui.horizontal(|ui| {
                        for c in items.iter().skip(row * cols).take(cols) {
                            let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                            let resp = clickable(resp, &c.name);
                            let tex = c.image.as_ref().and_then(|p| self.images.get(p, 256));
                            let q = ui.painter();
                            let on = c.id == chosen;
                            let hot = on || resp.hovered() || resp.has_focus();
                            q.rect(r, 0.0, if on { PANEL_HI } else { PANEL }, Stroke::new(if on { 2.0 } else { 1.0 }, if hot { LIME } else { LINE }), egui::StrokeKind::Inside);
                            if let Some(tex) = &tex {
                                let area = Rect::from_min_size(r.min + vec2(4.0, 4.0), vec2(w - 8.0, ih - 4.0));
                                let s = tex.resolution_vec2();
                                let k = (area.width() / s.x).min(area.height() / s.y);
                                q.image(tex.id(), Rect::from_center_size(area.center(), s * k), FULL_UV, Color32::WHITE);
                            }
                            let y = if with_image { r.bottom() - 13.0 } else { r.center().y };
                            text_fit(q, pos2(r.center().x, y), Align2::CENTER_CENTER, &c.name, body(12.5), if hot { TEXT } else { DIM }, w - 12.0);
                            if c.id == look[slot] {
                                q.circle_filled(r.right_top() + vec2(-11.0, 11.0), 5.0, GOLD);
                            }
                            if resp.on_hover_text(format!("{}  (#{})", c.name, c.id)).clicked() {
                                pick = Some(c.id);
                            }
                        }
                    });
                }
            },
        );
        if let Some(id) = pick {
            if id == base {
                self.draft.remove(&slot);
            } else {
                self.draft.insert(slot, id);
            }
        }
        self.custom = Some(opts);
    }

    /// Queues the choices and tries to write them now; if the game is open, they wait.
    pub fn queue(&mut self, refid: &str, look: &custom::Look, mut draft: custom::Changes) {
        let saved = {
            let mut s = self.shared.store();
            let q = s.cfg.pending.entry(refid.to_owned()).or_default();
            q.append(&mut draft);
            q.retain(|slot, v| look[*slot] != *v);
            s.save_config()
        };
        if let Err(e) = saved {
            self.shared.state().error = Some(e);
        }
        self.shared.waiting.store(true, Ordering::Relaxed);
        let shared = self.shared.clone();
        std::thread::spawn(move || shared.try_apply());
    }

    pub fn pending_banner(&mut self, ui: &mut Ui, refid: &str, n: usize) {
        let busy = if self.shared.playing.load(Ordering::Relaxed) { Some(Busy::Game) } else { self.shared.state().busy };
        let msg = match busy {
            Some(Busy::Game) => t(
                "O jogo está aberto. As trocas serão gravadas sozinhas quando você fechar o jogo e o Asphyxia.",
                "The game is running. Your changes will be saved automatically once you close the game and Asphyxia.",
                "ゲームが起動中です。ゲームとAsphyxiaを終了すると自動で保存されます。",
            ),
            Some(Busy::Asphyxia) => t(
                "O Asphyxia está aberto. Feche a janela dele e as trocas serão gravadas sozinhas.",
                "Asphyxia is running. Close its window and your changes will be saved automatically.",
                "Asphyxiaが起動中です。ウィンドウを閉じると自動で保存されます。",
            ),
            Some(Busy::Unknown) => t(
                "Não consegui confirmar que o jogo está fechado, então ainda não gravei.",
                "I could not confirm the game is closed, so nothing was saved yet.",
                "ゲームの終了を確認できないため、まだ保存していません。",
            ),
            None => t("Gravando…", "Saving…", "保存中…"),
        };
        egui::Frame::new().fill(Color32::from_rgb(0x2a, 0x24, 0x10)).stroke(Stroke::new(1.0, GOLD.gamma_multiply(0.5))).inner_margin(8.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let w = ui.available_width() - 200.0;
                ui.allocate_ui(vec2(w, 34.0), |ui| {
                    ui.set_width(w);
                    para(ui, tf!("{} na fila. {}", "{} queued. {}", "待機中 {}件。{}", n, msg), TEXT);
                });
                if tab(ui, t("CANCELAR TROCAS", "CANCEL CHANGES", "変更を取り消す"), false, 184.0).clicked() {
                    let saved = {
                        let mut s = self.shared.store();
                        s.cfg.pending.remove(refid);
                        s.save_config()
                    };
                    self.shared.waiting.store(false, Ordering::Relaxed);
                    if let Err(e) = saved {
                        self.shared.state().error = Some(e);
                    }
                }
            });
        });
    }
}
