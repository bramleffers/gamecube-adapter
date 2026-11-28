//! gui.rs — Live GameCube controller visualizer (eframe / egui)
//!
//! Displays a real photograph-quality controller image (NintendoSpy GCN Indigo
//! skin, CC-licensed from github.com/jaburns/NintendoSpy) and overlays live
//! input highlights on top of it.
//!
//! Press the ⚙ button (top-right corner) to open the Overlay Adjust panel.
//! Drag sliders to correct stick-dot positions; click Save (or just close the
//! window) to persist settings to `gc_overlay.cfg` next to the exe.

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use crate::gc_mapping::{gc_btn, gc_dpad, trigger_l, trigger_r};
use crate::hid_reader::GcRawReport;
use crate::rumble::RumbleShared;

// ── Source image dimensions (pixels) ─────────────────────────────────────────
const IMG_W: f32 = 640.0;
const IMG_H: f32 = 520.0;

// ── Button center positions in IMAGE pixel space ──────────────────────────────
// Derived from NintendoSpy skin.xml top-left coords + half estimated image size.
const A_POS:     (f32, f32, f32) = (494.0, 159.0, 22.0); // x, y, radius
const B_POS:     (f32, f32, f32) = (430.0, 203.0, 14.0);
const X_POS:     (f32, f32, f32) = (572.0, 141.0, 14.0);
const Y_POS:     (f32, f32, f32) = (471.0, 103.0, 14.0);
const Z_CTR:     (f32, f32)      = (609.0,  59.0);
const START_POS: (f32, f32, f32) = (319.0, 179.0, 11.0);

// L / R triggers (image-space rectangles)
const TRIG_L_TL: (f32, f32) = ( 58.0, 12.0);
const TRIG_L_BR: (f32, f32) = (228.0, 44.0);
const TRIG_R_TL: (f32, f32) = (468.0, 12.0);
const TRIG_R_BR: (f32, f32) = (638.0, 44.0);

// Analog bar behind trigger text
const BAR_L_TL: (f32, f32) = ( 40.0,  4.0);
const BAR_L_BR: (f32, f32) = (210.0, 12.0);
const BAR_R_TL: (f32, f32) = (486.0,  4.0);
const BAR_R_BR: (f32, f32) = (656.0, 12.0);

// Default stick centers and ranges (image pixel space).
// These are the values used if no gc_overlay.cfg file exists.
const DEF_LSTICK_CX:    f32 = 115.0;
const DEF_LSTICK_CY:    f32 = 171.0;
const DEF_LSTICK_RANGE: f32 =  32.0;
const DEF_CSTICK_CX:    f32 = 424.0;
const DEF_CSTICK_CY:    f32 = 320.0;
const DEF_CSTICK_RANGE: f32 =  30.0;

// D-pad arm centers
const DPAD_U: (f32, f32) = (220.0, 294.0);
const DPAD_D: (f32, f32) = (220.0, 354.0);
const DPAD_L: (f32, f32) = (190.0, 322.0);
const DPAD_R: (f32, f32) = (250.0, 322.0);

// ── Overlay config (persisted to gc_overlay.cfg) ─────────────────────────────

#[derive(Clone)]
pub struct OverlayConfig {
    pub lstick_cx:    f32,
    pub lstick_cy:    f32,
    pub lstick_range: f32,
    pub cstick_cx:    f32,
    pub cstick_cy:    f32,
    pub cstick_range: f32,
    /// Global pixel offset applied to every overlay element (not the image).
    pub offset_x:     f32,
    pub offset_y:     f32,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            lstick_cx:    DEF_LSTICK_CX,
            lstick_cy:    DEF_LSTICK_CY,
            lstick_range: DEF_LSTICK_RANGE,
            cstick_cx:    DEF_CSTICK_CX,
            cstick_cy:    DEF_CSTICK_CY,
            cstick_range: DEF_CSTICK_RANGE,
            offset_x:     0.0,
            offset_y:     0.0,
        }
    }
}

