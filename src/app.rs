//! Interface state, window frame and navigation.

use crate::game::Game;
use crate::images::Images;
use crate::period::Span;
use crate::store::{ChartKey, Derived, Store, local};
use crate::theme::{self, *};
use crate::coach::{Most, Report, Taste};
use crate::custom::{Changes, Options};
use crate::i18n::{self, Lang, t};
use crate::tf;
use crate::watcher::{self, Shared, Why};
use chrono::{Local, NaiveDate};
use eframe::egui::{self, Align2, Color32, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Home,
    Songs,
    Progress,
    Discover,
    Coach,
    Look,
    Options,
    #[cfg(windows)]
    Record,
    Assets,
    Settings,
}

/// Recording uses Windows features, so its tab only exists there.
const TABS: &[Tab] = &[
    Tab::Home,
    Tab::Songs,
    Tab::Progress,
    Tab::Discover,
    Tab::Coach,
    Tab::Look,
    Tab::Options,
    #[cfg(windows)]
    Tab::Record,
    Tab::Assets,
    Tab::Settings,
];

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Home => t("PAINEL", "HOME", "ホーム"),
            Tab::Songs => t("MÚSICAS", "SONGS", "楽曲"),
            Tab::Progress => t("EVOLUÇÃO", "PROGRESS", "推移"),
            Tab::Discover => t("PARA VOCÊ", "FOR YOU", "おすすめ"),
            Tab::Coach => t("TREINO", "TRAINING", "トレーニング"),
            Tab::Look => t("VISUAL", "LOOK", "カスタム"),
            Tab::Options => t("OPÇÕES", "OPTIONS", "オプション"),
            #[cfg(windows)]
            Tab::Record => t("GRAVAR", "RECORD", "録画"),
            Tab::Assets => t("ASSETS", "ASSETS", "素材"),
            Tab::Settings => t("AJUSTES", "SETTINGS", "設定"),
        }
    }

    /// Banner at the top, in English like in the game.
    fn banner(self) -> &'static str {
        match self {
            Tab::Home => "PLAY DATA",
            Tab::Songs => "MUSIC DATABASE",
            Tab::Progress => "PROGRESS",
            Tab::Discover => "RECOMMENDED",
            Tab::Coach => "TRAINING",
            Tab::Look => "CUSTOMIZE",
            Tab::Options => "GAME OPTIONS",
            #[cfg(windows)]
            Tab::Record => "RECORDING",
            Tab::Assets => "ASSET GALLERY",
            Tab::Settings => "SETTINGS",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Any,
    Played,
    NotPlayed,
    NotCleared,
    Cleared,
    AaaPlus,
    Uc,
    Puc,
    NotUc,
    S,
    NotS,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Recent,
    LastPlayed,
    Title,
    Artist,
    LevelDown,
    LevelUp,
    ScoreDown,
    ScoreUp,
    Force,
}

#[derive(Clone, PartialEq)]
pub struct Filter {
    pub text: String,
    /// Difficulty slot, or any of them.
    pub slot: Option<u8>,
    pub min: u8,
    pub max: u8,
    pub version: Option<u8>,
    pub status: Status,
    pub sort: Sort,
}

impl Default for Filter {
    fn default() -> Self {
        Self { text: String::new(), slot: None, min: 1, max: 20, version: None, status: Status::Any, sort: Sort::Recent }
    }
}

pub struct App {
    pub shared: Arc<Shared>,
    pub skin: Skin,
    pub images: Images,
    pub game: Option<Arc<Game>>,
    pub game_err: Option<String>,
    game_rx: Option<Receiver<Result<Arc<Game>, String>>>,
    pub tab: Tab,
    pub filter: Filter,
    /// Filtered list (indexes into `game.songs`), rebuilt when the filter or the scores change.
    pub found: Option<(Filter, *const Derived, Vec<usize>)>,
    pub scroll_top: bool,
    pub selected: Option<ChartKey>,
    pub span: Span,
    pub day: NaiveDate,
    pub category: usize,
    pub asset_text: String,
    pub viewer: Option<(usize, usize)>,
    pub session: Option<(i64, i64)>,
    pub show_all: bool,
    /// Expensive analyses, redone only when the scores (or the period) change.
    pub taste: Option<(*const Derived, Taste)>,
    pub most: Option<(*const Derived, bool, Vec<Most>)>,
    pub most_recent: bool,
    pub rec_page: usize,
    pub week: NaiveDate,
    pub report: Option<(*const Derived, NaiveDate, Report)>,
    /// Customization options; loaded when the tab opens and dropped when it closes.
    pub custom: Option<(Lang, Options)>,
    pub slot: usize,
    pub draft: Changes,
    pub option_draft: Changes,
    pub look_text: String,
    fonts_ok: bool,
    #[cfg(feature = "shots")]
    pub scroll_end: bool,
    #[cfg(feature = "shots")]
    shots: Option<shots::Shots>,
}

