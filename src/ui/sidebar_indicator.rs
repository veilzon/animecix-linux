//! Sidebar seçim göstergesi: seçili satırın arkasında duran ve sayfa
//! değişince yeni satıra yumuşakça kayan yuvarlatılmış vurgu.

use gtk::cairo;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const FRAME_MS: u64 = 16;
const DURATION: f64 = 0.18;
const RADIUS: f64 = 12.0;
const FILL_ALPHA: f64 = 0.20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IndicatorRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone)]
pub struct SidebarIndicator {
    area: gtk::DrawingArea,
    state: Rc<RefCell<IndState>>,
    timer: Rc<RefCell<Option<glib::SourceId>>>,
}

struct IndState {
    accent: (u8, u8, u8),
    from: Option<IndicatorRect>,
    to: Option<IndicatorRect>,
    alpha_from: f64,
    alpha_to: f64,
    started: Option<Instant>,
}

impl IndState {
    fn progress(&self, now: Instant) -> f64 {
        match self.started {
            Some(t) => (now.saturating_duration_since(t).as_secs_f64() / DURATION).clamp(0.0, 1.0),
            None => 1.0,
        }
    }

    /// Şu anki görsel dikdörtgen + alfa (geçiş eğrisiyle yumuşatılmış).
    fn sample(&self, now: Instant) -> (Option<IndicatorRect>, f64) {
        let t = ease_out_cubic(self.progress(now));
        let alpha = self.alpha_from + (self.alpha_to - self.alpha_from) * t;
        match (self.from, self.to) {
            (Some(a), Some(b)) => (Some(lerp_rect(a, b, t)), alpha),
            (None, Some(b)) => (Some(b), alpha),
            (Some(a), None) => (Some(a), alpha),
            (None, None) => (None, alpha),
        }
    }
}

fn ease_out_cubic(t: f64) -> f64 {
    let u = 1.0 - t;
    1.0 - u * u * u
}

fn lerp_rect(a: IndicatorRect, b: IndicatorRect, t: f64) -> IndicatorRect {
    IndicatorRect {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
        w: a.w + (b.w - a.w) * t,
        h: a.h + (b.h - a.h) * t,
    }
}

impl SidebarIndicator {
    pub fn new() -> Self {
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_can_target(false);
        area.set_can_focus(false);
        let state = Rc::new(RefCell::new(IndState {
            accent: (0x35, 0x84, 0xE4),
            from: None,
            to: None,
            alpha_from: 0.0,
            alpha_to: 0.0,
            started: None,
        }));
        {
            let state = state.clone();
            area.set_draw_func(move |_, cr, _w, _h| {
                let st = state.borrow();
                let (rect, alpha) = st.sample(Instant::now());
                let Some(r) = rect else { return };
                if alpha <= 0.001 || r.w < 1.0 || r.h < 1.0 {
                    return;
                }
                let (ar, ag, ab) = st.accent;
                cr.set_source_rgba(
                    ar as f64 / 255.0,
                    ag as f64 / 255.0,
                    ab as f64 / 255.0,
                    FILL_ALPHA * alpha.clamp(0.0, 1.0),
                );
                rounded_rect(cr, r.x, r.y, r.w, r.h, RADIUS);
                let _ = cr.fill();
            });
        }
        Self {
            area,
            state,
            timer: Rc::new(RefCell::new(None)),
        }
    }

    pub fn widget(&self) -> &gtk::DrawingArea {
        &self.area
    }

    pub fn set_accent(&self, rgb: (u8, u8, u8)) {
        if self.state.borrow().accent != rgb {
            self.state.borrow_mut().accent = rgb;
            self.area.queue_draw();
        }
    }

    /// Seçim değişince göstergeyi hedefe kaydırır; `None` ise yumuşakça kaybeder.
    pub fn select(&self, rect: Option<IndicatorRect>, animate: bool) {
        if !animate || !crate::theme::animations_enabled() {
            {
                let mut st = self.state.borrow_mut();
                st.from = rect;
                st.to = rect;
                st.alpha_from = if rect.is_some() { 1.0 } else { 0.0 };
                st.alpha_to = st.alpha_from;
                st.started = None;
            }
            if let Some(id) = self.timer.borrow_mut().take() {
                id.remove();
            }
            self.area.queue_draw();
            return;
        }
        let now = Instant::now();
        {
            let mut st = self.state.borrow_mut();
            // Aynı hedefe tekrar gelindiyse animasyonu sıfırlama.
            if st.to == rect {
                return;
            }
            let (cur_rect, cur_alpha) = st.sample(now);
            if cur_rect.is_none() && rect.is_none() {
                st.alpha_from = 0.0;
                st.alpha_to = 0.0;
                return;
            }
            st.from = cur_rect;
            st.to = rect;
            st.alpha_from = cur_alpha;
            st.alpha_to = if rect.is_some() { 1.0 } else { 0.0 };
            st.started = Some(now);
        }
        if self.timer.borrow().is_some() {
            self.area.queue_draw();
            return;
        }
        let state = self.state.clone();
        let area = self.area.clone();
        let timer = self.timer.clone();
        let id = glib::timeout_add_local(Duration::from_millis(FRAME_MS), move || {
            let now = Instant::now();
            area.queue_draw();
            let mut st = state.borrow_mut();
            if st.started.is_none() || st.progress(now) >= 1.0 {
                st.from = st.to;
                st.alpha_from = st.alpha_to;
                st.started = None;
                drop(st);
                *timer.borrow_mut() = None;
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
        *self.timer.borrow_mut() = Some(id);
    }
}

impl Default for SidebarIndicator {
    fn default() -> Self {
        Self::new()
    }
}

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(
        x + r,
        y + h - r,
        r,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + r,
        y + r,
        r,
        std::f64::consts::PI,
        3.0 * std::f64::consts::FRAC_PI_2,
    );
    cr.close_path();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_out_moves_fast_then_settles() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert!(
            ease_out_cubic(0.5) > 0.5,
            "ease-out ortada yarıdan ileri olmalı"
        );
        assert!(ease_out_cubic(0.25) > 0.25);
    }

    #[test]
    fn lerp_rect_interpolates_translation() {
        let a = IndicatorRect {
            x: 8.0,
            y: 40.0,
            w: 140.0,
            h: 36.0,
        };
        let b = IndicatorRect {
            x: 8.0,
            y: 260.0,
            w: 140.0,
            h: 36.0,
        };
        let mid = lerp_rect(a, b, 0.5);
        assert_eq!((mid.x, mid.y, mid.w, mid.h), (8.0, 150.0, 140.0, 36.0));
    }
}
