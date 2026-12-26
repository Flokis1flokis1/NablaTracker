//! Appearance: colors, fonts, game textures and reusable pieces.

use eframe::egui::{
    self, Align2, Color32, ColorImage, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter,
    Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};
use eframe::epaint::text::{LayoutJob, TextWrapping};
use crate::i18n::{Lang, lang};
use crate::ifs::Package;
use image::RgbaImage;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0x0a, 0x0d, 0x09);
pub const PANEL: Color32 = Color32::from_rgb(0x14, 0x19, 0x12);
pub const PANEL_HI: Color32 = Color32::from_rgb(0x20, 0x28, 0x1c);
pub const LINE: Color32 = Color32::from_rgb(0x3a, 0x47, 0x31);
pub const LIME: Color32 = Color32::from_rgb(0xb9, 0xf2, 0x3e);
pub const LIME_DEEP: Color32 = Color32::from_rgb(0x4e, 0x6e, 0x17);
pub const TEXT: Color32 = Color32::from_rgb(0xef, 0xf4, 0xe8);
pub const DIM: Color32 = Color32::from_rgb(0x9f, 0xab, 0x97);
pub const FAINT: Color32 = Color32::from_rgb(0x5b, 0x66, 0x54);
pub const GOLD: Color32 = Color32::from_rgb(0xf6, 0xe0, 0x6a);
/// Only to show that it is recording.
#[cfg(windows)]
pub const RED: Color32 = Color32::from_rgb(0xff, 0x4b, 0x4b);
pub const WARN: Color32 = Color32::from_rgb(0xff, 0x9d, 0x5c);

pub const FULL_UV: Rect = Rect { min: Pos2::ZERO, max: pos2(1.0, 1.0) };

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
/// Wide font of the banners, in the style of the game.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

/// Where an image of the interface is in the game folder, the largest size it is shown at, and whether
/// to remove the empty space around it. No game image is part of this program.
fn source(name: &str) -> Option<(Origin, u32, bool)> {
    use Origin::{File, Packed};
    const WEB: &str = "plugins/sdvx@asphyxia/webui/asset";
    let packed = |pack, texture: &str, max, crop| Some((Packed(pack, texture.to_owned()), max, crop));
    let (kind, rest) = name.split_once('_').unwrap_or((name, ""));
    match (kind, rest) {
        ("grade" | "mark", _) => packed("ms_sel", name, 128, true),
        ("force", n) => packed("force", &format!("em6_{n}_i_eab"), 300, true),
        ("lv", d) => Some((File(format!("{WEB}/difficulty7/level_small_{d}.png")), 1024, false)),
        ("skill", _) => Some((File(format!("{WEB}/skill_lv/{name}.png")), 1024, false)),
        ("top", "arc") => packed("result", "cmn_titlebase", 2048, false),
        ("bg", "dome") => packed("ms_sel", "bg_temae", 2048, false),
        ("bg", "map") => packed("title", "bg_map_title", 2048, false),
        ("logo", _) => packed("title", "logo_parts_03", 1024, true),
        ("jk", "dummy") => Some((File("data/graphics/jk_dummy_b.png".into()), 256, false)),
        _ => None,
    }
}

enum Origin {
    File(String),
    /// Package in `data/graphics/ver07` and texture inside it.
    Packed(&'static str, String),
}

/// Removes the fully transparent borders.
fn trim(img: RgbaImage) -> RgbaImage {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, _) in img.enumerate_pixels().filter(|p| p.2.0[3] > 0) {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
    }
    if x0 >= x1 { img } else { image::imageops::crop_imm(&img, x0, y0, x1 - x0, y1 - y0).to_image() }
}

/// Images of the game used in the interface, read from the player's own game folder when they first show
/// up. When one is not there, the program draws something of its own in its place.
pub struct Skin {
    ctx: Context,
    dir: PathBuf,
    packs: RefCell<HashMap<&'static str, Option<Package>>>,
    ready: RefCell<HashMap<String, Option<TextureHandle>>>,
}

