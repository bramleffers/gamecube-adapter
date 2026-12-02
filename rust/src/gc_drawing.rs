// SPDX-FileCopyrightText: Copyright 2020 yuzu Emulator Project
// SPDX-FileCopyrightText: Copyright 2026 Eden Emulator Project
// SPDX-FileCopyrightText: Copyright 2026 Bram Leffers
// SPDX-License-Identifier: GPL-3.0-or-later
//
//! Vector drawing of a GameCube controller for the egui visualizer.
//!
//! Ported from `PlayerControlPreview::DrawGCController` and its helpers in
//! `src/yuzu/configuration/configure_input_player_widget.cpp` (Lichii / Eden / yuzu).
//! The outline coordinates live in `gc_shapes.rs`; this file turns them into egui
//! shapes and feeds them the live adapter state.

use eframe::egui::{
    self, epaint::Mesh, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2,
};

use crate::gc_shapes::*;

/// Live controller state, already decoded from the adapter report.
#[derive(Clone, Copy, Default)]
pub struct GcView {
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub z: bool,
    pub start: bool,
    pub l_click: bool,
    pub r_click: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    /// Main stick, -1..1, screen orientation (y down = positive).
    pub main: Vec2,
    /// C-stick, -1..1, screen orientation.
    pub c: Vec2,
    /// Analog triggers, 0..1.
    pub l: f32,
    pub r: f32,
}

// Dark-theme colors from the original widget.
const PRIMARY: Color32 = Color32::from_rgb(204, 204, 204);
const BUTTON: Color32 = Color32::from_rgb(35, 38, 41);
const BUTTON2: Color32 = Color32::from_rgb(26, 27, 30);
const OUTLINE: Color32 = Color32::from_rgb(160, 160, 160);
const HIGHLIGHT: Color32 = Color32::from_rgb(170, 0, 0);
const FONT: Color32 = Color32::WHITE;

/// Model-space extent of the drawing (body, handles and fully pressed triggers).
fn model_bounds() -> Rect {
    let mut r = Rect::NOTHING;
    for &(x, y) in GC_BODY.iter().chain(GC_LEFT_BODY.iter()) {
        r.extend_with(Pos2::new(x, y));
        r.extend_with(Pos2::new(-x, y));
    }
    for &(x, y) in LEFT_GC_TRIGGER.iter() {
        r.extend_with(Pos2::new(x, y));
        r.extend_with(Pos2::new(-x, y + 10.0));
    }
    r
}

/// Maps model coordinates (origin = controller centre) to screen coordinates.
struct Xf {
    origin: Pos2,
    scale: f32,
}

impl Xf {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        self.origin + Vec2::new(x, y) * self.scale
    }
    fn at(&self, c: Vec2, x: f32, y: f32) -> Pos2 {
        self.p(c.x + x, c.y + y)
    }
}

/// Filled, outlined polygon. Concave shapes are triangulated with earcut.
fn polygon(painter: &egui::Painter, pts: Vec<Pos2>, fill: Color32, stroke: Stroke) {
    if pts.len() < 3 {
        return;
    }
    if fill.a() > 0 {
        let flat: Vec<f32> = pts.iter().flat_map(|p| [p.x, p.y]).collect();
        if let Ok(idx) = earcutr::earcut(&flat, &[], 2) {
            let mut mesh = Mesh::default();
            for p in &pts {
                mesh.colored_vertex(*p, fill);
            }
            for t in idx.chunks_exact(3) {
                mesh.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
            }
            painter.add(Shape::mesh(mesh));
        }
    }
    if stroke.width > 0.0 && stroke.color.a() > 0 {
        painter.add(Shape::closed_line(pts, stroke));
    }
}

fn press(base: Color32, pressed: bool) -> Color32 {
    if pressed {
        HIGHLIGHT
    } else {
        base
    }
}