impl App {
    pub fn new(ctx: &egui::Context, store: Store) -> Self {
        i18n::set(store.cfg.lang);
        theme::install(ctx, false);
        let c = ctx.clone();
        let shared = Shared::new(store, move || c.request_repaint());
        let mut app = Self {
            skin: Skin::new(ctx),
            images: Images::new(ctx),
            shared: shared.clone(),
            game: None,
            game_err: None,
            game_rx: None,
            tab: Tab::Home,
            filter: Filter::default(),
            found: None,
            scroll_top: false,
            selected: None,
            span: Span::Month,
            day: Local::now().date_naive(),
            category: 0,
            asset_text: String::new(),
            viewer: None,
            session: None,
            show_all: false,
            taste: None,
            most: None,
            most_recent: false,
            rec_page: 0,
            week: Local::now().date_naive(),
            report: None,
            custom: None,
            slot: 0,
            draft: Changes::new(),
            option_draft: Changes::new(),
            look_text: String::new(),
            fonts_ok: false,
            #[cfg(feature = "shots")]
            scroll_end: false,
            #[cfg(feature = "shots")]
            shots: shots::Shots::from_env(),
        };
        app.reload_game(ctx);
        watcher::spawn(shared.clone());
        crate::presence::spawn(shared.clone());
        #[cfg(windows)]
        crate::record::spawn(shared);
        app
    }

    /// Reloads the game catalog and the scores without blocking the window.
    pub fn reload_game(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        self.game_rx = Some(rx);
        self.game = None;
        self.game_err = None;
        self.found = None;
        self.viewer = None;
        self.custom = None;
        (self.taste, self.most, self.report) = (None, None, None);
        let (shared, ctx) = (self.shared.clone(), ctx.clone());
        let dir = shared.store().cfg.game_dir.clone();
        self.skin.set_dir(&dir);
        std::thread::spawn(move || {
            shared.sync(Why::Synced);
            let game = Game::load(&dir).map(Arc::new);
            *shared.songs() = game.as_ref().ok().cloned();
            let _ = tx.send(game);
            ctx.request_repaint();
        });
    }

    pub fn sync_now(&self) {
        let shared = self.shared.clone();
        std::thread::spawn(move || shared.sync(Why::Synced));
    }

    pub fn open_song(&mut self, key: ChartKey) {
        self.selected = Some(key);
        self.tab = Tab::Songs;
        self.session = None;
    }

    pub fn jacket(&mut self, path: Option<PathBuf>, max: u32) -> Option<egui::TextureHandle> {
        path.and_then(|p| self.images.get(&p, max))
    }

