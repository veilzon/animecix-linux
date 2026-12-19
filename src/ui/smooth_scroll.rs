//! Fare tekerleği için yumuşak sayfa kaydırma.
//!
//! GTK4'te tekerlek olayları anında zıplar. Burada dikey adjustment,
//! biriken hedefe doğru 60 fps'te eksponansiyel yumuşatmayla süzülür.
//! Dokunmatik yüzey/trackpad (`ScrollUnit::Surface`) kendi akıcı kaydırmasında
//! kalır; scrollbar sürükleme ve klavye etkilenmez.

use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const FRAME_MS: u64 = 16;
/// Hedefe yaklaşma zaman sabiti (saniye). Küçük = daha hızlı oturur.
const SETTLE_TAU: f64 = 0.085;
/// Bir tekerlek adımının piksel karşılığı.
const WHEEL_STEP_PX: f64 = 96.0;

struct ScrollAnim {
    target: f64,
    applied: f64,
    last_tick: Option<Instant>,
    timer: Option<glib::SourceId>,
}

fn clamp_target(adj: &gtk::Adjustment, v: f64) -> f64 {
    let max = (adj.upper() - adj.page_size()).max(adj.lower());
    v.clamp(adj.lower(), max)
}

fn approach(current: f64, target: f64, dt: f64, tau: f64) -> f64 {
    if dt <= 0.0 || tau <= 0.0 {
        return current;
    }
    let factor = 1.0 - (-dt / tau).exp();
    current + (target - current) * factor
}

/// Bir `ScrolledWindow`'a yumuşak tekerlek kaydırmasını bağlar.
pub fn attach(scroll: &gtk::ScrolledWindow) {
    let controller = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    let state = Rc::new(RefCell::new(ScrollAnim {
        target: 0.0,
        applied: 0.0,
        last_tick: None,
        timer: None,
    }));
    let scroll_c = scroll.clone();
    let state_c = state.clone();
    controller.connect_scroll(move |ctrl, _dx, dy| {
        // Yalnızca tekerlek birimini ele al; trackpad/surface native kalsın.
        if ctrl.unit() != gtk::gdk::ScrollUnit::Wheel || dy == 0.0 {
            return glib::Propagation::Proceed;
        }
        let adj = scroll_c.vadjustment();
        let max = (adj.upper() - adj.page_size()).max(adj.lower());
        if max <= adj.lower() + 0.5 {
            return glib::Propagation::Proceed;
        }
        let mut st = state_c.borrow_mut();
        if st.timer.is_none() {
            // Yeni seri: mevcut konuma hizala (scrollbar/klavye sonrası doğru).
            st.target = adj.value();
            st.applied = adj.value();
        }
        st.target = clamp_target(&adj, st.target + dy * WHEEL_STEP_PX);
        if st.timer.is_some() {
            return glib::Propagation::Stop;
        }
        st.last_tick = Some(Instant::now());
        let adj_t = adj.clone();
        let st_t = state_c.clone();
        let id = glib::timeout_add_local(Duration::from_millis(FRAME_MS), move || {
            let mut st = st_t.borrow_mut();
            let Some(last) = st.last_tick else {
                st.timer = None;
                return glib::ControlFlow::Break;
            };
            let now = Instant::now();
            let dt = now.saturating_duration_since(last).as_secs_f64().min(0.05);
            st.last_tick = Some(now);
            let cur = adj_t.value();
            // Dışarıdan değiştiyse (scrollbar sürükleme, programatik kaydırma)
            // hedefi oraya çek; ani geri sıçrama olmasın.
            if (cur - st.applied).abs() > 2.0 {
                st.target = cur;
                st.applied = cur;
            }
            let next = approach(cur, st.target, dt, SETTLE_TAU);
            if (st.target - next).abs() <= 0.35 {
                adj_t.set_value(st.target);
                st.applied = st.target;
                st.timer = None;
                st.last_tick = None;
                return glib::ControlFlow::Break;
            }
            adj_t.set_value(next);
            st.applied = next;
            glib::ControlFlow::Continue
        });
        st.timer = Some(id);
        glib::Propagation::Stop
    });
    scroll.add_controller(controller);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approach_converges_monotonically_without_overshoot() {
        let mut cur = 0.0;
        let target = 100.0;
        let mut prev = cur;
        for _ in 0..60 {
            cur = approach(cur, target, 1.0 / 60.0, SETTLE_TAU);
            assert!(cur >= prev, "monoton artmalı");
            assert!(cur <= target, "hedefi aşmamalı");
            prev = cur;
        }
        assert!(
            (cur - target).abs() < 0.5,
            "60 karede hedefe oturmalı: {cur}"
        );
    }

    #[test]
    fn approach_handles_zero_dt_and_same_target() {
        assert_eq!(approach(42.0, 100.0, 0.0, SETTLE_TAU), 42.0);
        assert_eq!(approach(42.0, 42.0, 0.016, SETTLE_TAU), 42.0);
    }
}