impl Skin {
    pub fn new(ctx: &Context) -> Self {
        Self { ctx: ctx.clone(), dir: PathBuf::new(), packs: RefCell::default(), ready: RefCell::default() }
    }

    pub fn set_dir(&mut self, dir: &Path) {
        *self = Self { dir: dir.to_path_buf(), ..Self::new(&self.ctx) };
    }

    fn read(&self, name: &str) -> Option<RgbaImage> {
        if self.dir.as_os_str().is_empty() {
            return None;
        }
        let (origin, max, crop) = source(name)?;
        let img = match origin {
            Origin::File(f) => image::open(self.dir.join(f)).ok()?.to_rgba8(),
            Origin::Packed(pack, texture) => {
                let mut packs = self.packs.borrow_mut();
                let path = self.dir.join(format!("data/graphics/ver07/{pack}.ifs"));
                packs.entry(pack).or_insert_with(|| Package::open(&path)).as_ref()?.image(&texture)?
            }
        };
        let img = if crop { trim(img) } else { img };
        let big = img.width().max(img.height());
        if big <= max {
            return Some(img);
        }
        let side = |n: u32| (n * max / big).max(1);
        Some(image::imageops::resize(&img, side(img.width()), side(img.height()), image::imageops::FilterType::Triangle))
    }

    pub fn get(&self, name: &str) -> Option<TextureHandle> {
        if let Some(t) = self.ready.borrow().get(name) {
            return t.clone();
        }
        let tex = self.read(name).map(|img| {
            let img = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            let opts = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
            self.ctx.load_texture(name, img, opts)
        });
        self.ready.borrow_mut().insert(name.to_owned(), tex.clone());
        tex
    }

    /// Draws centered in `rect`, keeping the proportions.
    pub fn fit(&self, p: &Painter, name: &str, rect: Rect) {
        let Some(t) = self.get(name) else { return stand_in(p, name, rect) };
        let s = t.resolution_vec2();
        let k = (rect.width() / s.x).min(rect.height() / s.y);
        p.image(t.id(), Rect::from_center_size(rect.center(), s * k), FULL_UV, Color32::WHITE);
    }

    /// Fills the whole `rect`, cropping the excess. `anchor_y`: 0 = top, 1 = bottom.
    pub fn cover(&self, p: &Painter, name: &str, rect: Rect, anchor_y: f32, tint: Color32) {
        let Some(t) = self.get(name) else {
            if name == "top_arc" {
                band(p, rect);
            }
            return;
        };
        let s = t.resolution_vec2();
        let k = (rect.width() / s.x).max(rect.height() / s.y);
        let (w, h) = (rect.width() / (s.x * k), rect.height() / (s.y * k));
        let (x, y) = ((1.0 - w) / 2.0, (1.0 - h) * anchor_y);
        p.image(t.id(), rect, Rect::from_min_size(pos2(x, y), vec2(w, h)), tint);
    }

    /// Background of the window's header.
    pub fn header(&self, p: &Painter, rect: Rect) {
        match self.get("top_arc") {
            Some(t) => {
                p.image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.18), pos2(1.0, 0.86)), Color32::WHITE);
            }
            None => band(p, rect),
        }
    }
}

/// Lime band that fades at the bottom, for when the game's header image is not available.
fn band(p: &Painter, r: Rect) {
    let mut m = egui::Mesh::default();
    for (y, c) in [(0.0, LIME), (0.55, Color32::from_rgb(0x8c, 0xbc, 0x2c)), (0.62, LIME_DEEP), (1.0, BG)] {
        let y = r.top() + r.height() * y;
        m.colored_vertex(pos2(r.left(), y), c);
        m.colored_vertex(pos2(r.right(), y), c);
    }
    for i in [0, 2, 4] {
        m.add_triangle(i, i + 1, i + 2);
        m.add_triangle(i + 1, i + 2, i + 3);
    }
    p.add(m);
}