fn config_path() -> std::path::PathBuf {
    std::env::current_exe()
        .unwrap_or_default()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("gc_overlay.cfg")
}

pub fn load_config() -> OverlayConfig {
    let mut cfg = OverlayConfig::default();
    let path = config_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return cfg,
    };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let Ok(val) = v.trim().parse::<f32>() else { continue };
        match k.trim() {
            "lstick_cx"    => cfg.lstick_cx    = val,
            "lstick_cy"    => cfg.lstick_cy    = val,
            "lstick_range" => cfg.lstick_range  = val,
            "cstick_cx"    => cfg.cstick_cx    = val,
            "cstick_cy"    => cfg.cstick_cy    = val,
            "cstick_range" => cfg.cstick_range  = val,
            "offset_x"     => cfg.offset_x     = val,
            "offset_y"     => cfg.offset_y     = val,
            _ => {}
        }
    }
    cfg
}

pub fn save_config(cfg: &OverlayConfig) {
    let path = config_path();
    let text = format!(
        "lstick_cx={}\nlstick_cy={}\nlstick_range={}\n\
         cstick_cx={}\ncstick_cy={}\ncstick_range={}\n\
         offset_x={}\noffset_y={}\n",
        cfg.lstick_cx, cfg.lstick_cy, cfg.lstick_range,
        cfg.cstick_cx, cfg.cstick_cy, cfg.cstick_range,
        cfg.offset_x,  cfg.offset_y,
    );
    if let Err(e) = std::fs::write(&path, &text) {
        eprintln!("[GUI] Could not save overlay config: {}", e);
    }
}

// ── App ───────────────────────────────────────────────────────────────────────
pub struct GcVisualizerApp {
    pub state:       Arc<Mutex<GcRawReport>>,
    pub connected:   Arc<AtomicBool>,
    texture:         Option<egui::TextureHandle>,
    pub config:      OverlayConfig,
    show_settings:   bool,
    rumble:          Arc<RumbleShared>,
    /// Strength used by the "Hold to rumble" test button (0–255).
    test_strength:   u8,
}

impl GcVisualizerApp {
    pub fn new(
        state: Arc<Mutex<GcRawReport>>,
        connected: Arc<AtomicBool>,
        rumble: Arc<RumbleShared>,
    ) -> Self {
        Self {
            state,
            connected,
            texture:       None,
            config:        load_config(),
            show_settings: false,
            rumble,
            test_strength: 255,
        }
    }

    /// Bottom bar: live rumble status + a hold-to-test control.
    fn rumble_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("rumble_panel")
            .frame(egui::Frame::none()
                .fill(Color32::from_rgb(28, 25, 42))
                .inner_margin(egui::Margin::symmetric(10.0, 6.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let game     = self.rumble.game.load(Ordering::Relaxed);
                    let motor_on = self.rumble.motor_on.load(Ordering::Relaxed);

                    ui.label(egui::RichText::new("Rumble").strong());
                    let (dot, txt) = if motor_on {
                        (Color32::from_rgb(255, 120, 90), "motor ON ")
                    } else {
                        (Color32::from_rgb(90, 85, 100), "motor off")
                    };
                    ui.label(egui::RichText::new("●").color(dot));
                    ui.monospace(txt);
                    ui.separator();

                    ui.label("Game");
                    ui.add(egui::ProgressBar::new(game as f32 / 255.0)
                        .desired_width(110.0)
                        .text(format!("{:>3}%", game as u32 * 100 / 255)));
                    ui.separator();

                    ui.label("Test strength");
                    let mut pct = self.test_strength as u32 * 100 / 255;
                    if ui.add(egui::Slider::new(&mut pct, 0..=100).suffix("%")).changed() {
                        self.test_strength = (pct * 255 / 100) as u8;
                    }
                    let hold = ui.add(egui::Button::new("Hold to rumble")
                        .sense(egui::Sense::click_and_drag()));
                    let pressed = hold.is_pointer_button_down_on();
                    self.rumble.test.store(
                        if pressed { self.test_strength } else { 0 },
                        Ordering::Relaxed,
                    );
                });
            });
    }
}

