//! Animasyonlu tema arka planı: yavaşça süzülen yumuşak renk lekeleri.
//! Yalnızca animasyonlu temalar seçiliyken çizer; statik temalarda şeffaf kalır.
//! Azaltılmış hareket (gtk-enable-animations kapalı) ve pencere pasifken durur.
//!
//! Renk lekeleri küçük bir Cairo yüzeyine çizilip pencereye bilinear büyütülür;
//! böylece tam çözünürlüklü gradyan rasterizasyonu yapılmaz.

use gtk::cairo;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::theme::AnimatedSpec;

/// Arka plan yüzeyi (bulanık gradyanlar için düşük çözünürlük yeterli).
const SURF_W: i32 = 320;
const SURF_H: i32 = 200;
/// ~15 fps: yavaş süzülen bir arka plan için yeterli, CPU'yu yormaz.
const FRAME_MS: u64 = 66;

#[derive(Clone)]
pub struct AnimatedBackground {
    area: gtk::DrawingArea,
    state: Rc<RefCell<AnimState>>,
    timer: Rc<RefCell<Option<glib::SourceId>>>,
    enabled: Rc<Cell<bool>>,
}

struct AnimState {
    spec: Option<AnimatedSpec>,
    phase: f64,
    last_tick: Option<Instant>,
    surface: cairo::ImageSurface,
}

impl AnimatedBackground {
    pub fn new() -> Self {
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_can_target(false);
        area.set_can_focus(false);
        let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, SURF_W, SURF_H)
            .expect("arka plan yüzeyi oluşturulamadı");
        let state = Rc::new(RefCell::new(AnimState {
            spec: None,
            phase: 0.0,
            last_tick: None,
            surface,
        }));
        {
            let state = state.clone();
            area.set_draw_func(move |_, cr, w, h| {
                let st = state.borrow();
                if st.spec.is_none() || w <= 0 || h <= 0 {
                    return;
                }
                let _ = cr.save();
                cr.scale(w as f64 / SURF_W as f64, h as f64 / SURF_H as f64);
                let _ = cr.set_source_surface(&st.surface, 0.0, 0.0);
                let _ = cr.source().set_filter(cairo::Filter::Bilinear);
                let _ = cr.paint();
                let _ = cr.restore();
            });
        }
        Self {
            area,
            state,
            timer: Rc::new(RefCell::new(None)),
            enabled: Rc::new(Cell::new(true)),
        }
    }

    pub fn widget(&self) -> &gtk::DrawingArea {
        &self.area
    }

    /// Ayarlardaki "Animasyonlu Tema Arka Planı" anahtarı.
    pub fn set_enabled(&self, enabled: bool) {
        if self.enabled.replace(enabled) != enabled {
            let mut st = self.state.borrow_mut();
            st.phase = 0.0;
            st.last_tick = None;
            render_surface(&mut st);
            drop(st);
            self.area.queue_draw();
        }
    }

    /// Tema değişince arka planı günceller; animasyonluysa zamanlayıcıyı başlatır.
    pub fn apply_theme(&self, theme_id: &str) {
        let spec = crate::theme::animated_spec(theme_id);
        {
            let mut st = self.state.borrow_mut();
            st.spec = spec;
            st.phase = 0.0;
            st.last_tick = None;
            render_surface(&mut st);
        }
        self.area.queue_draw();
        if spec.is_none() {
            if let Some(id) = self.timer.borrow_mut().take() {
                id.remove();
            }
            return;
        }
        if self.timer.borrow().is_some() {
            return;
        }
        let state = self.state.clone();
        let enabled = self.enabled.clone();
        let area = self.area.clone();
        let id = glib::timeout_add_local(Duration::from_millis(FRAME_MS), move || {
            if !enabled.get() || !crate::theme::animations_enabled() {
                let mut st = state.borrow_mut();
                if st.last_tick.is_some() || st.phase != 0.0 {
                    st.phase = 0.0;
                    st.last_tick = None;
                    render_surface(&mut st);
                    drop(st);
                    area.queue_draw();
                }
                return glib::ControlFlow::Continue;
            }
            let mapped = area.is_mapped();
            let active = area
                .root()
                .and_then(|r| r.downcast::<gtk::Window>().ok())
                .map(|w| w.is_active())
                .unwrap_or(true);
            if !mapped || !active {
                state.borrow_mut().last_tick = None;
                return glib::ControlFlow::Continue;
            }
            let now = Instant::now();
            let mut st = state.borrow_mut();
            let Some(spec) = st.spec else {
                return glib::ControlFlow::Continue;
            };
            let dt = st
                .last_tick
                .map(|t| now.saturating_duration_since(t).as_secs_f64())
                .unwrap_or(0.0)
                .min(0.15);
            st.last_tick = Some(now);
            if dt > 0.0 {
                st.phase = (st.phase + dt / spec.period_secs).fract();
                render_surface(&mut st);
                drop(st);
                area.queue_draw();
            }
            glib::ControlFlow::Continue
        });
        *self.timer.borrow_mut() = Some(id);
    }
}

