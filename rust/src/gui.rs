// SPDX-FileCopyrightText: Copyright 2025-2026 Bram Leffers
// SPDX-License-Identifier: GPL-3.0-or-later
//
//! gui.rs — Live GameCube controller visualizer (eframe / egui)
//!
//! Draws a vector GameCube controller (ported from Lichii, see `gc_drawing.rs`)
//! and highlights the live input from the adapter. The bottom bar shows the
//! rumble state and has a hold-to-rumble test.

use eframe::egui::{self, Align2, Color32, FontId, Vec2};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use crate::gc_drawing::{self, GcView};
use crate::gc_mapping::{gc_btn, gc_dpad, trigger_l, trigger_r};
use crate::hid_reader::GcRawReport;
use crate::rumble::RumbleShared;

const BACKGROUND: Color32 = Color32::from_rgb(18, 16, 28);

pub struct GcVisualizerApp {
    pub state:     Arc<Mutex<GcRawReport>>,
    pub connected: Arc<AtomicBool>,
    rumble:        Arc<RumbleShared>,
    frame:         u64,
    /// `on_steps` seen at the previous frame, to catch a pulsing motor.
    last_on_steps: u32,
    last_report:   GcRawReport,
    last_connected: bool,
    /// Keep 60 fps until this moment (set whenever something changes).
    busy_until:    Option<std::time::Instant>,
}

impl GcVisualizerApp {
    pub fn new(
        state: Arc<Mutex<GcRawReport>>,
        connected: Arc<AtomicBool>,
        rumble: Arc<RumbleShared>,
    ) -> Self {
        Self {
            state, connected, rumble, frame: 0, last_on_steps: 0,
            last_report: GcRawReport::default(), last_connected: false, busy_until: None,
        }
    }

    /// Bottom bar: live rumble status, test strength and the test controls.
    fn rumble_panel(&mut self, ctx: &egui::Context) {
        let pct = |v: u8| v as u32 * 100 / 255;
        egui::TopBottomPanel::bottom("rumble_panel")
            .frame(egui::Frame::none()
                .fill(Color32::from_rgb(28, 25, 42))
                .inner_margin(egui::Margin::symmetric(10.0, 6.0)))
            .show(ctx, |ui| {
                let r = &self.rumble;
                // On if the motor ran at any report since the last frame: at low
                // strengths it only runs one report in a few, faster than 60 fps.
                let steps    = r.on_steps.load(Ordering::Relaxed);
                let motor_on = steps != self.last_on_steps || r.motor_on.load(Ordering::Relaxed);
                self.last_on_steps = steps;
                let level    = r.level();
                let game     = r.game.load(Ordering::Relaxed);
                let strength = r.strength.load(Ordering::Relaxed);

                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Rumble").strong());
                    let (dot, txt) = if motor_on {
                        (Color32::from_rgb(255, 120, 90), "motor ON ")
                    } else {
                        (Color32::from_rgb(110, 104, 125), "motor off")
                    };
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 5.0, dot);
                    ui.monospace(txt);
                    ui.separator();

                    ui.label("Intensity now");
                    ui.add(egui::ProgressBar::new(level as f32 / 255.0)
                        .desired_width(140.0)
                        .text(format!("{:>3}%", pct(level))));
                    ui.label(egui::RichText::new(format!("game {:>3}%", pct(game))).weak());
                });

                ui.horizontal(|ui| {
                    ui.label("Test strength");
                    let mut p = pct(strength);
                    if ui.add(egui::Slider::new(&mut p, 0..=100).suffix("%")).changed() {
                        r.strength.store((p * 255 / 100) as u8, Ordering::Relaxed);
                    }
                    let hold = ui.add(egui::Button::new("Hold to rumble")
                        .sense(egui::Sense::click_and_drag()));
                    r.test.store(
                        if hold.is_pointer_button_down_on() { strength } else { 0 },
                        Ordering::Relaxed,
                    );
                    ui.separator();

                    let mut pad = r.pad_test.load(Ordering::Relaxed);
                    if ui.checkbox(&mut pad, "Controller test").changed() {
                        r.pad_test.store(pad, Ordering::Relaxed);
                    }
                    ui.label(egui::RichText::new("hold A = rumble · hold L / R = weaker / stronger")
                        .weak());
                });
            });
    }
}

/// Decode an adapter report into what the drawing needs.
pub fn view_of(r: &GcRawReport) -> GcView {
    let btn = |bit: u8| (r.buttons >> bit) & 1 == 1;
    let axis = |v: u8| ((v as f32 - 128.0) / 127.0).clamp(-1.0, 1.0);
    GcView {
        a: btn(gc_btn::A),
        b: btn(gc_btn::B),
        x: btn(gc_btn::X),
        y: btn(gc_btn::Y),
        z: btn(gc_btn::Z),
        start: btn(gc_btn::START),
        l_click: btn(gc_btn::L_DIG),
        r_click: btn(gc_btn::R_DIG),
        up: r.dpad & gc_dpad::UP != 0,
        down: r.dpad & gc_dpad::DOWN != 0,
        left: r.dpad & gc_dpad::LEFT != 0,
        right: r.dpad & gc_dpad::RIGHT != 0,
        // Report Y is 0x00 = up, which is already screen orientation.
        main: Vec2::new(axis(r.left_x), axis(r.left_y)),
        c: Vec2::new(axis(r.cstick_x), axis(r.cstick_y)),
        l: trigger_l(r.l_trigger) as f32 / 255.0,
        r: trigger_r(r.l_trigger) as f32 / 255.0,
    }
}