#[derive(Clone, Copy)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// Draw the controller into `rect`. `shake` offsets the whole drawing (rumble cue).
pub fn draw(painter: &egui::Painter, rect: Rect, v: &GcView, shake: Vec2) {
    let bounds = model_bounds();
    let scale = (rect.width() / bounds.width()).min(rect.height() / bounds.height()) * 0.92;
    let origin = rect.center() - bounds.center().to_vec2() * scale + shake;
    let xf = Xf { origin, scale };
    let line = Stroke::new(scale.clamp(1.0, 2.0), OUTLINE);
    let s = |x: f32, y: f32| xf.p(x, y);

    // ── Triggers (move down with the analog value) ───────────────────────────
    let lt: Vec<Pos2> = LEFT_GC_TRIGGER.iter().map(|&(x, y)| s(x, y + v.l * 10.0)).collect();
    let rt: Vec<Pos2> = LEFT_GC_TRIGGER.iter().map(|&(x, y)| s(-x, y + v.r * 10.0)).collect();
    polygon(painter, lt, press(BUTTON, v.l_click), line);
    polygon(painter, rt, press(BUTTON, v.r_click), line);
    symbol(painter, &xf, Vec2::new(-132.0, -119.0 + v.l * 10.0), &SYMBOL_L, 1.7, -1.0);
    symbol(painter, &xf, Vec2::new(121.5, -119.0 + v.r * 10.0), &SYMBOL_R, 1.7, -1.0);

    // ── Z ─────────────────────────────────────────────────────────────────────
    let dz = if v.z { 1.0 } else { 0.0 };
    let z: Vec<Pos2> = GC_BUTTON_Z.iter().map(|&(x, y)| s(x, y + dz)).collect();
    polygon(painter, z, press(BUTTON2, v.z), line);

    // ── Body ──────────────────────────────────────────────────────────────────
    let n = GC_BODY.len();
    let mut body = vec![Pos2::ZERO; n * 2];
    for (i, &(x, y)) in GC_BODY.iter().enumerate() {
        body[i] = s(x, y);
        body[n * 2 - 1 - i] = s(-x, y);
    }
    polygon(painter, body, PRIMARY, line);
    polygon(painter, GC_LEFT_BODY.iter().map(|&(x, y)| s(x, y)).collect(), PRIMARY, line);
    polygon(painter, GC_LEFT_BODY.iter().map(|&(x, y)| s(-x, y)).collect(), PRIMARY, line);

    painter.text(
        s(0.0, -58.0),
        Align2::CENTER_CENTER,
        "START/PAUSE",
        FontId::proportional(6.3 * scale),
        OUTLINE,
    );

    painter.circle(s(61.0, 37.0), 23.5 * scale, BUTTON, line);
    let hex = |cx: f32, cy: f32, r: f32| -> Vec<Pos2> {
        (0..8)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                s(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    };
    polygon(painter, hex(-111.0, -44.0, 34.0), Color32::TRANSPARENT, line);
    polygon(painter, hex(61.0, 37.0, 26.0), Color32::TRANSPARENT, line);

    // ── Main stick ───────────────────────────────────────────────────────────
    let lc = xf.at(v.main * 10.0, -111.0, -44.0);
    painter.circle(lc, 26.0 * scale, BUTTON, line);
    painter.circle(lc, 19.0 * scale, BUTTON2, line);
    painter.circle_stroke(lc, 13.5 * scale, line);
    painter.circle_stroke(lc, 7.5 * scale, line);

    // ── C-stick ──────────────────────────────────────────────────────────────
    let cc = v.c * 9.5 + Vec2::new(61.0, 37.0);
    painter.circle(xf.p(cc.x, cc.y), 15.0 * scale, BUTTON2, line);
    symbol(painter, &xf, cc, &SYMBOL_C, 1.0, -1.0);

    // ── Face buttons ─────────────────────────────────────────────────────────
    painter.circle(s(111.0, -44.0), 21.0 * scale, press(BUTTON, v.a), line);
    painter.circle(s(70.0, -23.0), 13.0 * scale, press(BUTTON, v.b), line);
    polygon(painter, GC_BUTTON_X.iter().map(|&(x, y)| s(x, y)).collect(), press(BUTTON, v.x), line);
    polygon(painter, GC_BUTTON_Y.iter().map(|&(x, y)| s(x, y)).collect(), press(BUTTON, v.y), line);
    symbol(painter, &xf, Vec2::new(111.0, -44.0), &SYMBOL_A, 1.5, 0.0);
    symbol(painter, &xf, Vec2::new(70.0, -23.0), &SYMBOL_B, 1.1, 0.0);
    symbol(painter, &xf, Vec2::new(151.0, -53.0), &SYMBOL_X, 1.1, 0.0);
    symbol(painter, &xf, Vec2::new(100.0, -83.0), &SYMBOL_Y, 1.1, -1.0);

    // ── D-pad ────────────────────────────────────────────────────────────────
    let dc = Vec2::new(-61.0, 37.0);
    let size = 0.8;
    for (dir, on) in [(Dir::Up, v.up), (Dir::Left, v.left), (Dir::Right, v.right), (Dir::Down, v.down)] {
        arrow_button(painter, &xf, dc, dir, on, size);
    }
    let k = UP_ARROW_BUTTON.len() - 1;
    let mut outline = vec![Pos2::ZERO; k * 4];
    for (i, &(x, y)) in UP_ARROW_BUTTON.iter().take(k).enumerate() {
        outline[i] = xf.at(dc, x * size, y * size);
        outline[k * 2 - i - 1] = xf.at(dc, y * size, x * size);
        outline[k * 2 + i] = xf.at(dc, -x * size, -y * size);
        outline[k * 4 - i - 1] = xf.at(dc, -y * size, -x * size);
    }
    polygon(painter, outline, Color32::TRANSPARENT, line);

    // ── Start ────────────────────────────────────────────────────────────────
    painter.circle(s(0.0, -44.0), 8.0 * scale, press(BUTTON, v.start), line);
}

/// One D-pad arm plus its arrow icon.
fn arrow_button(painter: &egui::Painter, xf: &Xf, c: Vec2, dir: Dir, on: bool, size: f32) {
    let orient = |x: f32, y: f32| -> (f32, f32) {
        match dir {
            Dir::Up => (x, y),
            Dir::Right => (-y, x),
            Dir::Down => (x, -y),
            Dir::Left => (y, x),
        }
    };
    let pts: Vec<Pos2> = UP_ARROW_BUTTON
        .iter()
        .map(|&(x, y)| {
            let (ox, oy) = orient(x * size, y * size);
            xf.at(c, ox, oy)
        })
        .collect();
    let fill = press(BUTTON, on);
    polygon(painter, pts, fill, Stroke::new(1.0_f32, fill));

    let off = match dir {
        Dir::Up => Vec2::new(0.0, -20.0 * size),
        Dir::Right => Vec2::new(20.0 * size, 0.0),
        Dir::Down => Vec2::new(0.0, 20.0 * size),
        Dir::Left => Vec2::new(-20.0 * size, 0.0),
    };
    let ac = c + off;
    let icon: Vec<Pos2> = UP_ARROW_SYMBOL
        .iter()
        .map(|&(x, y)| {
            let (ox, oy) = orient(x * size, y * size);
            xf.at(ac, ox, oy)
        })
        .collect();
    polygon(painter, icon, FONT, Stroke::NONE);
}

/// Filled glyph from a coordinate table. `dy` is the original's per-symbol y nudge.
///
/// The glyph outlines cut their holes with bridge edges (the triangle in "A", the loops
/// in "B" and "R"), which only come out right with an even-odd fill. That is done on the
/// CPU into a small anti-aliased texture, cached per glyph and pixel size.
fn symbol(painter: &egui::Painter, xf: &Xf, c: Vec2, pts: &'static [(f32, f32)], size: f32, dy: f32) {
    let ppp = painter.ctx().pixels_per_point();
    // Glyph units → physical pixels, rounded so window resizes don't rebuild every frame.
    let px_per_unit = ((xf.scale * size * ppp) * 4.0).round() / 4.0;
    if px_per_unit <= 0.0 {
        return;
    }
    let (min, max) = pts.iter().fold(
        (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN)),
        |(lo, hi), &(x, y)| (lo.min(Pos2::new(x, y)), hi.max(Pos2::new(x, y))),
    );
    let pad = 1.0 / px_per_unit; // one pixel of room for anti-aliasing
    let (min, max) = (min - Vec2::splat(pad), max + Vec2::splat(pad));
    let w = ((max.x - min.x) * px_per_unit).ceil().max(1.0) as usize;
    let h = ((max.y - min.y) * px_per_unit).ceil().max(1.0) as usize;

    let key = egui::Id::new(("gc_glyph", pts.as_ptr() as usize, (px_per_unit * 4.0) as u32));
    let ctx = painter.ctx().clone();
    let tex = ctx.memory_mut(|m| m.data.get_temp::<egui::TextureHandle>(key)).unwrap_or_else(|| {
        let alpha = rasterize_even_odd(pts, min, px_per_unit, w, h);
        let img = egui::ColorImage {
            size: [w, h],
            pixels: alpha.into_iter().map(|a| Color32::from_white_alpha(a)).collect(),
        };
        let t = ctx.load_texture(format!("gc_glyph_{key:?}"), img, egui::TextureOptions::LINEAR);
        ctx.memory_mut(|m| m.data.insert_temp(key, t.clone()));
        t
    });

    // Place the texture where the glyph's model-space box lands on screen.
    let to_screen = |p: Pos2| xf.at(c, p.x * size, (p.y + dy) * size);
    let span = Vec2::new(w as f32, h as f32) / px_per_unit;
    let rect = Rect::from_min_max(to_screen(min), to_screen(min + span));
    painter.image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), FONT);
}