/// Inverted triangle, the program's own mark.
pub fn triangle(p: &Painter, r: Rect, color: Color32) {
    let r = r.shrink(r.width() * 0.08);
    let points = vec![pos2(r.left(), r.top()), pos2(r.right(), r.top()), pos2(r.center().x, r.bottom())];
    p.add(Shape::closed_line(points, Stroke::new(r.width() * 0.09, color)));
}

/// Simple label shown in place of a game image that is not available.
fn stand_in(p: &Painter, name: &str, r: Rect) {
    let green = Color32::from_rgb(0x5f, 0xd0, 0x8a);
    let pink = Color32::from_rgb(0xff, 0x7a, 0xb8);
    let (label, color) = match name {
        "logo" => {
            text_fit(p, r.center(), Align2::CENTER_CENTER, "NABLA TRACKER", display(13.0), BG, r.width() + 8.0);
            return;
        }
        "jk_dummy" => return triangle(p, Rect::from_center_size(r.center(), r.size() * 0.5), LINE),
        "mark_no" | "grade_no" => ("–".to_owned(), FAINT),
        "mark_crash" => ("CR".into(), FAINT),
        "mark_comp" => ("C".into(), green),
        "mark_comp_ex" => ("EX".into(), Color32::from_rgb(0xc0, 0x8a, 0xff)),
        "mark_comp_ultra" => ("UL".into(), DIM),
        "mark_uc" => ("UC".into(), pink),
        "mark_puc" => ("PUC".into(), GOLD),
        _ => match name.split_once('_') {
            Some(("grade", g)) => (g.replace("_plus", "+").to_uppercase(), if g == "s" || g.starts_with("aaa") { GOLD } else { TEXT }),
            Some(("skill", n)) => (format!("SKILL {}", match n { "00" => "–", "12" => "∞", _ => n.trim_start_matches('0') }), LIME),
            Some(("force", n)) => (n.trim_start_matches('0').to_owned(), LIME),
            _ => return,
        },
    };
    let r = if name.starts_with("skill") { r.shrink2(vec2(3.0, 7.0)) } else { Rect::from_center_size(r.center(), Vec2::splat(r.width().min(r.height()) * 0.86)) };
    cut_rect(p, r, r.height() * 0.24, PANEL_HI, Stroke::new((r.height() * 0.04).max(1.0), color));
    let wide = p.layout_no_wrap(label.clone(), bold(20.0), color).size().x;
    let size = (20.0 * r.width() * 0.76 / wide.max(1.0)).min(r.height() * 0.6);
    text(p, r.center(), Align2::CENTER_CENTER, label, bold(size), color);
}

pub fn grade_tex(g: u8) -> &'static str {
    const G: [&str; 11] = [
        "grade_no", "grade_d", "grade_c", "grade_b", "grade_a", "grade_a_plus", "grade_aa", "grade_aa_plus",
        "grade_aaa", "grade_aaa_plus", "grade_s",
    ];
    G[(g as usize).min(10)]
}

pub fn clear_tex(c: u8) -> &'static str {
    const C: [&str; 7] =
        ["mark_no", "mark_crash", "mark_comp", "mark_comp_ex", "mark_comp_ultra", "mark_uc", "mark_puc"];
    C[(c as usize).min(6)]
}

/// VOLFORCE class (1–10) and its name.
pub fn force_class(milli: u32) -> (usize, &'static str) {
    const N: [&str; 10] = [
        "SIENNA", "COBALT", "DANDELION", "CYAN", "SCARLET", "CORAL", "ARGENTO", "ELDORA", "CRIMSON", "IMPERIAL",
    ];
    let i = [10, 12, 14, 15, 16, 17, 18, 19, 20].iter().filter(|v| milli >= **v * 1000).count();
    (i + 1, N[i])
}

