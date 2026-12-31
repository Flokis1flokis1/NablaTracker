//! Contents of each tab.

use crate::app::{App, Filter, Sort, Status, Tab};
use crate::charts::{self, Line};
use crate::{crew, custom};
use crate::game::{Chart, Game, Song, VERSIONS, fmt_date};
use crate::period::{Period, Span};
use crate::i18n::{self, LANGS, t};
use crate::store::{Derived, Event, Kind, Play, local};
use crate::tf;
use crate::theme::*;
use chrono::Local;
use eframe::egui::{self, Align2, Color32, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use std::path::Path;

/// How many tiles fit per row, and the width of each one.
pub fn columns(ui: &Ui, min: f32, max_n: usize) -> (usize, f32) {
    let w = ui.available_width();
    let gap = ui.spacing().item_spacing.x;
    let n = (((w + gap) / (min + gap)) as usize).clamp(1, max_n);
    (n, ((w - gap * (n - 1) as f32) / n as f32).floor())
}

pub fn signed(n: i64) -> String {
    if n < 0 { format!("-{}", thousands(n.unsigned_abs())) } else { format!("+{}", thousands(n as u64)) }
}

pub fn signed_vf(n: i64) -> String {
    format!("{}{}", if n < 0 { "-" } else { "+" }, vf(n.unsigned_abs() as u32))
}

pub fn clickable(resp: egui::Response, name: &str) -> egui::Response {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Copies a text about a song, and remembers it for a moment to confirm it on the screen.
fn copy(ctx: &egui::Context, song: u32, text: String) {
    ctx.copy_text(text);
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("copied"), (song, now)));
}

/// Right-click menu of a song.
fn copy_menu(resp: &egui::Response, song: u32, title: &str, artist: &str) {
    resp.context_menu(|ui| {
        for (label, what) in [
            (t("Copiar nome", "Copy title", "曲名をコピー"), title.to_owned()),
            (t("Copiar artista", "Copy artist", "アーティスト名をコピー"), artist.to_owned()),
            (t("Copiar nome e artista", "Copy title and artist", "曲名とアーティスト名をコピー"), format!("{title} / {artist}")),
        ] {
            if ui.button(label).clicked() {
                copy(ui.ctx(), song, what);
                ui.close();
            }
        }
    });
}

fn just_copied(ctx: &egui::Context, song: u32) -> bool {
    let Some((id, at)) = ctx.data(|d| d.get_temp::<(u32, f64)>(egui::Id::unique("copied"))) else { return false };
    let left = at + 1.5 - ctx.input(|i| i.time);
    if id != song || left <= 0.0 {
        return false;
    }
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    true
}

/// Shows a file in the file manager.
#[cfg(windows)]
pub fn reveal(path: &Path) {
    let arg = format!("/select,\"{}\"", path.display().to_string().replace('/', "\\"));
    let mut cmd = std::process::Command::new("explorer.exe");
    std::os::windows::process::CommandExt::raw_arg(&mut cmd, arg);
    let _ = cmd.spawn();
}

/// Opens the folder of a file in the file manager.
#[cfg(not(windows))]
pub fn reveal(path: &Path) {
    let dir = path.parent().unwrap_or(path).to_path_buf();
    // Waiting for it in another thread keeps the finished process from lingering in the system.
    std::thread::spawn(move || std::process::Command::new("xdg-open").arg(dir).status());
}

/// Does the chart pass on level, difficulty and status?
fn chart_passes(f: &Filter, c: &Chart, best: Option<&Event>) -> bool {
    let lv = (c.level / 10) as u8;
    let clear = best.map_or(0, |b| b.clear);
    let grade = best.map_or(0, |b| b.grade);
    f.slot.is_none_or(|s| s == c.slot)
        && (f.min..=f.max).contains(&lv)
        && match f.status {
            Status::Any => true,
            Status::Played => best.is_some(),
            Status::NotPlayed => best.is_none(),
            Status::NotCleared => clear == 1,
            Status::Cleared => (2..5).contains(&clear),
            Status::AaaPlus => grade == 9,
            Status::Uc => clear == 5,
            Status::Puc => clear == 6,
            Status::NotUc => (1..5).contains(&clear),
            Status::S => grade == 10,
            Status::NotS => (1..10).contains(&grade),
        }
}

fn search(f: &Filter, g: &Game, d: &Derived) -> Vec<usize> {
    let needle = f.text.trim().to_lowercase();
    let mut out: Vec<(usize, u16, u32, u32, i64)> = vec![];
    for (i, s) in g.songs.iter().enumerate() {
        if f.version.is_some_and(|v| v != s.version) || !s.matches(&needle) {
            continue;
        }
        let hits: Vec<_> = s
            .charts
            .iter()
            .map(|c| (c, d.best.get(&(s.id, c.slot))))
            .filter(|(c, b)| chart_passes(f, c, *b))
            .collect();
        if hits.is_empty() {
            continue;
        }
        let max = |v: fn(&Event) -> i64| hits.iter().filter_map(|h| h.1).map(v).max().unwrap_or(0);
        let level = if f.sort == Sort::LevelUp {
            hits.iter().map(|h| h.0.level).min()
        } else {
            hits.iter().map(|h| h.0.level).max()
        };
        out.push((i, level.unwrap_or(0), max(|e| e.score as i64) as u32, max(|e| e.vf as i64) as u32, max(|e| e.t)));
    }
    let song = |i: usize| &g.songs[i];
    match f.sort {
        Sort::Recent => out.sort_by_key(|o| std::cmp::Reverse((song(o.0).date, song(o.0).id))),
        Sort::LastPlayed => out.sort_by_key(|o| std::cmp::Reverse(o.4)),
        Sort::Title => out.sort_by_cached_key(|o| song(o.0).title.to_lowercase()),
        Sort::Artist => out.sort_by_cached_key(|o| song(o.0).artist.to_lowercase()),
        Sort::LevelDown => out.sort_by_key(|o| std::cmp::Reverse(o.1)),
        Sort::LevelUp => out.sort_by_key(|o| o.1),
        Sort::ScoreDown => out.sort_by_key(|o| std::cmp::Reverse(o.2)),
        Sort::ScoreUp => out.sort_by_key(|o| if o.2 == 0 { u32::MAX } else { o.2 }),
        Sort::Force => out.sort_by_key(|o| std::cmp::Reverse(o.3)),
    }
    out.into_iter().map(|o| o.0).collect()
}

impl App {
    /// Result row: jacket, song, difficulty, score and what changed.
    pub fn play_row(&mut self, ui: &mut Ui, g: &Game, p: &Play) {
        let Some(song) = g.song(p.ev.mid) else { return };
        let Some(chart) = song.chart(p.ev.ty) else { return };
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
        if !ui.is_rect_visible(r) {
            return;
        }
        let resp = clickable(resp, &song.title);
        let img = self.jacket(song.jacket("_s"), 108);
        let q = ui.painter();
        let hot = resp.hovered() || resp.has_focus();
        cut_rect(q, r, 9.0, if hot { PANEL_HI } else { PANEL }, Stroke::new(1.0, if hot { LIME } else { LINE }));
        frame_image(q, img.as_ref(), &self.skin, Rect::from_min_size(r.min + vec2(10.0, 5.0), vec2(48.0, 48.0)));

        let cy = r.center().y;
        let mut x = r.right() - 12.0;
        for tex in [grade_tex(p.ev.grade), clear_tex(p.ev.clear)] {
            self.skin.fit(q, tex, Rect::from_center_size(pos2(x - 19.0, cy), vec2(36.0, 36.0)));
            x -= 42.0;
        }
        x -= 6.0;
        score(q, pos2(x, cy + 4.0), 22.0, p.ev.score);
        let (msg, c) = match p.kind {
            Kind::Improved if p.score_gain() > 0 => (signed(p.score_gain() as i64), LIME),
            Kind::Improved => {
                let what = match p.prev {
                    Some(o) if p.ev.clear > o.clear => t("nova medalha", "new clear mark", "クリアマーク更新"),
                    Some(o) if p.ev.ex > o.ex => t("EX score melhor", "better EX score", "EXスコア更新"),
                    _ => t("VOLFORCE melhor", "better VOLFORCE", "VOLFORCE更新"),
                };
                (what.to_owned(), LIME)
            }
            Kind::First => (t("primeira jogada", "first play", "初プレー").to_owned(), GOLD),
            Kind::Replay => (t("sem recorde", "no new best", "更新なし").to_owned(), DIM),
            Kind::Unknown => (t("rejogada", "replayed", "再プレー").to_owned(), DIM),
        };
        text(q, pos2(x, cy + 6.0), Align2::RIGHT_TOP, msg, bold(12.0), c);
        x -= 128.0;
        let badge = Rect::from_center_size(pos2(x - 46.0, cy), vec2(90.0, 23.0));
        self.skin.badge(q, badge, chart.key, chart.level);
        let left = r.left() + 70.0;
        let w = badge.left() - 10.0 - left;
        text_fit(q, pos2(left, r.top() + 8.0), Align2::LEFT_TOP, &song.title, bold(15.0), TEXT, w);
        let sub = format!("{}  ·  {}", i18n::day_time(p.ev.t), song.artist);
        text_fit(q, pos2(left, r.bottom() - 9.0), Align2::LEFT_BOTTOM, &sub, body(12.0), DIM, w);
        if p.kind == Kind::Unknown {
            resp.clone().on_hover_text(
                t("Você jogou este chart mais de uma vez antes do tracker existir, então o recorde anterior é desconhecido.", "You played this chart more than once before the tracker existed, so the previous best is unknown.", "トラッカー導入前に複数回プレーした譜面のため、以前の自己ベストは不明です。"),
            );
        }
        if resp.clicked() {
            self.open_song(p.ev.key());
        }
    }