    fn header(&mut self, ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 118.0), Sense::hover());
        let p = ui.painter();
        self.skin.header(p, r);
        let title = self.tab.banner();
        text(p, pos2(r.center().x, r.top() + 34.0), Align2::CENTER_CENTER, title, display(24.0), BG);

        let logo = Rect::from_min_size(r.min + vec2(18.0, 12.0), vec2(168.0, 44.0));
        self.skin.fit(p, "logo", logo);

        let playing = self.shared.playing.load(Ordering::Relaxed);
        let (label, dot) = if playing { (t("JOGO ABERTO", "GAME RUNNING", "ゲーム起動中"), GOLD) } else { (t("AGUARDANDO O JOGO", "WAITING FOR GAME", "ゲーム待機中"), LIME) };
        #[cfg(windows)]
        let (label, dot) =
            if self.shared.recorder().now.is_some() { (t("GRAVANDO", "RECORDING", "録画中"), RED) } else { (label, dot) };
        let pill = Rect::from_min_size(pos2(r.right() - 196.0, r.top() + 18.0), vec2(178.0, 30.0));
        cut_rect(p, pill, 8.0, BG.gamma_multiply(0.88), egui::Stroke::new(1.0, dot));
        p.circle_filled(pos2(pill.left() + 17.0, pill.center().y), 4.0, dot);
        text(p, pos2(pill.left() + 30.0, pill.center().y), Align2::LEFT_CENTER, label, bold(12.0), TEXT);
    }

    fn nav(&mut self, ui: &mut Ui) {
        // In narrow windows the tabs go on two rows.
        let per_row = if ui.available_width() < 960.0 { TABS.len().div_ceil(2) } else { TABS.len() };
        let w = (ui.available_width() - 32.0 - 6.0 * (per_row - 1) as f32) / per_row as f32;
        for row in TABS.chunks(per_row) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add_space(10.0);
                for x in row {
                    if tab(ui, x.label(), self.tab == *x, w).clicked() {
                        self.tab = *x;
                    }
                }
            });
            ui.add_space(4.0);
        }
    }

    fn footer(&self, ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 0.0, Color32::from_rgb(6, 8, 5));
        p.hline(r.x_range(), r.top(), egui::Stroke::new(1.0, LIME_DEEP));
        let st = self.shared.state();
        let (msg, c) = match &st.error {
            Some(e) => (e.clone(), WARN),
            None => (st.status.map(|s| s.text()).unwrap_or_default(), DIM),
        };
        let half = r.width() * 0.68;
        text_fit(p, pos2(r.left() + 18.0, r.center().y), Align2::LEFT_CENTER, &msg, body(12.0), c, half);
        if let Some(g) = &self.game {
            let s = tf!("{} músicas", "{} songs", "{}曲", thousands(g.songs.len() as u64));
            text(p, pos2(r.right() - 18.0, r.center().y), Align2::RIGHT_CENTER, s, body(12.0), DIM);
        }
    }

    fn loading(&self, ui: &mut Ui) {
        let r = ui.max_rect();
        let p = ui.painter();
        if let Some(e) = &self.game_err {
            text(p, r.center() - vec2(0.0, 24.0), Align2::CENTER_CENTER, t("PASTA DO JOGO NÃO ENCONTRADA", "GAME FOLDER NOT FOUND", "ゲームフォルダーが見つかりません"), display(18.0), TEXT);
            text_fit(p, r.center() + vec2(0.0, 8.0), Align2::CENTER_CENTER, e, body(13.0), WARN, r.width() - 40.0);
            text(p, r.center() + vec2(0.0, 34.0), Align2::CENTER_CENTER, t("Escolha a pasta em AJUSTES.", "Choose the folder in SETTINGS.", "「設定」でフォルダーを選んでください。"), body(14.0), DIM);
        } else {
            triangle(p, Rect::from_center_size(r.center() - vec2(0.0, 40.0), vec2(90.0, 80.0)), LIME);
            text(p, r.center() + vec2(0.0, 34.0), Align2::CENTER_CENTER, "NOW LOADING", display(16.0), LIME);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.images.begin_frame();
        if let Some(res) = self.game_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.game_rx = None;
            match res {
                Ok(g) => {
                    if !std::mem::replace(&mut self.fonts_ok, true) && theme::needs_more_glyphs(ui.ctx(), &g) {
                        theme::install(ui.ctx(), true);
                    }
                    self.game = Some(g);
                }
                Err(e) => self.game_err = Some(e),
            }
        }
        let (derived, finished) = {
            let mut st = self.shared.state();
            (st.derived.clone(), st.finished.take())
        };
        if let Some((a, b)) = finished {
            // Only interrupt with the summary if the session had at least one play.
            if !derived.between(a, b).is_empty() {
                self.session = Some((a, b));
                self.day = local(b).date_naive();
            }
        }

        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, BG);
        self.skin.cover(ui.painter(), "bg_dome", full, 1.0, Color32::WHITE.gamma_multiply(0.45));
        ui.spacing_mut().item_spacing.y = 0.0;
        self.header(ui);
        self.nav(ui);
        ui.add_space(12.0);

        let top = ui.cursor().top();
        let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - 28.0), full.max);
        let area = Rect::from_min_max(pos2(full.left() + 16.0, top), pos2(full.right() - 16.0, foot.top() - 8.0));
        ui.scope_builder(UiBuilder::new().max_rect(foot), |ui| self.footer(ui));
        ui.scope_builder(UiBuilder::new().max_rect(area).id_salt(self.tab as u8), |ui| {
            ui.set_clip_rect(area.expand2(vec2(8.0, 0.0)));
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            match (self.tab, self.game.clone()) {
                (Tab::Settings, _) => self.settings(ui),
                #[cfg(windows)]
                (Tab::Record, _) => self.record(ui),
                (_, None) => self.loading(ui),
                (Tab::Home, Some(g)) => self.home(ui, &g, &derived),
                (Tab::Songs, Some(g)) => self.songs(ui, &g, &derived),
                (Tab::Progress, Some(g)) => self.progress(ui, &g, &derived),
                (Tab::Discover, Some(g)) => self.discover(ui, &g, &derived),
                (Tab::Coach, Some(g)) => self.coach(ui, &g, &derived),
                (Tab::Look, Some(g)) => self.look(ui, &g, &derived),
                (Tab::Options, Some(_)) => self.options(ui, &derived),
                (Tab::Assets, Some(g)) => self.assets(ui, &g),
            }
        });
        if self.tab != Tab::Look {
            self.custom = None;
        }
        if let Some(g) = self.game.clone() {
            self.session_popup(ui.ctx(), &g, &derived);
            self.viewer_popup(ui.ctx(), &g);
        }
        #[cfg(feature = "shots")]
        self.run_shots(ui.ctx());
    }
}