/// Are there titles with letters (Korean, symbols) that the embedded fonts lack?
pub fn needs_more_glyphs(ctx: &Context, g: &crate::game::Game) -> bool {
    let charts = |s: &crate::game::Song| s.charts.iter().map(|c| format!("{}{}", c.effector, c.illustrator)).collect::<String>();
    let mut chars: Vec<char> = vec![];
    for s in &g.songs {
        chars.extend(s.title.chars().chain(s.artist.chars()).chain(charts(s).chars()).filter(|c| !c.is_ascii()));
    }
    chars.sort_unstable();
    chars.dedup();
    let font = body(14.0);
    ctx.fonts_mut(|f| chars.iter().any(|c| !f.has_glyph(&font, *c)))
}

/// Files of the fonts with symbols, Korean and the rest of Japanese.
#[cfg(windows)]
fn system_fonts() -> Vec<String> {
    ["seguisym.ttf", "malgun.ttf", "msgothic.ttc"].map(|f| format!("C:/Windows/Fonts/{f}")).to_vec()
}

/// The same, asking fontconfig, which every desktop distribution has. Without it, or without such
/// fonts installed, a few letters show up as empty boxes.
#[cfg(not(windows))]
fn system_fonts() -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for pattern in [":charset=2665", ":charset=2abe", ":lang=ko", ":lang=ja", ":charset=1f344:color=false"] {
        let found = std::process::Command::new("fc-match").args(["-f", "%{file}", pattern]).output();
        let file = found.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default();
        let known = [".ttf", ".otf", ".ttc", ".otc"].iter().any(|e| file.to_lowercase().ends_with(e));
        if known && !out.contains(&file) {
            out.push(file);
        }
    }
    out
}

/// `extra` adds system fonts for what the embedded ones do not cover. They are mapped from disk,
/// not copied: only the parts in use take up memory.
pub fn install(ctx: &Context, extra: bool) {
    let mut f = FontDefinitions::empty();
    let mut add = |name: &str, d: FontData| {
        f.font_data.insert(name.to_owned(), Arc::new(d));
    };
    add("mplus", FontData::from_static(include_bytes!("../assets/fonts/MPLUS1p-Medium.ttf")));
    add("mplus-bold", FontData::from_static(include_bytes!("../assets/fonts/MPLUS1p-Bold.ttf")));
    add("michroma", FontData::from_static(include_bytes!("../assets/fonts/Michroma-Regular.ttf")));
    let mut more = vec![];
    for file in if extra { system_fonts() } else { vec![] } {
        let map = std::fs::File::open(&file).and_then(|f| unsafe { memmap2::Mmap::map(&f) });
        if let Ok(m) = map {
            // Lives until the end of the program, like the embedded fonts.
            add(&file, FontData::from_static(Box::leak(Box::new(m))));
            more.push(file);
        }
    }
    let chain =
        |first: &[&str]| -> Vec<String> { first.iter().map(|s| s.to_string()).chain(more.iter().cloned()).collect() };
    f.families.insert(FontFamily::Proportional, chain(&["mplus"]));
    f.families.insert(FontFamily::Monospace, chain(&["mplus"]));
    f.families.insert(FontFamily::Name("bold".into()), chain(&["mplus-bold", "mplus"]));
    f.families.insert(FontFamily::Name("display".into()), chain(&["michroma", "mplus-bold"]));
    ctx.set_fonts(f);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.combo_height = 420.0;
        // Reserves space so the scroll bar does not cover the contents.
        s.spacing.scroll.floating_allocated_width = 10.0;
        for (_, f) in s.text_styles.iter_mut() {
            *f = body(14.0);
        }
        let v = &mut s.visuals;
        v.dark_mode = true;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::from_rgb(6, 8, 5);
        v.window_stroke = Stroke::new(1.0, LINE);
        v.selection.bg_fill = LIME_DEEP;
        v.selection.stroke = Stroke::new(1.0, LIME);
        v.hyperlink_color = LIME;
        v.override_text_color = Some(TEXT);
        let w = &mut v.widgets;
        for (st, fill, line) in [
            (&mut w.inactive, PANEL_HI, LINE),
            (&mut w.hovered, Color32::from_rgb(0x2b, 0x38, 0x22), LIME),
            (&mut w.active, LIME_DEEP, LIME),
            (&mut w.open, PANEL_HI, LIME),
        ] {
            st.bg_fill = fill;
            st.weak_bg_fill = fill;
            st.bg_stroke = Stroke::new(1.0, line);
            st.corner_radius = CornerRadius::same(2);
            st.expansion = 0.0;
        }
    });
}