    pub fn home(&mut self, ui: &mut Ui, g: &Game, d: &Derived) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            self.hero(ui, g, d);
            if d.plays.is_empty() {
                ui.add_space(20.0);
                ui.label(t("Nenhum score importado ainda. Abra o jogo, jogue uma música e feche: os scores aparecem aqui.", "No scores imported yet. Open the game, play a song and close it: your scores will show up here.", "まだスコアがありません。ゲームで1曲プレーして終了すると、ここに表示されます。"));
                return;
            }
            ui.add_space(4.0);
            heading(ui, t("MEDALHAS E GRADES", "CLEAR MARKS AND GRADES", "クリアマーク・グレード"), t("charts com cada resultado; clique para ver as músicas", "charts with each result; click to see the songs", "クリックで該当曲を表示"));
            self.medals(ui, d);

            let day = d.last_time().map(|t| local(t).date_naive());
            let period = Period::new(Span::Day, day.unwrap_or(self.day), self.day);
            let (a, b) = period.range();
            let mut plays = d.between(a, b).to_vec();
            plays.reverse();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let w = ui.available_width() - 158.0;
                ui.allocate_ui(vec2(w, 34.0), |ui| {
                    heading(ui, t("ÚLTIMO DIA JOGADO", "LAST DAY PLAYED", "最後にプレーした日"), &format!("{}  ·  {}", period.title(), count(plays.len())))
                });
                if tab(ui, t("VER EVOLUÇÃO", "SEE PROGRESS", "推移を見る"), false, 150.0).clicked() {
                    (self.tab, self.span, self.day) = (Tab::Progress, Span::Day, period.first);
                }
            });
            for p in plays.iter().take(6) {
                self.play_row(ui, g, p);
            }

            ui.add_space(4.0);
            heading(ui, "TOP 50 VOLFORCE", t("os charts que formam a sua força", "the charts that make up your force", "VOLFORCE対象の50譜面"));
            self.top50(ui, g, d);
            ui.add_space(12.0);
        });
    }

    fn hero(&mut self, ui: &mut Ui, g: &Game, d: &Derived) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 250.0), Sense::hover());
        let ap = self.jacket(g.card_image(d.profile.appeal), 512);
        let crew = crew::equipped(d.profile.look[custom::CREW]);
        let crew_img = crew.and_then(|c| self.images.get(&c.image(&g.dir), 520));
        let q = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        q.rect_filled(r, 0.0, PANEL);
        self.skin.cover(&q, "bg_map", r, 0.62, Color32::WHITE);
        // Navigator equipped in the game, on the right. The portrait already fades out at the bottom.
        if let Some(tex) = crew_img.filter(|_| r.width() > 940.0) {
            let s = tex.resolution_vec2() * (252.0 / tex.resolution_vec2().y);
            q.image(tex.id(), Rect::from_min_size(pos2(r.right() - s.x - 4.0, r.bottom() - s.y), s), FULL_UV, Color32::WHITE);
            if let Some(c) = crew {
                let g = q.layout_no_wrap(c.name().to_owned(), bold(12.0), TEXT);
                let tag = Rect::from_min_size(r.right_bottom() - g.size() - vec2(24.0, 14.0), g.size() + vec2(16.0, 6.0));
                cut_rect(&q, tag, 5.0, BG.gamma_multiply(0.82), Stroke::new(1.0, LINE));
                q.galley(tag.min + vec2(8.0, 3.0), g, TEXT);
            }
        }
        q.rect_stroke(r, 0.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);

        let mut x = r.left() + 20.0;
        if let Some(t) = &ap {
            let h = 210.0;
            let w = h * t.resolution_vec2().x / t.resolution_vec2().y;
            q.image(t.id(), Rect::from_min_size(pos2(x, r.top() + 20.0), vec2(w, h)), FULL_UV, Color32::WHITE);
            x += w + 20.0;
        }
        text(&q, pos2(x, r.top() + 20.0), Align2::LEFT_TOP, "PLAYER", display(10.0), LIME);
        let name = if d.profile.name.is_empty() { "—" } else { &d.profile.name };
        text(&q, pos2(x, r.top() + 34.0), Align2::LEFT_TOP, name, display(28.0), TEXT);
        let skill = Rect::from_min_size(pos2(x - 3.0, r.top() + 80.0), vec2(152.0, 44.0));
        self.skin.fit(&q, &format!("skill_{:02}", d.profile.skill), skill);
        let act = d.activity(0, i64::MAX);
        let days = act.iter().map(|t| local(*t).date_naive()).collect::<std::collections::HashSet<_>>().len();
        let played = d.best.len();
        let total: usize = g.songs.iter().map(|s| s.charts.len()).sum();
        let since = d.first_time().map_or("—".into(), i18n::date);
        let hours = d.hours.total as f64 / 3_600_000.0;
        let hours = if d.hours.measured == d.hours.total { format!("{hours:.0} h") } else { format!("≈ {hours:.0} h") };
        for (i, (k, v)) in [
            (t("Charts jogados", "Charts played", "プレー譜面数"), tf!("{} de {}", "{} of {}", "{} / {}", thousands(played as u64), thousands(total as u64))),
            (t("Dias de jogo", "Days played", "プレー日数"), days.to_string()),
            (t("Horas de jogo", "Hours played", "プレー時間"), hours),
            (t("Jogando desde", "Playing since", "プレー開始日"), since),
        ]
        .into_iter()
        .enumerate()
        {
            let y = r.top() + 134.0 + i as f32 * 25.0;
            if i == 2 {
                let hit = Rect::from_min_size(pos2(x, y - 3.0), vec2(230.0, 24.0));
                ui.interact(hit, ui.scope_id().with("hours"), Sense::hover()).on_hover_text(tf!(
                    "O Asphyxia não guarda o tempo de jogo. {:.1} h foram medidas com o tracker aberto; o resto é estimado pelos horários das suas jogadas, então o real deve ser um pouco maior.",
                    "Asphyxia does not store play time. {:.1} h were measured with the tracker open; the rest is estimated from the times of your plays, so the real number is probably a bit higher.",
                    "Asphyxiaはプレー時間を保存しません。{:.1}時間はトラッカー起動中の実測値、残りはプレー時刻からの推定で、実際はもう少し長いはずです。",
                    d.hours.measured as f64 / 3_600_000.0
                ));
            }
            text(&q, pos2(x, y), Align2::LEFT_TOP, k, body(13.0), DIM);
            text(&q, pos2(x + 116.0, y - 1.0), Align2::LEFT_TOP, v, bold(15.0), TEXT);
        }

        let total = d.volforce();
        let (class, label) = force_class(total);
        let fx = x + 262.0;
        let em = Rect::from_min_size(pos2(fx, r.top() + 14.0), vec2(150.0, 158.0));
        self.skin.fit(&q, &format!("force_{class:02}"), em);
        let c = pos2(em.center().x, r.top() + 176.0);
        text(&q, c, Align2::CENTER_TOP, vf(total), display(26.0), TEXT);
        let goal = [10, 12, 14, 15, 16, 17, 18, 19, 20].iter().map(|v| v * 1000).find(|v| *v > total);
        let next = goal.map_or(label.to_owned(), |v| tf!("faltam {} para {}", "{} to reach {}", "あと{}で{}", vf(v - total), force_class(v).1));
        text(&q, c + vec2(0.0, 38.0), Align2::CENTER_TOP, next, body(12.0), DIM);
    }

    fn medals(&mut self, ui: &mut Ui, d: &Derived) {
        let n = |f: &dyn Fn(&Event) -> bool| d.best.values().filter(|e| f(e)).count();
        let items = [
            (clear_tex(6), "Perfect", n(&|e| e.clear == 6), Status::Puc),
            (clear_tex(5), "Ultimate Chain", n(&|e| e.clear == 5), Status::Uc),
            (clear_tex(2), t("Completas", "Cleared", "クリア"), n(&|e| (2..5).contains(&e.clear)), Status::Cleared),
            (clear_tex(1), t("Não completas", "Not cleared", "未クリア"), n(&|e| e.clear == 1), Status::NotCleared),
            (grade_tex(10), "Grade S", n(&|e| e.grade == 10), Status::S),
            (grade_tex(9), "Grade AAA+", n(&|e| e.grade == 9), Status::AaaPlus),
        ];
        let (cols, w) = columns(ui, 150.0, 6);
        for row in items.chunks(cols) {
            ui.horizontal(|ui| {
                for (tex, label, n, st) in row {
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 72.0), Sense::click());
                    let resp = clickable(resp, label);
                    card(ui.painter(), r);
                    if resp.hovered() || resp.has_focus() {
                        cut_rect(ui.painter(), r, 10.0, PANEL_HI, Stroke::new(1.0, LIME));
                    }
                    let q = ui.painter();
                    self.skin.fit(q, tex, Rect::from_min_size(r.min + vec2(8.0, 12.0), vec2(48.0, 48.0)));
                    let x = r.left() + 62.0;
                    text(q, pos2(x, r.top() + 12.0), Align2::LEFT_TOP, thousands(*n as u64), display(17.0), TEXT);
                    let lw = r.right() - x - 6.0;
                    text_fit(q, pos2(x, r.bottom() - 11.0), Align2::LEFT_BOTTOM, label, body(12.0), DIM, lw);
                    if resp.clicked() {
                        self.filter = Filter { status: *st, sort: Sort::LevelDown, ..Filter::default() };
                        (self.tab, self.selected, self.scroll_top) = (Tab::Songs, None, true);
                    }
                }
            });
        }
    }

    fn top50(&mut self, ui: &mut Ui, g: &Game, d: &Derived) {
        let mut best: Vec<&Event> = d.best.values().collect();
        best.sort_by_key(|e| (std::cmp::Reverse((e.vf, e.score)), e.mid));
        best.truncate(50);
        let (cols, w) = columns(ui, 300.0, 4);
        for (row, chunk) in best.chunks(cols).enumerate() {
            ui.horizontal(|ui| {
                for (i, e) in chunk.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 72.0), Sense::click());
                    let (Some(s), true) = (g.song(e.mid), ui.is_rect_visible(r)) else { continue };
                    let resp = clickable(resp, &s.title);
                    let img = self.jacket(s.jacket("_s"), 108);
                    let q = ui.painter();
                    let hot = resp.hovered() || resp.has_focus();
                    cut_rect(q, r, 9.0, if hot { PANEL_HI } else { PANEL }, Stroke::new(1.0, if hot { LIME } else { LINE }));
                    let j = Rect::from_min_size(r.min + vec2(38.0, 7.0), vec2(58.0, 58.0));
                    text(q, pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, row * cols + i + 1, display(11.0), DIM);
                    frame_image(q, img.as_ref(), &self.skin, j);
                    let x = j.right() + 10.0;
                    text_fit(q, pos2(x, r.top() + 8.0), Align2::LEFT_TOP, &s.title, bold(14.0), TEXT, r.right() - x - 10.0);
                    if let Some(c) = s.chart(e.ty) {
                        self.skin.badge(q, Rect::from_min_size(pos2(x - 6.0, r.bottom() - 30.0), vec2(86.0, 22.0)), c.key, c.level);
                    }
                    self.skin.fit(q, clear_tex(e.clear), Rect::from_min_size(pos2(x + 84.0, r.bottom() - 34.0), vec2(28.0, 28.0)));
                    text(q, pos2(r.right() - 12.0, r.bottom() - 10.0), Align2::RIGHT_BOTTOM, vf(e.vf), display(13.0), LIME);
                    if resp.clicked() {
                        self.open_song(e.key());
                    }
                }
            });
        }
    }

    pub fn songs(&mut self, ui: &mut Ui, g: &Game, d: &Derived) {
        let wide = ui.available_width() > 940.0;
        if !wide && self.selected.is_some() {
            if tab(ui, t("VOLTAR À LISTA", "BACK TO LIST", "リストに戻る"), false, 190.0).clicked() {
                self.selected = None;
            } else {
                self.song_detail(ui, g, d);
            }
            return;
        }
        let area = ui.available_rect_before_wrap();
        let split = if wide { area.left() + area.width() * 0.52 } else { area.right() };
        let left = Rect::from_min_max(area.min, pos2(split, area.bottom()));
        ui.scope_builder(UiBuilder::new().max_rect(left).id_salt("list"), |ui| self.song_list(ui, g, d));
        if wide {
            let right = Rect::from_min_max(pos2(split + 14.0, area.top()), area.max);
            ui.scope_builder(UiBuilder::new().max_rect(right).id_salt("detail"), |ui| self.song_detail(ui, g, d));
        }
    }

    fn filters(&mut self, ui: &mut Ui) {
        let before = self.filter.clone();
        let f = &mut self.filter;
        ui.horizontal(|ui| {
            let hint = egui::RichText::new(t("Buscar título, artista ou ID", "Search title, artist or ID", "曲名・アーティスト・IDで検索")).color(FAINT);
            ui.add_sized(
                vec2(ui.available_width() - 100.0, 32.0),
                egui::TextEdit::singleline(&mut f.text).hint_text(hint).margin(egui::Margin::symmetric(10, 7)),
            );
            if ui.add_sized(vec2(92.0, 32.0), egui::Button::new(t("Limpar", "Clear", "クリア"))).clicked() {
                *f = Filter::default();
            }
        });
        let gap = ui.spacing().item_spacing.x;
        let w = (ui.available_width() - gap * 2.0) / 3.0;
        ui.horizontal(|ui| {
            let diff: [(Option<u8>, &str); 7] = [
                (None, t("Dificuldade", "Difficulty", "難易度")),
                (Some(0), "Novice"),
                (Some(1), "Advanced"),
                (Some(2), "Exhaust"),
                (Some(3), "Infinite / Gravity / …"),
                (Some(4), "Maximum"),
                (Some(5), "Ultimate"),
            ];
            let status: [(Status, &str); 11] = [
                (Status::Any, t("Situação", "Status", "状態")),
                (Status::Played, t("Já jogadas", "Played", "プレー済み")),
                (Status::NotPlayed, t("Nunca jogadas", "Never played", "未プレー")),
                (Status::NotCleared, t("Não completas", "Not cleared", "未クリア")),
                (Status::Cleared, t("Completas (sem UC)", "Cleared (no UC)", "クリア(UCなし)")),
                (Status::NotUc, t("Falta Ultimate Chain", "Missing Ultimate Chain", "UC未達成")),
                (Status::Uc, "Ultimate Chain"),
                (Status::Puc, "Perfect"),
                (Status::NotS, t("Falta grade S", "Missing grade S", "S未達成")),
                (Status::AaaPlus, "Grade AAA+"),
                (Status::S, "Grade S"),
            ];
            let sort: [(Sort, &str); 9] = [
                (Sort::Recent, t("Mais novas", "Newest", "新しい順")),
                (Sort::LastPlayed, t("Jogadas por último", "Last played", "最近プレー順")),
                (Sort::Title, t("Título", "Title", "曲名")),
                (Sort::Artist, t("Artista", "Artist", "アーティスト")),
                (Sort::LevelDown, t("Nível: maior", "Level: high to low", "レベル: 高い順")),
                (Sort::LevelUp, t("Nível: menor", "Level: low to high", "レベル: 低い順")),
                (Sort::ScoreDown, t("Score: maior", "Score: high to low", "スコア: 高い順")),
                (Sort::ScoreUp, t("Score: menor", "Score: low to high", "スコア: 低い順")),
                (Sort::Force, "VOLFORCE"),
            ];
            combo(ui, "dif", w, &mut f.slot, &diff);
            combo(ui, "sit", w, &mut f.status, &status);
            combo(ui, "ord", w, &mut f.sort, &sort);
        });
        ui.horizontal(|ui| {
            let mut vers = vec![(None, t("Versão", "Version", "バージョン"))];
            vers.extend(VERSIONS.iter().enumerate().map(|(i, v)| (Some(i as u8 + 1), *v)));
            combo(ui, "ver", w, &mut f.version, &vers);
            ui.label(egui::RichText::new(t("Nível", "Level", "レベル")).color(DIM));
            ui.add(egui::DragValue::new(&mut f.min).range(1..=20)).on_hover_text(t("Arraste ou clique para digitar", "Drag, or click to type", "ドラッグ、またはクリックして入力"));
            ui.label(egui::RichText::new(t("até", "to", "～")).color(DIM));
            ui.add(egui::DragValue::new(&mut f.max).range(1..=20)).on_hover_text(t("Arraste ou clique para digitar", "Drag, or click to type", "ドラッグ、またはクリックして入力"));
            if f.min > f.max {
                if before.min != f.min { f.max = f.min } else { f.min = f.max }
            }
            if let Some((_, _, v)) = &self.found {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(tf!("{} músicas", "{} songs", "{}曲", thousands(v.len() as u64))).color(DIM));
                });
            }
        });
        self.scroll_top |= before != self.filter;
    }

    fn song_list(&mut self, ui: &mut Ui, g: &Game, d: &Derived) {
        self.filters(ui);
        let ptr: *const Derived = d;
        if self.found.as_ref().is_none_or(|(f, p, _)| *f != self.filter || *p != ptr) {
            self.found = Some((self.filter.clone(), ptr, search(&self.filter, g, d)));
        }
        let Some(found) = self.found.take() else { return };
        if found.2.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| ui.label(t("Nenhuma música com esses filtros.", "No songs match these filters.", "条件に合う曲がありません。")));
        }
        let mut sa = ScrollArea::vertical().auto_shrink(false);
        if std::mem::take(&mut self.scroll_top) {
            sa = sa.vertical_scroll_offset(0.0);
        }
        sa.show_rows(ui, 92.0, found.2.len(), |ui, range| {
            for i in range {
                self.song_row(ui, &g.songs[found.2[i]], d);
            }
        });
        self.found = Some(found);
    }

    fn song_row(&mut self, ui: &mut Ui, s: &Song, d: &Derived) {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::click());
        let resp = clickable(resp, &s.title);
        let img = self.jacket(s.jacket("_s"), 108);
        let on = self.selected.is_some_and(|k| k.0 == s.id);
        let q = ui.painter();
        let hot = resp.hovered() || resp.has_focus();
        cut_rect(q, r, 10.0, if on || hot { PANEL_HI } else { PANEL }, Stroke::new(if on { 2.0 } else { 1.0 }, if on || hot { LIME } else { LINE }));
        frame_image(q, img.as_ref(), &self.skin, Rect::from_min_size(r.min + vec2(11.0, 8.0), vec2(76.0, 76.0)));
        let x = r.left() + 98.0;
        let w = r.right() - x - 12.0;
        text_fit(q, pos2(x, r.top() + 9.0), Align2::LEFT_TOP, &s.title, bold(16.0), TEXT, w);
        text_fit(q, pos2(x, r.top() + 34.0), Align2::LEFT_TOP, &s.artist, body(12.5), DIM, w);
        let slot = (w / s.charts.len().max(4) as f32).min(112.0);
        for (i, c) in s.charts.iter().enumerate() {
            let bw = (slot - 28.0).min(84.0);
            let b = Rect::from_min_size(pos2(x - 5.0 + slot * i as f32, r.bottom() - 32.0), vec2(bw, bw * 0.26));
            let best = d.best.get(&(s.id, c.slot));
            self.skin.badge(q, b, c.key, c.level);
            let m = Rect::from_center_size(pos2(b.right() + 11.0, b.center().y), vec2(24.0, 24.0));
            self.skin.fit(q, clear_tex(best.map_or(0, |b| b.clear)), m);
        }
        if just_copied(ui.ctx(), s.id) {
            let b = Rect::from_min_size(pos2(r.right() - 92.0, r.top() + 8.0), vec2(82.0, 22.0));
            cut_rect(q, b, 6.0, LIME, Stroke::NONE);
            text(q, b.center(), Align2::CENTER_CENTER, t("COPIADO", "COPIED", "コピー済み"), bold(11.5), BG);
        }
        copy_menu(&resp, s.id, &s.title, &s.artist);
        if resp.clicked() {
            // Opens on the hardest played chart; if none was played, on the hardest one.
            let played = s.charts.iter().filter(|c| d.best.contains_key(&(s.id, c.slot))).max_by_key(|c| c.level);
            let c = played.or_else(|| s.charts.iter().max_by_key(|c| c.level));
            self.selected = c.map(|c| (s.id, c.slot));
        }
    }

    fn song_detail(&mut self, ui: &mut Ui, g: &Game, d: &Derived) {
        let Some((s, c)) = self.selected.and_then(|k| {
            let s = g.song(k.0)?;
            Some((s, s.chart(k.1)?))
        }) else {
            let r = ui.available_rect_before_wrap();
            card(ui.painter(), r);
            let k = Rect::from_center_size(r.center() - vec2(0.0, 40.0), vec2(80.0, 80.0));
            triangle(ui.painter(), k, LIME.gamma_multiply(0.5));
            text(ui.painter(), r.center() + vec2(0.0, 24.0), Align2::CENTER_CENTER, t("Escolha uma música da lista", "Pick a song from the list", "リストから曲を選んでください"), body(15.0), DIM);
            return;
        };
        let best = d.best.get(&(s.id, c.slot)).copied();
        ScrollArea::vertical().id_salt(("song", s.id)).auto_shrink(false).show(ui, |ui| {
            let big = self.jacket(s.jacket("_b"), 676);
            let w = ui.available_width();
            let side = w.min(400.0);
            let (r, _) = ui.allocate_exact_size(vec2(w, side), Sense::hover());
            card(ui.painter(), r);
            frame_image(ui.painter(), big.as_ref(), &self.skin, Rect::from_center_size(r.center(), vec2(side, side) - vec2(24.0, 24.0)));

            ui.add_space(2.0);
            ui.add(egui::Label::new(egui::RichText::new(&s.title).font(bold(23.0))).wrap());
            ui.add(egui::Label::new(egui::RichText::new(&s.artist).font(body(15.0)).color(LIME)).wrap());
            let ver = VERSIONS.get((s.version as usize).wrapping_sub(1)).unwrap_or(&"—");
            let meta = tf!("BPM {}   ·   {}   ·   adicionada em {}   ·   ID {}", "BPM {}   ·   {}   ·   added {}   ·   ID {}", "BPM {}   ·   {}   ·   {} 追加   ·   ID {}", s.bpm(), ver, fmt_date(s.date), s.id);
            ui.add(egui::Label::new(egui::RichText::new(meta).font(body(12.5)).color(DIM)).wrap());
            ui.add_space(2.0);
            let done = just_copied(ui.ctx(), s.id);
            let label = if done { t("COPIADO", "COPIED", "コピー済み") } else { t("COPIAR NOME", "COPY TITLE", "曲名をコピー") };
            if tab(ui, label, done, 150.0).clicked() {
                copy(ui.ctx(), s.id, s.title.clone());
            }
            ui.add_space(4.0);

            let n = s.charts.len().max(1);
            let cw = ((ui.available_width() - 6.0 * (n - 1) as f32) / n as f32).min(124.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for x in &s.charts {
                    let (r, resp) = ui.allocate_exact_size(vec2(cw, 38.0), Sense::click());
                    let resp = clickable(resp, x.key);
                    let on = x.slot == c.slot;
                    let line = if on || resp.hovered() || resp.has_focus() { LIME } else { LINE };
                    cut_rect(ui.painter(), r, 6.0, if on { PANEL_HI } else { PANEL }, Stroke::new(if on { 2.0 } else { 1.0 }, line));
                    let bw = (cw - 10.0).min(100.0);
                    self.skin.badge(ui.painter(), Rect::from_center_size(r.center(), vec2(bw, bw * 0.26)), x.key, x.level);
                    if resp.clicked() {
                        self.selected = Some((s.id, x.slot));
                    }
                }
            });

            self.score_card(ui, c, best);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 250.0), Sense::hover());
            card(ui.painter(), r);
            let inner = Rect::from_center_size(r.center(), vec2(275.0, 236.0));
            ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| charts::radar(ui, 275.0, &c.radar));
            for (k, v) in [(t("Efeitos", "Effects", "エフェクト"), &c.effector), (t("Ilustração", "Art", "イラスト"), &c.illustrator)] {
                ui.horizontal_top(|ui| {
                    ui.add_sized(vec2(76.0, 18.0), egui::Label::new(egui::RichText::new(k).color(DIM)));
                    ui.add(egui::Label::new(v.as_str()).wrap());
                });
            }

            let log: Vec<Play> = d.plays.iter().filter(|p| p.ev.key() == (s.id, c.slot)).copied().collect();
            if !log.is_empty() {
                ui.add_space(4.0);
                heading(ui, t("HISTÓRICO", "HISTORY", "履歴"), &tf!("{} neste chart", "{} on this chart", "この譜面: {}", count(log.len())));
                for p in log.iter().rev().take(30) {
                    self.history_row(ui, p);
                }
            }

            ui.add_space(4.0);
            heading(ui, t("ASSETS DA MÚSICA", "SONG ASSETS", "曲の素材"), t("capas em alta; clique para abrir na pasta", "full-size jackets; click to show in folder", "高画質ジャケット。クリックでフォルダーを開く"));
            let arts = s.jackets();
            ui.horizontal_wrapped(|ui| {
                for (n, path) in &arts {
                    let tex = self.images.get(path, 200);
                    let (r, resp) = ui.allocate_exact_size(vec2(112.0, 112.0), Sense::click());
                    let resp = clickable(resp, &tf!("Capa {n}", "Jacket {n}", "ジャケット {n}"));
                    frame_image(ui.painter(), tex.as_ref(), &self.skin, r);
                    if resp.hovered() {
                        ui.painter().rect_stroke(r, 0.0, Stroke::new(2.0, LIME), egui::StrokeKind::Inside);
                    }
                    if resp.on_hover_text(path.file_name().unwrap_or_default().to_string_lossy()).clicked() {
                        reveal(path);
                    }
                }
            });
            if arts.is_empty() {
                ui.label(egui::RichText::new(t("Esta música não tem capa própria na pasta do jogo.", "This song has no jacket of its own in the game folder.", "この曲専用のジャケットはありません。")).color(DIM));
            }
            ui.add_space(12.0);
        });
    }

    fn score_card(&mut self, ui: &mut Ui, c: &Chart, best: Option<Event>) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 124.0), Sense::hover());
        let q = ui.painter();
        card(q, r);
        let Some(b) = best else {
            self.skin.fit(q, "mark_no", Rect::from_center_size(r.center() - vec2(0.0, 16.0), vec2(58.0, 58.0)));
            text(q, r.center() + vec2(0.0, 34.0), Align2::CENTER_CENTER, t("Você ainda não jogou este chart", "You have not played this chart yet", "この譜面はまだプレーしていません"), body(14.0), DIM);
            return;
        };
        for (i, t) in [grade_tex(b.grade), clear_tex(b.clear)].into_iter().enumerate() {
            let m = Rect::from_center_size(pos2(r.right() - 46.0 - 70.0 * i as f32, r.top() + 46.0), vec2(68.0, 68.0));
            self.skin.fit(q, t, m);
        }
        let x = r.left() + 18.0;
        text(q, pos2(x, r.top() + 12.0), Align2::LEFT_TOP, "BEST SCORE", display(10.0), LIME);
        score_left(q, pos2(x, r.top() + 72.0), 38.0, b.score);
        let pct = if c.max_ex > 0 { format!(" ({:.1}%)", b.ex as f32 * 100.0 / c.max_ex as f32) } else { String::new() };
        let cols = [
            ("EX SCORE", format!("{}{pct}", b.ex)),
            ("VOLFORCE", vf(b.vf)),
            (t("1ª VEZ", "FIRST", "初回"), i18n::date_short(b.created)),
            (t("ÚLTIMA", "LAST", "最終"), i18n::date_short(b.t)),
        ];
        let w = (r.width() - 36.0) / 4.0;
        for (i, (k, v)) in cols.iter().enumerate() {
            let x = x + w * i as f32;
            text(q, pos2(x, r.top() + 82.0), Align2::LEFT_TOP, k, body(10.5), DIM);
            text_fit(q, pos2(x, r.top() + 96.0), Align2::LEFT_TOP, v, bold(14.0), TEXT, w - 6.0);
        }
    }

    fn history_row(&mut self, ui: &mut Ui, p: &Play) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let q = ui.painter();
        q.hline(r.x_range(), r.bottom() + 3.0, Stroke::new(1.0, LINE));
        let y = r.center().y;
        text(q, pos2(r.left() + 4.0, y), Align2::LEFT_CENTER, i18n::datetime(p.ev.t), body(13.0), DIM);
        self.skin.fit(q, grade_tex(p.ev.grade), Rect::from_center_size(pos2(r.right() - 16.0, y), vec2(30.0, 30.0)));
        self.skin.fit(q, clear_tex(p.ev.clear), Rect::from_center_size(pos2(r.right() - 48.0, y), vec2(30.0, 30.0)));
        score(q, pos2(r.right() - 72.0, y + 10.0), 18.0, p.ev.score);
        let (m, c) = match p.kind {
            Kind::First => (t("primeira", "first", "初回").to_owned(), GOLD),
            Kind::Improved => (signed(p.score_gain() as i64), LIME),
            Kind::Replay => (t("sem recorde", "no new best", "更新なし").to_owned(), DIM),
            Kind::Unknown => (t("rejogada", "replayed", "再プレー").to_owned(), DIM),
        };
        text(q, pos2(r.right() - 160.0, y), Align2::RIGHT_CENTER, m, bold(12.0), c);
    }

    pub fn progress(&mut self, ui: &mut Ui, g: &Game, d: &Derived) {
        let today = Local::now().date_naive();
        let since = d.first_time().map_or(today, |t| local(t).date_naive());
        let day = if self.span == Span::All { today } else { self.day };
        let per = Period::new(self.span, day, since);
        ui.horizontal(|ui| {
            for (s, l) in [(Span::Day, t("DIA", "DAY", "日")), (Span::Week, t("SEMANA", "WEEK", "週")), (Span::Month, t("MÊS", "MONTH", "月")), (Span::All, t("TUDO", "ALL", "全期間"))] {
                if tab(ui, l, self.span == s, 104.0).clicked() {
                    self.span = s;
                }
            }
            if self.span != Span::All {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(per.next <= today, |ui| {
                        if tab(ui, "▶", false, 40.0).on_hover_text(t("Próximo período", "Next period", "次の期間")).clicked() {
                            self.day = per.step(false);
                        }
                    });
                    let title = egui::RichText::new(per.title()).font(bold(15.0));
                    ui.add_sized(vec2(250.0, 34.0), egui::Label::new(title));
                    ui.add_enabled_ui(per.first > since, |ui| {
                        if tab(ui, "◀", false, 40.0).on_hover_text(t("Período anterior", "Previous period", "前の期間")).clicked() {
                            self.day = per.step(true);
                        }
                    });
                });
            }
        });
        let (from, to) = per.range();
        let now = d.stats(from, to);
        let old = per.previous().map(|p| {
            let (a, b) = p.range();
            d.stats(a, b)
        });
        ScrollArea::vertical().id_salt((self.span as u8, from)).auto_shrink(false).show(ui, |ui| {
            if from < d.since {
                note(ui, d.since);
            }
            let diff = |a: u64, b: Option<u64>| {
                b.map(|b| {
                    let x = a as i64 - b as i64;
                    let s = if x == 0 { t("igual", "same", "変化なし").into() } else { signed(x) };
                    (format!("{s} {}", per.versus()), x > 0)
                })
            };
            let vf_note = Some((tf!("total {}", "total {}", "合計 {}", vf(now.vf_to)), now.vf_gain() > 0));
            // Before the tracker there is no way to know if a play was a new best: showing 0 would be a lie.
            let known = |start: i64, n: u32| (start >= d.since || n > 0).then_some(n as u64);
            let records = match known(from, now.improved) {
                None => ("—".to_owned(), Some((t("sem dados desta época", "no data from this time", "当時のデータなし").to_owned(), false))),
                Some(n) => {
                    let prev = per.previous().filter(|p| p.range().0 >= d.since).and(old);
                    (thousands(n), diff(n, prev.map(|o| o.improved as u64)))
                }
            };
            let tiles = [
                (t("Ganho de VOLFORCE", "VOLFORCE gain", "VOLFORCE増加"), signed_vf(now.vf_gain()), vf_note, t("Quanto o seu total subiu no período", "How much your total went up in this period", "期間中の合計の増加量")),
                (t("Jogadas registradas", "Recorded plays", "記録プレー数"), thousands(now.plays as u64), diff(now.plays as u64, old.map(|o| o.plays as u64)), ""),
                (t("Recordes superados", "New bests", "自己ベスト更新"), records.0, records.1, t("Jogadas que melhoraram um resultado que você já tinha", "Plays that improved a result you already had", "既存の記録を更新したプレー")),
                (t("Charts novos", "New charts", "新規譜面"), thousands(now.new_charts as u64), diff(now.new_charts as u64, old.map(|o| o.new_charts as u64)), t("Charts jogados pela primeira vez", "Charts played for the first time", "初めてプレーした譜面")),
                (t("Score médio", "Average score", "平均スコア"), thousands(now.avg_score as u64), diff(now.avg_score as u64, old.map(|o| o.avg_score as u64).filter(|v| *v > 0)), t("Média do recorde nos charts jogados no período", "Average best score on the charts played in this period", "期間中にプレーした譜面の自己ベスト平均")),
                (t("Grades S", "S grades", "グレードS"), thousands(now.s as u64), diff(now.s as u64, old.map(|o| o.s as u64)), t("Charts que chegaram a S", "Charts that reached S", "Sに到達した譜面")),
                ("Ultimate Chain", thousands(now.uc as u64), diff(now.uc as u64, old.map(|o| o.uc as u64)), t("Charts que chegaram a UC ou Perfect", "Charts that reached UC or Perfect", "UCまたはPUCに到達した譜面")),
                ("Perfect", thousands(now.puc as u64), diff(now.puc as u64, old.map(|o| o.puc as u64)), t("Charts que chegaram a Perfect", "Charts that reached Perfect", "PUCに到達した譜面")),
            ];
            let (cols, w) = columns(ui, 178.0, 4);
            for row in tiles.chunks(cols) {
                ui.horizontal(|ui| {
                    for (l, v, dl, h) in row {
                        tile(ui, vec2(w, 82.0), l, v, dl.clone(), h);
                    }
                });
            }

            ui.add_space(4.0);
            heading(ui, "VOLFORCE", "");
            let a = d.vf.partition_point(|v| v.0 < from);
            let b = d.vf.partition_point(|v| v.0 < to);
            let short = self.span == Span::Day;
            charts::volforce_line(
                ui,
                230.0,
                Line {
                    from,
                    to,
                    start: now.vf_from,
                    points: &d.vf[a..b],
                    end: Local::now().timestamp_millis().min(to),
                    ticks: &per.ticks(),
                    when: &|t| if short { i18n::time(t) } else { i18n::datetime(t) },
                },
            );

            ui.add_space(4.0);
            let sub = match now.days {
                0 => String::new(),
                1 => t("1 dia jogado", "1 day played", "1日プレー").into(),
                n => tf!("{n} dias jogados", "{n} days played", "{n}日プレー"),
            };
            heading(ui, t("ATIVIDADE", "ACTIVITY", "プレー状況"), &sub);
            charts::bars(ui, 190.0, &per.bars(&d.activity(from, to)), (t("jogada", "play", "プレー"), t("jogadas", "plays", "プレー")));

            // Biggest gains first; then the new ones; finally the rest, most recent first.
            let mut plays = d.between(from, to).to_vec();
            plays.sort_by_key(|p| {
                let rank = match p.kind {
                    Kind::Improved => 0,
                    Kind::First => 1,
                    Kind::Unknown => 2,
                    Kind::Replay => 3,
                };
                (rank, std::cmp::Reverse(p.score_gain()), std::cmp::Reverse(p.ev.t))
            });
            if !plays.is_empty() {
                ui.add_space(4.0);
                heading(ui, t("RESULTADOS DO PERÍODO", "RESULTS IN THIS PERIOD", "期間中のリザルト"), t("recordes superados primeiro, depois charts novos", "new bests first, then new charts", "自己ベスト更新、新規譜面の順"));
                let limit = if self.show_all { 400 } else { 12 };
                for p in plays.iter().take(limit) {
                    self.play_row(ui, g, p);
                }
                if plays.len() > 12 {
                    ui.horizontal(|ui| {
                        let l = if self.show_all { t("MOSTRAR MENOS", "SHOW LESS", "閉じる") } else { t("MOSTRAR MAIS", "SHOW MORE", "もっと見る") };
                        if tab(ui, l, false, 180.0).clicked() {
                            self.show_all = !self.show_all;
                        }
                        if self.show_all && plays.len() > limit {
                            let s = tf!("Mostrando {limit} de {}", "Showing {limit} of {}", "{limit}件を表示(全{}件)", thousands(plays.len() as u64));
                            ui.label(egui::RichText::new(s).color(DIM));
                        }
                    });
                }
            }
            ui.add_space(12.0);
        });
    }

    pub fn assets(&mut self, ui: &mut Ui, g: &Game) {
        self.category = self.category.min(g.assets().len().saturating_sub(1));
        let cats: Vec<(usize, String)> = g
            .assets()
            .iter()
            .enumerate()
            .map(|(i, c)| (i, format!("{} ({})", c.name(), thousands(c.items.len() as u64))))
            .collect();
        let cats: Vec<(usize, &str)> = cats.iter().map(|(i, s)| (*i, s.as_str())).collect();
        ui.horizontal(|ui| {
            combo(ui, "cat", 300.0, &mut self.category, &cats);
            let hint = egui::RichText::new(t("Buscar por nome ou arquivo", "Search by name or file", "名前・ファイル名で検索")).color(FAINT);
            ui.add_sized(
                vec2(ui.available_width(), 32.0),
                egui::TextEdit::singleline(&mut self.asset_text).hint_text(hint).margin(egui::Margin::symmetric(10, 7)),
            );
        });
        let Some(cat) = g.assets().get(self.category) else { return };
        let needle = self.asset_text.trim().to_lowercase();
        let items: Vec<usize> = (0..cat.items.len()).filter(|i| cat.items[*i].matches(&needle)).collect();
        if items.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| ui.label(t("Nenhum asset com esse nome.", "No asset with that name.", "該当する素材がありません。")));
        }
        let (cols, w) = {
            let (n, w) = columns(ui, 158.0, 12);
            (n, (w - 12.0 / n as f32).floor())
        };
        let h = w + 26.0;
        ScrollArea::vertical().id_salt(self.category).auto_shrink(false).show_rows(
            ui,
            h,
            items.len().div_ceil(cols),
            |ui, rows| {
                for row in rows {
                    ui.horizontal(|ui| {
                        for i in items.iter().skip(row * cols).take(cols) {
                            let a = &cat.items[*i];
                            let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                            let resp = clickable(resp, &a.name);
                            let tex = self.images.get(&a.path, 256);
                            let q = ui.painter();
                            let hot = resp.hovered() || resp.has_focus();
                            q.rect(r, 0.0, PANEL, Stroke::new(1.0, if hot { LIME } else { LINE }), egui::StrokeKind::Inside);
                            if let Some(t) = &tex {
                                let area = Rect::from_min_size(r.min + vec2(6.0, 6.0), vec2(w - 12.0, w - 12.0));
                                let s = t.resolution_vec2();
                                let k = (area.width() / s.x).min(area.height() / s.y);
                                q.image(t.id(), Rect::from_center_size(area.center(), s * k), FULL_UV, Color32::WHITE);
                            }
                            text_fit(q, pos2(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, &a.name, body(12.0), if hot { TEXT } else { DIM }, w - 12.0);
                            if resp.clicked() {
                                self.viewer = Some((self.category, *i));
                            }
                        }
                    });
                }
            },
        );
    }

    pub fn viewer_popup(&mut self, ctx: &egui::Context, g: &Game) {
        let Some(a) = self.viewer.and_then(|(c, i)| g.assets().get(c)?.items.get(i)) else { return };
        let screen = ctx.content_rect();
        let size = vec2((screen.width() - 80.0).min(900.0), (screen.height() - 220.0).min(1100.0));
        let mut close = false;
        let m = egui::Modal::new(egui::Id::unique("asset")).frame(popup_frame()).show(ctx, |ui| {
            ui.set_width(size.x);
            ui.add(egui::Label::new(egui::RichText::new(&a.name).font(bold(19.0))).truncate());
            let tex = self.images.get(&a.path, 2048);
            let fit = tex.as_ref().map_or(vec2(size.x, 300.0), |t| {
                let s = t.resolution_vec2();
                vec2(size.x, s.y * (size.x / s.x).min(size.y / s.y).min(2.0))
            });
            let (r, _) = ui.allocate_exact_size(fit, Sense::hover());
            if let Some(t) = tex {
                let s = t.resolution_vec2();
                let k = (r.width() / s.x).min(r.height() / s.y).min(2.0);
                ui.painter().image(t.id(), Rect::from_center_size(r.center(), s * k), FULL_UV, Color32::WHITE);
            } else {
                text(ui.painter(), r.center(), Align2::CENTER_CENTER, t("Carregando…", "Loading…", "読み込み中…"), body(14.0), DIM);
            }
            let rel = a.path.strip_prefix(&g.dir).unwrap_or(&a.path).display().to_string();
            let rel = if cfg!(windows) { rel.replace('/', "\\") } else { rel };
            ui.add(egui::Label::new(egui::RichText::new(rel).color(DIM)).truncate().selectable(true));
            ui.horizontal(|ui| {
                if tab(ui, t("ABRIR PASTA", "OPEN FOLDER", "フォルダーを開く"), false, 170.0).clicked() {
                    reveal(&a.path);
                }
                if let Some(id) = a.song
                    && tab(ui, t("VER MÚSICA", "SEE SONG", "曲を見る"), false, 170.0).clicked()
                {
                    let slot = g.song(id).and_then(|s| s.charts.last()).map_or(0, |c| c.slot);
                    self.open_song((id, slot));
                    close = true;
                }
                close |= tab(ui, t("FECHAR", "CLOSE", "閉じる"), true, 130.0).clicked();
            });
        });
        if close || m.should_close() {
            self.viewer = None;
        }
    }

    /// Summary shown when the game is closed.
    pub fn session_popup(&mut self, ctx: &egui::Context, g: &Game, d: &Derived) {
        let Some((from, to)) = self.session else { return };
        let mut plays = d.between(from, to).to_vec();
        plays.sort_by_key(|p| (p.kind == Kind::Replay, std::cmp::Reverse((p.score_gain(), p.ev.t))));
        let st = d.stats(from, to);
        let screen = ctx.content_rect();
        let w = (screen.width() - 60.0).min(860.0);
        let mut close = false;
        let m = egui::Modal::new(egui::Id::unique("session")).frame(popup_frame()).show(ctx, |ui| {
            ui.set_width(w);
            let (r, _) = ui.allocate_exact_size(vec2(w, 92.0), Sense::hover());
            self.skin.cover(ui.painter(), "top_arc", r, 0.35, Color32::WHITE);
            text(ui.painter(), r.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, "SESSION RESULT", display(24.0), BG);
            let tiles = [
                (t("Jogadas", "Plays", "プレー数"), plays.len().to_string()),
                (t("Recordes superados", "New bests", "自己ベスト更新"), st.improved.to_string()),
                (t("Charts novos", "New charts", "新規譜面"), st.new_charts.to_string()),
                ("VOLFORCE", signed_vf(st.vf_gain())),
            ];
            let tw = (w - 24.0) / 4.0;
            ui.horizontal(|ui| {
                for (l, v) in &tiles {
                    tile(ui, vec2(tw, 64.0), l, v, None, "");
                }
            });
            ScrollArea::vertical().max_height((screen.height() - 380.0).max(150.0)).show(ui, |ui| {
                for p in &plays {
                    self.play_row(ui, g, p);
                }
            });
            ui.horizontal(|ui| {
                close = tab(ui, t("FECHAR", "CLOSE", "閉じる"), true, 160.0).clicked();
                if tab(ui, t("VER EVOLUÇÃO", "SEE PROGRESS", "推移を見る"), false, 170.0).clicked() {
                    (self.tab, self.span, self.day) = (Tab::Progress, Span::Day, local(to).date_naive());
                    close = true;
                }
            });
        });
        if close || m.should_close() {
            self.session = None;
        }
    }

    pub fn settings(&mut self, ui: &mut Ui) {
        ui.painter().rect_filled(ui.max_rect().expand(8.0), 0.0, BG.gamma_multiply(0.82));
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let (dir, mut refid, mut auto, mut discord, profiles, history) = {
                let s = self.shared.store();
                (s.cfg.game_dir.clone(), s.cfg.refid.clone(), s.cfg.auto_sync, s.cfg.discord, s.profiles.clone(), s.history_path(&s.cfg.refid))
            };
            let playing = self.shared.playing.load(std::sync::atomic::Ordering::Relaxed);
            heading(ui, t("IDIOMA", "LANGUAGE", "言語"), "");
            let old = i18n::lang();
            ui.horizontal(|ui| {
                for (l, name) in LANGS {
                    if tab(ui, name, old == l, 150.0).clicked() && old != l {
                        i18n::set(l);
                        let saved = {
                            let mut s = self.shared.store();
                            s.cfg.lang = l;
                            s.save_config()
                        };
                        if let Err(e) = saved {
                            self.shared.state().error = Some(e);
                        }
                    }
                }
            });
            ui.add_space(14.0);
            heading(ui, t("PASTA DO JOGO", "GAME FOLDER", "ゲームフォルダー"), "");
            let shown = if dir.as_os_str().is_empty() { t("Nenhuma pasta escolhida", "No folder chosen", "フォルダー未選択").into() } else { dir.display().to_string() };
            ui.add(egui::Label::new(shown).wrap());
            // Without a desktop portal or zenity there is no window to choose a folder: typing always works.
            #[cfg(not(windows))]
            {
                let id = ui.scope_id().with("typed folder");
                let mut typed: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
                let hint = t("Ou digite o caminho e aperte Enter", "Or type the path and press Enter", "またはパスを入力してEnter");
                let r = ui.add(egui::TextEdit::singleline(&mut typed).hint_text(hint).desired_width(460.0));
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !typed.trim().is_empty() {
                    let p = std::path::PathBuf::from(typed.trim());
                    self.shared.store().cfg.game_dir = crate::game::find_game_dir(&p).unwrap_or(p);
                    typed.clear();
                    self.reload_game(ui.ctx());
                }
                ui.data_mut(|d| d.insert_temp(id, typed));
            }
            if tab(ui, t("ESCOLHER PASTA", "CHOOSE FOLDER", "フォルダーを選択"), false, 200.0).clicked()
                && let Some(p) = rfd::FileDialog::new().set_directory(&dir).pick_folder()
            {
                // Also accepts a subfolder of the game.
                let p = crate::game::find_game_dir(&p).unwrap_or(p);
                self.shared.store().cfg.game_dir = p;
                self.reload_game(ui.ctx());
            }

            ui.add_space(14.0);
            heading(ui, t("SINCRONIZAÇÃO", "SYNC", "同期"), "");
            if ui.checkbox(&mut auto, t("Atualizar os scores quando o jogo fechar", "Update scores when the game closes", "ゲーム終了時にスコアを更新する")).changed() {
                let mut s = self.shared.store();
                s.cfg.auto_sync = auto;
                if let Err(e) = s.save_config() {
                    self.shared.state().error = Some(e);
                }
            }
            ui.label(egui::RichText::new(t("O Nabla Tracker precisa estar aberto (pode ficar minimizado) quando você fechar o jogo. Se não estiver, ele atualiza na próxima vez que for aberto.", "Nabla Tracker must be open (minimized is fine) when you close the game. If it is not, it updates the next time you open it.", "ゲーム終了時にNabla Trackerを起動しておいてください(最小化可)。起動していない場合は、次回起動時に更新します。")).color(DIM));
            let last = self.shared.state().last_sync;
            if let Some(at) = last {
                ui.label(egui::RichText::new(tf!("Última atualização: {}", "Last update: {}", "最終更新: {}", i18n::datetime(at))).color(DIM));
            }
            if tab(ui, t("ATUALIZAR AGORA", "UPDATE NOW", "今すぐ更新"), true, 200.0).clicked() {
                self.sync_now();
            }

            ui.add_space(14.0);
            heading(ui, "DISCORD", "");
            if ui.checkbox(&mut discord, t("Mostrar no Discord o que estou jogando", "Show what I am playing on Discord", "プレー中の内容をDiscordに表示する")).changed() {
                let mut s = self.shared.store();
                s.cfg.discord = discord;
                if let Err(e) = s.save_config() {
                    self.shared.state().error = Some(e);
                }
            }
            ui.label(egui::RichText::new(t("Mostra a tela do jogo, a música e a capa. O Discord busca as capas em fairyjoke.net e no site oficial do jogo.", "Shows the game screen, the song and the jacket. Discord fetches the jackets from fairyjoke.net and from the official game site.", "ゲーム画面、楽曲、ジャケットを表示します。ジャケットはDiscordがfairyjoke.netと公式サイトから取得します。")).color(DIM));
            let status = self.shared.state().discord;
            if discord && playing && let Some(s) = status {
                ui.label(egui::RichText::new(s.text()).color(if s == crate::presence::Status::Shown { LIME } else { DIM }));
            }

            if profiles.len() > 1 {
                ui.add_space(14.0);
                heading(ui, t("PERFIL", "PROFILE", "プロフィール"), "");
                let opts: Vec<(String, &str)> = profiles.iter().map(|p| (p.refid.clone(), p.name.as_str())).collect();
                let old = refid.clone();
                combo(ui, "profile", 260.0, &mut refid, &opts);
                if old != refid {
                    self.shared.store().cfg.refid = refid;
                    self.sync_now();
                }
            }

            ui.add_space(14.0);
            heading(ui, t("SEUS DADOS", "YOUR DATA", "データ"), "");
            ui.add(egui::Label::new(t(
                "O tracker só lê os arquivos do jogo. A única coisa que ele grava é o save do Asphyxia, quando você aplica uma troca na aba VISUAL, e antes disso guarda uma cópia na pasta \"backups\". O histórico fica neste arquivo:",
                "The tracker only reads the game files. The only thing it writes is the Asphyxia save, when you apply a change in the LOOK tab, and it first keeps a copy in the \"backups\" folder. Your history is in this file:",
                "トラッカーはゲームのファイルを読むだけです。書き込むのは「カスタム」タブで変更を適用したときのAsphyxiaのセーブのみで、その前に「backups」フォルダーへコピーを保存します。履歴ファイル:",
            )).wrap());
            ui.add(egui::Label::new(egui::RichText::new(history.display().to_string()).color(DIM)).wrap());
            if history.is_file() && tab(ui, t("ABRIR PASTA", "OPEN FOLDER", "フォルダーを開く"), false, 200.0).clicked() {
                reveal(&history);
            }

            ui.add_space(14.0);
            heading(ui, t("CRÉDITOS", "CREDITS", "クレジット"), "");
            ui.label(egui::RichText::new(t("Imagens e músicas: SOUND VOLTEX, © Konami Arcade Games, lidas da sua pasta do jogo; nenhuma vem com o programa. Projeto não oficial. Fontes Michroma e M PLUS 1p (SIL Open Font License).", "Images and music: SOUND VOLTEX, © Konami Arcade Games, read from your game folder; none comes with the program. Unofficial project. Fonts Michroma and M PLUS 1p (SIL Open Font License).", "画像・楽曲: SOUND VOLTEX © Konami Arcade Games(お使いのゲームフォルダーから読み込み。本ソフトには含まれません)。非公式プロジェクトです。フォント: Michroma、M PLUS 1p(SIL Open Font License)。")).color(DIM));
            ui.add_space(12.0);
        });
    }
}