/// Even-odd fill of a polygon into a `w`×`h` alpha mask, 4×4 supersampled.
fn rasterize_even_odd(pts: &[(f32, f32)], origin: Pos2, px_per_unit: f32, w: usize, h: usize) -> Vec<u8> {
    const SS: usize = 4;
    let n = pts.len();
    let mut out = vec![0u8; w * h];
    let mut xs: Vec<f32> = Vec::with_capacity(n);
    for py in 0..h {
        let mut cover = vec![0u16; w];
        for sy in 0..SS {
            let y = origin.y + (py as f32 + (sy as f32 + 0.5) / SS as f32) / px_per_unit;
            xs.clear();
            for i in 0..n {
                let (x0, y0) = pts[i];
                let (x1, y1) = pts[(i + 1) % n];
                if (y0 <= y) != (y1 <= y) {
                    xs.push(x0 + (y - y0) / (y1 - y0) * (x1 - x0));
                }
            }
            xs.sort_by(|a, b| a.total_cmp(b));
            for pair in xs.chunks_exact(2) {
                let a = (pair[0] - origin.x) * px_per_unit;
                let b = (pair[1] - origin.x) * px_per_unit;
                for px in 0..w {
                    for sx in 0..SS {
                        let x = px as f32 + (sx as f32 + 0.5) / SS as f32;
                        if x >= a && x < b {
                            cover[px] += 1;
                        }
                    }
                }
            }
        }
        for px in 0..w {
            out[py * w + px] = (cover[px] as u32 * 255 / (SS * SS) as u32) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_are_sane() {
        let b = model_bounds();
        assert!(b.width() > 300.0 && b.width() < 500.0, "{:?}", b);
        assert!(b.height() > 150.0 && b.height() < 350.0, "{:?}", b);
    }

    #[test]
    fn glyph_a_keeps_its_hole() {
        // 10 px per unit; "A" spans x -5.085..5.085, y -5.2..5.0.
        let origin = Pos2::new(-6.0, -6.0);
        let (w, h) = (120, 120);
        let mask = rasterize_even_odd(&SYMBOL_A, origin, 10.0, w, h);
        let at = |x: f32, y: f32| {
            let px = ((x - origin.x) * 10.0) as usize;
            let py = ((y - origin.y) * 10.0) as usize;
            mask[py * w + px]
        };
        assert_eq!(at(0.0, 0.0), 0, "triangle hole must stay empty");
        assert_eq!(at(0.0, -4.5), 255, "apex is solid");
        assert_eq!(at(-3.9, 4.6), 255, "left leg is solid");
        assert_eq!(at(0.0, 4.0), 0, "gap between the legs is empty");
    }

    #[test]
    fn shapes_triangulate() {
        for shape in [&GC_LEFT_BODY[..], &LEFT_GC_TRIGGER[..], &GC_BUTTON_X[..], &GC_BUTTON_Y[..],
                      &GC_BUTTON_Z[..], &SYMBOL_A[..], &SYMBOL_B[..], &SYMBOL_R[..], &SYMBOL_C[..]] {
            let flat: Vec<f32> = shape.iter().flat_map(|&(x, y)| [x, y]).collect();
            let idx = earcutr::earcut(&flat, &[], 2).unwrap();
            assert!(!idx.is_empty());
        }
    }
}
