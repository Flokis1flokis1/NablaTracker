//! Hand-drawn charts: VOLFORCE line, activity bars and chart radar.

use crate::i18n::t;
use crate::theme::*;
use eframe::egui::{Align2, Color32, CornerRadius, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};

fn tooltip(ui: &Ui, area: Rect, x: f32, y: f32, lines: &[String]) {
    let p = ui.painter();
    let gs: Vec<_> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| p.layout_no_wrap(l.clone(), if i == 0 { bold(14.0) } else { body(12.0) }, TEXT))
        .collect();
    let w = gs.iter().map(|g| g.size().x).fold(0.0, f32::max) + 20.0;
    let h = gs.iter().map(|g| g.size().y).sum::<f32>() + 12.0;
    let left = if x + 12.0 + w > area.right() { x - 12.0 - w } else { x + 12.0 };
    let top = (y - h - 8.0).max(area.top());
    let r = Rect::from_min_size(pos2(left.max(area.left()), top), vec2(w, h));
    cut_rect(p, r, 6.0, Color32::from_rgb(0x26, 0x30, 0x20), Stroke::new(1.0, LIME));
    let mut y = r.top() + 6.0;
    for g in gs {
        let s = g.size().y;
        p.galley(pos2(r.left() + 10.0, y), g, TEXT);
        y += s;
    }
}

/// "Round" step that splits `span` into at most `n` parts.
fn nice_step(span: f64, n: f64) -> f64 {
    let raw = (span / n).max(1e-9);
    let mag = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw * 0.999).unwrap_or(10.0 * mag)
}

pub struct Line<'a> {
    pub from: i64,
    pub to: i64,
    /// Value at the start of the range.
    pub start: u32,
    /// Changes inside the range, in order.
    pub points: &'a [(i64, u32)],
    /// The line stops here (now), even if the period goes on.
    pub end: i64,
    pub ticks: &'a [(i64, String)],
    pub when: &'a dyn Fn(i64) -> String,
}

/// Stepped line: VOLFORCE only changes when a play changes it.
pub fn volforce_line(ui: &mut Ui, height: f32, l: Line) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let p = ui.painter().clone();
    card(&p, r);
    let plot = Rect::from_min_max(r.min + vec2(62.0, 16.0), r.max - vec2(18.0, 30.0));

    let vals = l.points.iter().map(|q| q.1).chain([l.start]).filter(|v| *v > 0);
    let (lo, hi) = vals.fold((u32::MAX, 0), |(a, b), v| (a.min(v), b.max(v)));
    if hi == 0 {
        text(&p, r.center(), Align2::CENTER_CENTER, t("Sem scores até este período", "No scores up to this period", "この時点ではスコアがありません"), body(14.0), DIM);
        return;
    }
    let (lo, hi) = (lo as f64 / 1000.0, hi as f64 / 1000.0);
    let step = nice_step((hi - lo).max(0.02), 4.0);
    let y0 = ((lo / step).floor() * step).max(0.0);
    let y1 = ((hi / step).floor() + 1.0) * step;
    let span = (l.to - l.from).max(1) as f64;
    let px = |t: i64| plot.left() + ((t - l.from) as f64 / span) as f32 * plot.width();
    let py = |v: u32| plot.bottom() - ((v as f64 / 1000.0 - y0) / (y1 - y0)) as f32 * plot.height();

    let decimals = if step >= 1.0 { 0 } else { (-step.log10()).ceil() as usize };
    let mut v = y0;
    while v <= y1 + step * 0.01 {
        let y = plot.bottom() - ((v - y0) / (y1 - y0)) as f32 * plot.height();
        p.hline(plot.x_range(), y, Stroke::new(1.0, LINE.gamma_multiply(0.7)));
        text(&p, pos2(plot.left() - 8.0, y), Align2::RIGHT_CENTER, format!("{v:.decimals$}"), body(11.0), DIM);
        v += step;
    }
    for (at, s) in l.ticks {
        text(&p, pos2(px(*at), plot.bottom() + 8.0), Align2::CENTER_TOP, s, body(11.0), DIM);
    }

    // Before the first score there is no line to draw.
    let mut path: Vec<Pos2> = vec![];
    let mut cur = l.start;
    if cur > 0 {
        path.push(pos2(plot.left(), py(cur)));
    }
    for (t, v) in l.points {
        if cur > 0 {
            path.push(pos2(px(*t), py(cur)));
        }
        path.push(pos2(px(*t), py(*v)));
        cur = *v;
    }
    let end = l.end.clamp(l.from, l.to);
    path.push(pos2(px(end), py(cur)));
    // A single mesh: separate rectangles would leave visible seams.
    let mut fill = Mesh::default();
    for w in path.windows(2).filter(|w| w[1].x > w[0].x) {
        fill.add_colored_rect(Rect::from_min_max(w[0], pos2(w[1].x, plot.bottom())), LIME.gamma_multiply(0.10));
    }
    p.add(Shape::mesh(fill));
    let tip = *path.last().unwrap_or(&plot.center());
    p.add(Shape::line(path, Stroke::new(2.0, LIME)));
    p.circle(tip, 4.5, LIME, Stroke::new(2.0, PANEL));

    if let Some(m) = resp.hover_pos().filter(|m| plot.expand(8.0).contains(*m)) {
        let t = l.from + ((m.x - plot.left()) / plot.width() * span as f32) as i64;
        let t = t.clamp(l.from, end);
        let i = l.points.partition_point(|q| q.0 <= t);
        let v = if i == 0 { l.start } else { l.points[i - 1].1 };
        let x = px(t);
        p.vline(x, plot.y_range(), Stroke::new(1.0, DIM));
        if v > 0 {
            p.circle(pos2(x, py(v)), 4.5, LIME, Stroke::new(2.0, PANEL));
            tooltip(ui, r, x, py(v), &[vf(v), (l.when)(t)]);
        }
    }
}