/// Rectangle with cut corners, like the game's frames.
pub fn cut_rect(p: &Painter, r: Rect, cut: f32, fill: Color32, line: impl Into<Stroke>) {
    let c = cut.min(r.height() / 2.0);
    let pts = vec![
        pos2(r.left() + c, r.top()),
        r.right_top(),
        pos2(r.right(), r.bottom() - c),
        pos2(r.right() - c, r.bottom()),
        r.left_bottom(),
        pos2(r.left(), r.top() + c),
    ];
    p.add(Shape::convex_polygon(pts, fill, line.into()));
}

/// Text on one line, cut with an ellipsis. Returns the width used.
pub fn text_fit(p: &Painter, pos: Pos2, al: Align2, s: &str, font: FontId, color: Color32, max_w: f32) -> f32 {
    let mut job = LayoutJob::simple_singleline(s.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(max_w.max(1.0));
    let g = p.layout_job(job);
    let rect = al.anchor_size(pos, g.size());
    p.galley(rect.min, g, color);
    rect.width()
}

pub fn text(p: &Painter, pos: Pos2, al: Align2, s: impl ToString, font: FontId, color: Color32) -> Rect {
    p.text(pos, al, s, font, color)
}

/// 1234567 → "1,234,567" (with dots in Portuguese)
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(if lang() == Lang::Pt { '.' } else { ',' });
        }
        out.push(c);
    }
    out
}

pub fn vf(milli: u32) -> String {
    format!("{:.3}", milli as f32 / 1000.0)
}

/// 8-digit score in the game's format: the first four larger than the last ones.
/// `right` is the bottom right corner.
pub fn score(p: &Painter, right: Pos2, size: f32, value: u32) {
    let s = format!("{value:08}");
    let lead = s.len() - s.trim_start_matches('0').len();
    let mut x = right.x;
    for (i, c) in s.char_indices().rev() {
        let f = if i < 4 { size } else { size * 0.74 };
        let col = if i < lead { FAINT } else { TEXT };
        let g = p.layout_no_wrap(c.to_string(), bold(f), col);
        // Aligns by the baseline: the part below it is proportional to the font size.
        let y = right.y - g.size().y + (f - size * 0.74) * 0.30;
        x -= g.size().x;
        p.galley(pos2(x, y), g, col);
    }
}

/// The same score, with the bottom left corner at `left`.
pub fn score_left(p: &Painter, left: Pos2, size: f32, value: u32) {
    let digits = format!("{value:08}");
    let w = |s: &str, f: f32| s.chars().map(|c| p.layout_no_wrap(c.to_string(), bold(f), TEXT).size().x).sum::<f32>();
    let total = w(&digits[..4], size) + w(&digits[4..], size * 0.74);
    score(p, pos2(left.x + total, left.y), size, value);
}

impl Skin {
    pub fn badge(&self, p: &Painter, rect: Rect, key: &str, level: u16) {
        if let Some(t) = self.get(&format!("lv_{key}")) {
            p.image(t.id(), rect, FULL_UV, Color32::WHITE);
        } else {
            let color = match key {
                "nov" => Color32::from_rgb(0x7a, 0x6c, 0xff),
                "adv" => Color32::from_rgb(0xff, 0xc4, 0x3a),
                "exh" => Color32::from_rgb(0xff, 0x5a, 0x5a),
                "mxm" => TEXT,
                "ult" => GOLD,
                _ => Color32::from_rgb(0xff, 0x6a, 0xd0),
            };
            cut_rect(p, rect.shrink(1.0), rect.height() * 0.3, PANEL, Stroke::new(1.0, color));
            let at = pos2(rect.left() + rect.width() * 0.26, rect.center().y);
            text(p, at, Align2::CENTER_CENTER, key.to_uppercase(), bold(rect.height() * 0.42), color);
        }
        text(
            p,
            pos2(rect.left() + rect.width() * 0.675, rect.center().y),
            Align2::CENTER_CENTER,
            crate::game::fmt_level(level),
            bold(rect.height() * 0.56),
            Color32::WHITE,
        );
    }
}