impl eframe::App for GcVisualizerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {

        // ── Load PNG texture once ─────────────────────────────────────────────
        if self.texture.is_none() {
            let bytes = include_bytes!("../assets/gc_controller.png");
            match image::load_from_memory(bytes) {
                Ok(dyn_img) => {
                    let rgba = dyn_img.into_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let ci   = egui::ColorImage::from_rgba_unmultiplied(
                        size, rgba.as_flat_samples().as_slice()
                    );
                    self.texture = Some(ctx.load_texture(
                        "gc_controller", ci, egui::TextureOptions::LINEAR
                    ));
                }
                Err(e) => eprintln!("[GUI] Failed to load controller image: {}", e),
            }
        }

        // ── Settings side panel ───────────────────────────────────────────────
        if self.show_settings {
            egui::SidePanel::right("settings_panel")
                .exact_width(210.0)
                .show(ctx, |ui| {
                    ui.add_space(6.0);
                    ui.heading("Overlay Adjust");
                    ui.label("Positions are in image-pixel space (640×520).");
                    ui.separator();

                    ui.label("Global overlay shift");
                    ui.add(egui::Slider::new(&mut self.config.offset_x, -80.0..=80.0)
                        .text("X"));
                    ui.add(egui::Slider::new(&mut self.config.offset_y, -80.0..=80.0)
                        .text("Y"));
                    ui.separator();

                    ui.label("Left stick");
                    ui.add(egui::Slider::new(&mut self.config.lstick_cx, 0.0..=640.0)
                        .text("center X"));
                    ui.add(egui::Slider::new(&mut self.config.lstick_cy, 0.0..=520.0)
                        .text("center Y"));
                    ui.add(egui::Slider::new(&mut self.config.lstick_range, 5.0..=80.0)
                        .text("range"));
                    ui.separator();

                    ui.label("C-stick");
                    ui.add(egui::Slider::new(&mut self.config.cstick_cx, 0.0..=640.0)
                        .text("center X"));
                    ui.add(egui::Slider::new(&mut self.config.cstick_cy, 0.0..=520.0)
                        .text("center Y"));
                    ui.add(egui::Slider::new(&mut self.config.cstick_range, 5.0..=80.0)
                        .text("range"));
                    ui.separator();

                    ui.horizontal(|ui| {
                        if ui.button("Reset defaults").clicked() {
                            self.config = OverlayConfig::default();
                        }
                        if ui.button("Save").clicked() {
                            save_config(&self.config);
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(format!("Config: {}", config_path().display()));
                });
        }

        self.rumble_panel(ctx);

        let connected = self.connected.load(Ordering::Relaxed);
        let report    = *self.state.lock().unwrap();

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::from_rgb(18, 16, 28)))
            .show(ctx, |ui| {
                let avail = ui.available_rect_before_wrap();
                paint(ui.painter(), &report, avail, connected, &self.texture, &self.config);

                // ⚙ toggle button — top-right corner of the central panel
                let btn_size = Vec2::new(28.0, 22.0);
                let btn_rect = Rect::from_min_size(
                    Pos2::new(avail.right() - btn_size.x - 4.0, avail.top() + 4.0),
                    btn_size,
                );
                let resp = ui.put(btn_rect, egui::Button::new("⚙"));
                if resp.clicked() {
                    self.show_settings = !self.show_settings;
                }
            });

        // Request repaint at ~60 fps
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.rumble.test.store(0, Ordering::Relaxed);
        save_config(&self.config);
    }
}