pub struct Bar {
    pub label: String,
    pub title: String,
    pub value: u32,
}

pub fn bars(ui: &mut Ui, height: f32, data: &[Bar], unit: (&str, &str)) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let p = ui.painter().clone();
    card(&p, r);
    let plot = Rect::from_min_max(r.min + vec2(62.0, 26.0), r.max - vec2(18.0, 30.0));
    let max = data.iter().map(|b| b.value).max().unwrap_or(0);
    if max == 0 {
        text(&p, r.center(), Align2::CENTER_CENTER, t("Nenhuma jogada registrada neste período", "No plays recorded in this period", "この期間のプレー記録はありません"), body(14.0), DIM);
        return;
    }
    let step = nice_step(max as f64, 3.0).max(1.0);
    let top = (max as f64 / step).ceil() * step;
    let mut v = 0.0;
    while v <= top + 0.01 {
        let y = plot.bottom() - (v / top) as f32 * plot.height();
        p.hline(plot.x_range(), y, Stroke::new(1.0, LINE.gamma_multiply(0.7)));
        text(&p, pos2(plot.left() - 8.0, y), Align2::RIGHT_CENTER, format!("{v:.0}"), body(11.0), DIM);
        v += step;
    }
    let slot = plot.width() / data.len() as f32;
    let w = (slot - 2.0).clamp(1.0, 28.0);
    let hover = resp
        .hover_pos()
        .filter(|m| r.contains(*m) && m.x >= plot.left() && m.x < plot.right())
        .map(|m| ((m.x - plot.left()) / slot) as usize);
    // Skips labels when they do not all fit.
    let widest = data.iter().map(|b| b.label.chars().count()).max().unwrap_or(1) as f32 * 7.0 + 8.0;
    let every = (widest / slot).ceil().max(1.0) as usize;
    let peak = data.iter().position(|b| b.value == max);
    for (i, b) in data.iter().enumerate() {
        let cx = plot.left() + slot * (i as f32 + 0.5);
        if i % every == 0 {
            text(&p, pos2(cx, plot.bottom() + 8.0), Align2::CENTER_TOP, &b.label, body(11.0), DIM);
        }
        if b.value == 0 {
            continue;
        }
        let h = (b.value as f64 / top) as f32 * plot.height();
        let bar = Rect::from_min_max(pos2(cx - w / 2.0, plot.bottom() - h), pos2(cx + w / 2.0, plot.bottom()));
        let round = (w / 4.0).min(4.0) as u8;
        let fill = if hover == Some(i) { TEXT } else { LIME };
        p.rect_filled(bar, CornerRadius { nw: round, ne: round, sw: 0, se: 0 }, fill);
        if peak == Some(i) && hover.is_none() {
            text(&p, bar.center_top() - vec2(0.0, 3.0), Align2::CENTER_BOTTOM, b.value, bold(12.0), TEXT);
        }
    }
    if let Some(b) = hover.and_then(|i| data.get(i)) {
        let x = resp.hover_pos().map_or(plot.left(), |m| m.x);
        let h = (b.value as f64 / top) as f32 * plot.height();
        let word = if b.value == 1 { unit.0 } else { unit.1 };
        tooltip(ui, r, x, plot.bottom() - h, &[format!("{} {word}", b.value), b.title.clone()]);
    }
}