fn count(n: usize) -> String {
    if n == 1 { t("1 jogada registrada", "1 recorded play", "1プレー").into() } else { tf!("{n} jogadas registradas", "{n} recorded plays", "{n}プレー") }
}

fn popup_frame() -> egui::Frame {
    egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LIME)).inner_margin(14.0)
}

/// Notice that the period includes data from before the tracker was installed.
pub fn note(ui: &mut Ui, since: i64) {
    let msg = tf!(
        "Antes de {} o histórico é reconstruído: o Asphyxia só guarda a primeira e a última jogada de cada chart, então os números desses dias são aproximados.",
        "Before {} the history is reconstructed: Asphyxia only keeps the first and the last play of each chart, so the numbers for those days are approximate.",
        "{}より前の履歴は復元データです。Asphyxiaは各譜面の初回と最終プレーしか保存しないため、その期間の数値は概算です。",
        i18n::datetime(since)
    );
    egui::Frame::new().fill(Color32::from_rgb(0x2a, 0x24, 0x10)).stroke(Stroke::new(1.0, GOLD.gamma_multiply(0.5))).inner_margin(10.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(egui::RichText::new(msg).font(body(12.5))).wrap());
    });
}

pub fn combo<T: PartialEq + Clone>(ui: &mut Ui, id: &str, width: f32, value: &mut T, opts: &[(T, &str)]) {
    let cur = opts.iter().find(|o| o.0 == *value).map_or("—", |o| o.1);
    egui::ComboBox::from_id_salt(id).width(width).selected_text(cur).truncate().show_ui(ui, |ui| {
        for (v, l) in opts {
            ui.selectable_value(value, v.clone(), *l);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, OutputCommand, PointerButton};

    /// Right-clicks a song, then clicks a point below; returns what was copied.
    fn pick(dy: f32) -> Vec<String> {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut frame = |events: Vec<Event>| {
            time += 0.05;
            let screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 600.0)));
            let input = egui::RawInput { screen_rect, time: Some(time), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let (_, resp) = ui.allocate_exact_size(vec2(400.0, 92.0), Sense::click());
                copy_menu(&resp, 7, "ボ", "立秋 feat.ちょこ");
            });
            out.textures_delta.clear();
            let copied = out.platform_output.commands.into_iter();
            copied.filter_map(|c| if let OutputCommand::CopyText(s) = c { Some(s) } else { None }).collect::<Vec<_>>()
        };
        let press = |pos, button, pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        let (song, item) = (pos2(60.0, 40.0), pos2(75.0, 40.0 + dy));
        let mut out = vec![];
        for (pos, button) in [(song, PointerButton::Secondary), (item, PointerButton::Primary)] {
            for events in [vec![Event::PointerMoved(pos)], vec![press(pos, button, true)], vec![press(pos, button, false)], vec![], vec![]] {
                out.extend(frame(events));
            }
        }
        assert_eq!(just_copied(&ctx, 7), !out.is_empty());
        assert!(!just_copied(&ctx, 8));
        out
    }

    #[test]
    fn the_menu_copies_title_and_artist() {
        let mut all: Vec<String> = (0..40).flat_map(|i| pick(i as f32 * 4.0)).collect();
        all.dedup();
        assert_eq!(all, ["ボ", "立秋 feat.ちょこ", "ボ / 立秋 feat.ちょこ"]);
    }
}