// ── Main paint routine ────────────────────────────────────────────────────────
fn paint(
    painter: &egui::Painter,
    r: &GcRawReport,
    avail: Rect,
    connected: bool,
    texture: &Option<egui::TextureHandle>,
    cfg: &OverlayConfig,
) {
    // Fit the controller image into the available rect, keeping aspect ratio.
    let img_aspect   = IMG_W / IMG_H;
    let avail_aspect = avail.width() / avail.height();
    let (iw, ih) = if avail_aspect > img_aspect {
        (avail.height() * img_aspect, avail.height())
    } else {
        (avail.width(), avail.width() / img_aspect)
    };
    let img_rect = Rect::from_center_size(avail.center(), Vec2::new(iw, ih));

    // Scale factors: image pixel → screen pixel
    let sx = iw / IMG_W;
    let sy = ih / IMG_H;
    let sc = sx.min(sy);   // uniform scale for radii

    // pt(): image-space (x,y) → screen Pos2, with optional global overlay offset
    let ox = cfg.offset_x;
    let oy = cfg.offset_y;
    let pt = move |x: f32, y: f32| {
        Pos2::new(img_rect.left() + (x + ox) * sx,
                  img_rect.top()  + (y + oy) * sy)
    };

    // ── Draw controller background image ─────────────────────────────────────
    if let Some(tex) = texture {
        let tint = if connected {
            Color32::WHITE
        } else {
            Color32::from_rgb(90, 85, 100)   // dark tint when disconnected
        };
        painter.image(
            tex.id(),
            img_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            tint,
        );
    } else {
        // Fallback: solid placeholder while texture loads
        painter.rect_filled(img_rect, Rounding::same(sc * 20.0),
                             Color32::from_rgb(72, 60, 100));
    }

    // ── Disconnected overlay ──────────────────────────────────────────────────
    if !connected {
        painter.text(
            img_rect.center(),
            Align2::CENTER_CENTER,
            "Waiting for adapter…",
            FontId::proportional(sc * 20.0),
            Color32::from_rgb(200, 190, 220),
        );
        return;
    }

    let b   = r.buttons;
    let btn = |bit: u8| (b >> bit) & 1 == 1;

    // ── Face buttons ─────────────────────────────────────────────────────────
    if btn(gc_btn::A) {
        glow_circle(painter, pt(A_POS.0, A_POS.1), A_POS.2 * sc,
                    Color32::from_rgb(60, 220, 100));
    }
    if btn(gc_btn::B) {
        glow_circle(painter, pt(B_POS.0, B_POS.1), B_POS.2 * sc,
                    Color32::from_rgb(230, 60, 60));
    }
    if btn(gc_btn::X) {
        glow_circle(painter, pt(X_POS.0, X_POS.1), X_POS.2 * sc,
                    Color32::from_rgb(100, 140, 240));
    }
    if btn(gc_btn::Y) {
        glow_circle(painter, pt(Y_POS.0, Y_POS.1), Y_POS.2 * sc,
                    Color32::from_rgb(100, 140, 240));
    }
    if btn(gc_btn::Z) {
        let zc = pt(Z_CTR.0, Z_CTR.1);
        painter.rect_filled(
            Rect::from_center_size(zc, Vec2::new(52.0 * sc, 18.0 * sc)),
            Rounding::same(5.0 * sc),
            Color32::from_rgba_unmultiplied(160, 80, 255, 210),
        );
    }
    if btn(gc_btn::START) {
        glow_circle(painter, pt(START_POS.0, START_POS.1), START_POS.2 * sc,
                    Color32::from_rgb(210, 210, 240));
    }

    // ── L trigger ────────────────────────────────────────────────────────────
    if btn(gc_btn::L_DIG) {
        painter.rect_filled(
            Rect::from_min_max(pt(TRIG_L_TL.0, TRIG_L_TL.1),
                               pt(TRIG_L_BR.0, TRIG_L_BR.1)),
            Rounding::same(8.0 * sc),
            Color32::from_rgba_unmultiplied(200, 180, 255, 160),
        );
    }
    let lt = trigger_l(r.l_trigger);
    if lt > 0 {
        let fill = lt as f32 / 255.0;
        let bar_tl = pt(BAR_L_TL.0, BAR_L_TL.1);
        let bar_br = pt(BAR_L_TL.0 + (BAR_L_BR.0 - BAR_L_TL.0) * fill,
                        BAR_L_BR.1);
        painter.rect_filled(
            Rect::from_min_max(bar_tl, bar_br),
            Rounding::same(2.0 * sc),
            Color32::from_rgba_unmultiplied(180, 150, 255, 200),
        );
    }

    // ── R trigger ────────────────────────────────────────────────────────────
    if btn(gc_btn::R_DIG) {
        painter.rect_filled(
            Rect::from_min_max(pt(TRIG_R_TL.0, TRIG_R_TL.1),
                               pt(TRIG_R_BR.0, TRIG_R_BR.1)),
            Rounding::same(8.0 * sc),
            Color32::from_rgba_unmultiplied(200, 180, 255, 160),
        );
    }
    let rt = trigger_r(r.l_trigger);
    if rt > 0 {
        let fill = rt as f32 / 255.0;
        let bar_tl = pt(BAR_R_TL.0, BAR_R_TL.1);
        let bar_br = pt(BAR_R_TL.0 + (BAR_R_BR.0 - BAR_R_TL.0) * fill,
                        BAR_R_BR.1);
        painter.rect_filled(
            Rect::from_min_max(bar_tl, bar_br),
            Rounding::same(2.0 * sc),
            Color32::from_rgba_unmultiplied(180, 150, 255, 200),
        );
    }

    // ── D-pad (bitmask in report byte 2) ─────────────────────────────────────
    let dp = r.dpad;
    if dp & gc_dpad::UP != 0 {
        painter.circle_filled(pt(DPAD_U.0, DPAD_U.1), 14.0 * sc,
                              Color32::from_rgba_unmultiplied(220, 220, 220, 190));
    }
    if dp & gc_dpad::DOWN != 0 {
        painter.circle_filled(pt(DPAD_D.0, DPAD_D.1), 14.0 * sc,
                              Color32::from_rgba_unmultiplied(220, 220, 220, 190));
    }
    if dp & gc_dpad::LEFT != 0 {
        painter.circle_filled(pt(DPAD_L.0, DPAD_L.1), 14.0 * sc,
                              Color32::from_rgba_unmultiplied(220, 220, 220, 190));
    }
    if dp & gc_dpad::RIGHT != 0 {
        painter.circle_filled(pt(DPAD_R.0, DPAD_R.1), 14.0 * sc,
                              Color32::from_rgba_unmultiplied(220, 220, 220, 190));
    }

    // ── Left stick dot ───────────────────────────────────────────────────────
    {
        let nx  =  (r.left_x  as f32 - 128.0) / 127.0;
        let ny  = -(r.left_y  as f32 - 128.0) / 127.0;
        // Note: pt() already applies global offset; stick center uses cfg values
        let dot = pt(cfg.lstick_cx + nx * cfg.lstick_range,
                     cfg.lstick_cy - ny * cfg.lstick_range);
        painter.circle_filled(dot, 8.0 * sc, Color32::WHITE);
        painter.circle_stroke(dot, 8.0 * sc,
                              Stroke::new(1.5 * sc, Color32::from_rgb(60, 55, 80)));
    }

    // ── C-stick dot ──────────────────────────────────────────────────────────
    {
        let nx  =  (r.cstick_x as f32 - 128.0) / 127.0;
        let ny  = -(r.cstick_y as f32 - 128.0) / 127.0;
        let dot = pt(cfg.cstick_cx + nx * cfg.cstick_range,
                     cfg.cstick_cy - ny * cfg.cstick_range);
        painter.circle_filled(dot, 7.0 * sc, Color32::from_rgb(255, 220, 0));
        painter.circle_stroke(dot, 7.0 * sc,
                              Stroke::new(1.5 * sc, Color32::from_rgb(120, 100, 0)));
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn glow_circle(painter: &egui::Painter, center: Pos2, radius: f32, col: Color32) {
    painter.circle_filled(center, radius * 1.55,
                          Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 60));
    painter.circle_filled(center, radius,
                          Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 210));
}