/// Hexagon with the chart's characteristics, like in the game's song select.
pub fn radar(ui: &mut Ui, size: f32, v: &[u16; 6]) {
    // Order of the axes in the game, clockwise from the top.
    const AXES: [(usize, Color32); 6] = [
        (0, Color32::from_rgb(0x3f, 0xd8, 0xe8)),
        (1, Color32::from_rgb(0xff, 0x6b, 0x74)),
        (2, Color32::from_rgb(0xff, 0x7a, 0xd0)),
        (3, Color32::from_rgb(0xf2, 0xe2, 0x4a)),
        (4, Color32::from_rgb(0xb9, 0x8a, 0xff)),
        (5, Color32::from_rgb(0x54, 0xe0, 0x7a)),
    ];
    let (r, _) = ui.allocate_exact_size(vec2(size, size * 0.86), Sense::hover());
    let p = ui.painter();
    let c = r.center();
    let rad = size * 0.27;
    let at = |i: usize, k: f32| {
        let a = (i as f32 * 60.0 - 90.0).to_radians();
        c + vec2(a.cos(), a.sin()) * rad * k
    };
    let ring = |k: f32| (0..6).map(|i| at(i, k)).collect::<Vec<_>>();
    p.add(Shape::convex_polygon(ring(1.0), Color32::from_rgb(0x1a, 0x20, 0x18), Stroke::new(1.5, DIM)));
    p.add(Shape::closed_line(ring(0.5), Stroke::new(1.0, LINE)));
    for i in 0..6 {
        p.line_segment([c, at(i, 1.0)], Stroke::new(1.0, LINE));
    }
    // Edge = 100, or 200 when an axis goes past that. The polygon can be concave: draw it in slices.
    let full = if v.iter().any(|x| *x > 100) { 200.0 } else { 100.0 };
    let k = |i: usize| (v[AXES[i].0] as f32 / full).clamp(0.02, 1.0);
    let pts: Vec<Pos2> = (0..6).map(|i| at(i, k(i))).collect();
    for i in 0..6 {
        let tri = vec![c, pts[i], pts[(i + 1) % 6]];
        p.add(Shape::convex_polygon(tri, LIME.gamma_multiply(0.38), Stroke::NONE));
    }
    p.add(Shape::closed_line(pts, Stroke::new(2.0, LIME)));
    for (i, (idx, col)) in AXES.iter().enumerate() {
        let q = at(i, 1.0);
        let (al, off) = match i {
            0 => (Align2::CENTER_BOTTOM, vec2(0.0, -4.0)),
            3 => (Align2::CENTER_TOP, vec2(0.0, 4.0)),
            1 | 2 => (Align2::LEFT_CENTER, vec2(7.0, 0.0)),
            _ => (Align2::RIGHT_CENTER, vec2(-7.0, 0.0)),
        };
        let name = crate::game::RADAR[*idx];
        text(p, q + off, al, format!("{name} {}", v[*idx]), bold(11.0), *col);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn steps_are_round() {
        assert_eq!(super::nice_step(10.0, 4.0), 5.0);
        assert_eq!(super::nice_step(300.0, 3.0), 100.0);
        assert!((super::nice_step(0.02, 4.0) - 0.005).abs() < 1e-9);
    }
}