#[cfg(feature = "shots")]
mod shots {
    use super::*;
    use std::sync::atomic::AtomicBool;

    pub struct Shots {
        dir: PathBuf,
        step: usize,
        wait: u32,
        saved: Arc<AtomicBool>,
    }

    impl Shots {
        pub fn from_env() -> Option<Self> {
            let dir = PathBuf::from(std::env::var_os("NABLA_SHOTS")?);
            let step = std::env::var("NABLA_STEP").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
            Some(Self { dir, step, wait: 0, saved: Arc::default() })
        }
    }

    impl App {
        pub fn run_shots(&mut self, ctx: &egui::Context) {
            let Some(mut s) = self.shots.take() else { return };
            ctx.request_repaint();
            if self.game.is_none() && self.game_err.is_none() {
                self.shots = Some(s);
                return;
            }
            const NAMES: [&str; 20] = [
                "home", "songs", "song", "progress_day", "progress_week", "progress_month", "progress_all",
                "assets", "asset", "settings", "session", "for_you", "training", "look_navigator", "look_card", "look_title", "look_stamp", "training_end", "record", "options",
            ];
            if s.wait == 0 {
                self.viewer = None;
                self.session = None;
                match s.step {
                    0 => self.tab = Tab::Home,
                    1 => self.tab = Tab::Songs,
                    2 => self.selected = self.shared.state().derived.plays.last().map(|p| p.ev.key()),
                    3 => (self.tab, self.span) = (Tab::Progress, Span::Day),
                    4 => self.span = Span::Week,
                    5 => self.span = Span::Month,
                    6 => self.span = Span::All,
                    7 => (self.tab, self.category) = (Tab::Assets, 1),
                    8 => self.viewer = Some((1, 3)),
                    9 => self.tab = Tab::Settings,
                    10 => {
                        self.tab = Tab::Home;
                        let t = self.shared.state().derived.last_time().unwrap_or(0);
                        self.session = Some((t - 2 * 3_600_000, t + 1));
                    }
                    11 => self.tab = Tab::Discover,
                    12 => self.tab = Tab::Coach,
                    13 => (self.tab, self.slot) = (Tab::Look, 0),
                    14 => {
                        self.slot = 1;
                        self.draft.insert(1, 5);
                    }
                    15 => self.slot = 2,
                    16 => self.slot = 8,
                    17 => {
                        self.tab = Tab::Coach;
                        self.scroll_end = true;
                    }
                    #[cfg(windows)]
                    18 => self.tab = Tab::Record,
                    19 => {
                        self.tab = Tab::Options;
                        self.option_draft.insert(crate::options::BRIGHTNESS, 1);
                    }
                    _ => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        return;
                    }
                }
            }
            s.wait += 1;
            if s.wait == 25 && !self.images.idle() {
                s.wait = 24;
            }
            if s.wait == 27 {
                let (path, done) = (s.dir.join(format!("{:02}_{}.png", s.step, NAMES[s.step])), s.saved.clone());
                ctx.request_screenshot(move |img| {
                    let raw: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                    let _ = image::save_buffer(
                        path,
                        &raw,
                        img.resolution()[0] as u32,
                        img.resolution()[1] as u32,
                        image::ExtendedColorType::Rgba8,
                    );
                    done.store(true, Ordering::Relaxed);
                });
            }
            if s.wait > 27 && s.saved.swap(false, Ordering::Relaxed) {
                s.step += 1;
                s.wait = 0;
            }
            self.shots = Some(s);
        }
    }
}