impl Default for AnimatedBackground {
    fn default() -> Self {
        Self::new()
    }
}

fn render_surface(st: &mut AnimState) {
    let Some(spec) = st.spec else {
        return;
    };
    let Ok(cr) = cairo::Context::new(&st.surface) else {
        return;
    };
    draw_scene(&cr, SURF_W as f64, SURF_H as f64, spec, st.phase);
    st.surface.flush();
}

fn hex_rgb(hex: &str) -> (f64, f64, f64) {
    let h = hex.trim_start_matches('#');
    let parse = |i: usize| {
        if h.len() >= i + 2 {
            u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f64 / 255.0
        } else {
            0.0
        }
    };
    (parse(0), parse(2), parse(4))
}

fn draw_scene(cr: &cairo::Context, w: f64, h: f64, spec: AnimatedSpec, phase: f64) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let (br, bg, bb) = hex_rgb(spec.base);
    cr.set_operator(cairo::Operator::Source);
    cr.set_source_rgb(br, bg, bb);
    let _ = cr.paint();
    cr.set_operator(cairo::Operator::Add);

    // (cx, cy, ax, ay, faz, rx, ry, alfa): tümü tek periyotta kapalı döngü.
    const BLOBS: [(f64, f64, f64, f64, f64, f64, f64, f64); 4] = [
        (0.18, 0.22, 0.10, 0.08, 0.0, 0.58, 0.68, 0.30),
        (0.82, 0.20, 0.09, 0.10, 1.7, 0.54, 0.64, 0.27),
        (0.72, 0.78, 0.11, 0.08, 3.1, 0.60, 0.66, 0.25),
        (0.20, 0.82, 0.08, 0.09, 4.6, 0.52, 0.60, 0.23),
    ];
    let tau = std::f64::consts::TAU;
    let a = phase * tau;
    for (i, color) in spec.blobs.iter().enumerate() {
        let (r, g, b) = hex_rgb(color);
        let (cx, cy, ax, ay, ph, rx, ry, alpha) = BLOBS[i];
        let x = (cx + ax * (a + ph).sin() + ax * 0.35 * (2.0 * a + ph * 0.7).sin()) * w;
        let y = (cy + ay * (a + ph + 1.1).cos() + ay * 0.30 * (2.0 * a + ph * 1.3).cos()) * h;
        let rx = rx * w * (1.0 + 0.06 * (a + ph).sin());
        let ry = ry * h * (1.0 + 0.06 * (a + ph).cos());
        let grad = cairo::RadialGradient::new(0.0, 0.0, 0.0, 0.0, 0.0, 1.0);
        grad.add_color_stop_rgba(0.0, r, g, b, alpha);
        grad.add_color_stop_rgba(0.45, r, g, b, alpha * 0.42);
        grad.add_color_stop_rgba(1.0, r, g, b, 0.0);
        let _ = cr.save();
        cr.translate(x, y);
        cr.scale(rx, ry);
        let _ = cr.set_source(&grad);
        let _ = cr.paint();
        let _ = cr.restore();
    }
    cr.set_operator(cairo::Operator::Over);
}