impl eframe::App for GcVisualizerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.frame == 0 {
            // Dark widgets regardless of the system theme, to match the dark panels.
            ctx.set_visuals(egui::Visuals::dark());
        }
        self.rumble_panel(ctx);
        self.frame = self.frame.wrapping_add(1);

        let connected = self.connected.load(Ordering::Relaxed);
        let report    = *self.state.lock().unwrap();
        let motor_on  = self.rumble.level() > 0;

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BACKGROUND))
            .show(ctx, |ui| {
                let avail   = ui.available_rect_before_wrap();
                let painter = ui.painter_at(avail);

                // Small jitter while the motor runs, as a visual rumble cue.
                let shake = if connected && motor_on {
                    let s = if self.frame % 2 == 0 { 1.5 } else { -1.5 };
                    Vec2::new(s, -s * 0.5)
                } else {
                    Vec2::ZERO
                };
                let view = if connected { view_of(&report) } else { GcView::default() };
                gc_drawing::draw(&painter, avail.shrink(8.0), &view, shake);

                if connected {
                    let l = trigger_l(report.l_trigger) as u32 * 100 / 255;
                    let r = trigger_r(report.l_trigger) as u32 * 100 / 255;
                    let font = FontId::monospace(12.0);
                    let col  = Color32::from_rgb(170, 165, 190);
                    painter.text(avail.left_top() + Vec2::new(10.0, 8.0), Align2::LEFT_TOP,
                                 format!("L {l:>3}%"), font.clone(), col);
                    painter.text(avail.right_top() + Vec2::new(-10.0, 8.0), Align2::RIGHT_TOP,
                                 format!("R {r:>3}%"), font, col);
                } else {
                    painter.rect_filled(avail, 0.0, Color32::from_black_alpha(150));
                    let galley = painter.layout_no_wrap(
                        "Waiting for adapter...".to_owned(),
                        FontId::proportional(20.0),
                        Color32::from_rgb(220, 214, 236),
                    );
                    let pill = egui::Rect::from_center_size(
                        avail.center(),
                        galley.size() + Vec2::new(36.0, 18.0),
                    );
                    painter.rect(pill, pill.height() / 2.0, Color32::from_rgb(28, 25, 42),
                                 egui::Stroke::new(1.0_f32, Color32::from_rgb(90, 85, 110)));
                    painter.galley(pill.center() - galley.size() / 2.0, galley,
                                   Color32::WHITE);
                }
            });

        // Repaint at ~60 fps
        // 60 fps while something moves or rumbles; 20 fps when idle. Presenting
        // frames is what costs CPU (the drawing itself is ~0.1 ms), and 50 ms is
        // still quick to wake up when input starts.
        let busy = report.buttons != self.last_report.buttons
            || report.dpad != self.last_report.dpad
            || report.left_x != self.last_report.left_x
            || report.left_y != self.last_report.left_y
            || report.cstick_x != self.last_report.cstick_x
            || report.cstick_y != self.last_report.cstick_y
            || report.l_trigger != self.last_report.l_trigger
            || self.rumble.level() > 0
            || connected != self.last_connected;
        self.last_report = report;
        self.last_connected = connected;
        if busy {
            self.busy_until = Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
        }
        let fast = self.busy_until.is_some_and(|t| std::time::Instant::now() < t);
        ctx.request_repaint_after(std::time::Duration::from_millis(if fast { 16 } else { 50 }));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.rumble.test.store(0, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idle() -> GcRawReport {
        GcRawReport::from_bytes(&[0x00, 0x00, 0x00, 0x80, 0x80, 0x80, 0x80, 0x00])
    }

    #[test]
    fn idle_report_is_neutral() {
        let v = view_of(&idle());
        assert!(!v.a && !v.z && !v.up && !v.down && !v.left && !v.right);
        assert!(v.main.length() < 0.01 && v.c.length() < 0.01);
        assert_eq!((v.l, v.r), (0.0, 0.0));
    }

    #[test]
    fn stick_up_draws_up_and_triggers_split() {
        let r = GcRawReport::from_bytes(&[0x00, 0x41, 0x0A, 0x80, 0x00, 0xFF, 0x80, 0xF0]);
        let v = view_of(&r);
        assert!(v.a && v.z && v.right && v.up && !v.down);
        assert!(v.main.y < -0.99, "stick up must be negative screen y");
        assert!(v.c.x > 0.99);
        assert_eq!((v.l, v.r), (1.0, 0.0));
    }
}