pub fn card(p: &Painter, r: Rect) {
    cut_rect(p, r, 10.0, PANEL, Stroke::new(1.0, LINE));
}

/// Section title with the NABLA triangle.
pub fn heading(ui: &mut Ui, title: &str, note: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let p = ui.painter();
    let y = r.center().y;
    let x = r.left();
    p.add(Shape::convex_polygon(
        vec![pos2(x, y - 5.0), pos2(x + 12.0, y - 5.0), pos2(x + 6.0, y + 5.0)],
        LIME,
        Stroke::NONE,
    ));
    let t = text(p, pos2(x + 20.0, y), Align2::LEFT_CENTER, title, display(14.0), TEXT);
    let nx = t.right() + 12.0;
    if !note.is_empty() {
        text_fit(p, pos2(nx, y), Align2::LEFT_CENTER, note, body(12.0), DIM, r.right() - nx);
    }
}

pub fn tab(ui: &mut Ui, label: &str, on: bool, width: f32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let (fill, line, ink) = match (on, resp.hovered() || resp.has_focus()) {
        (true, _) => (LIME, LIME, BG),
        (_, true) => (PANEL_HI, LIME, TEXT),
        _ => (PANEL, LINE, TEXT),
    };
    cut_rect(ui.painter(), r, 9.0, fill, Stroke::new(1.0, line));
    // Shrinks the letters before cutting the text.
    let full = ui.painter().layout_no_wrap(label.to_owned(), display(11.0), ink).size().x;
    let size = (11.0 * (width - 12.0) / full.max(1.0)).clamp(8.5, 11.0);
    text_fit(ui.painter(), r.center(), Align2::CENTER_CENTER, label, display(size), ink, width - 8.0);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    resp
}

/// Tile with a highlighted number. `delta`: (text, is it positive?).
pub fn tile(ui: &mut Ui, size: Vec2, label: &str, value: &str, delta: Option<(String, bool)>, hint: &str) {
    let (r, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    card(p, r);
    let w = r.width() - 24.0;
    text_fit(p, r.min + vec2(14.0, 10.0), Align2::LEFT_TOP, label, body(12.0), DIM, w);
    text_fit(p, r.min + vec2(14.0, 28.0), Align2::LEFT_TOP, value, display(19.0), TEXT, w);
    if let Some((d, good)) = delta {
        let c = if good { LIME } else { DIM };
        text_fit(p, pos2(r.left() + 14.0, r.bottom() - 9.0), Align2::LEFT_BOTTOM, &d, body(12.0), c, w);
    }
    if !hint.is_empty() {
        resp.on_hover_text(hint);
    }
}

pub fn frame_image(p: &Painter, tex: Option<&TextureHandle>, skin: &Skin, r: Rect) {
    p.rect_filled(r, 0.0, Color32::BLACK);
    if let Some(t) = tex {
        let s = t.resolution_vec2();
        let k = (r.width() / s.x).min(r.height() / s.y);
        p.image(t.id(), Rect::from_center_size(r.center(), s * k), FULL_UV, Color32::WHITE);
    } else {
        skin.fit(p, "jk_dummy", r);
    }
    p.rect_stroke(r, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(thousands(1234567), "1,234,567");
        assert_eq!(thousands(12), "12");
        assert_eq!(vf(14349), "14.349");
        assert_eq!(force_class(14349).1, "CYAN");
        assert_eq!(force_class(9999).0, 1);
        assert_eq!(force_class(20000).1, "IMPERIAL");
    }
}
