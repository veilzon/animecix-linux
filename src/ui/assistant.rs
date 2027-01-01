//! Sade komut paleti: tek giriş satırı, gerektiğinde sonuç/onay/seçim alanı.

use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type SubmitCb = Rc<RefCell<Option<Rc<dyn Fn(String)>>>>;
type PickCb = Rc<RefCell<Option<Rc<dyn Fn(String)>>>>;
type ConfirmCb = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub struct Palette {
    window: gtk::Window,
    entry: gtk::Entry,
    body: gtk::Box,
    stream_label: RefCell<Option<gtk::Label>>,
    submit_cb: SubmitCb,
    pick_cb: PickCb,
    confirm_cb: ConfirmCb,
}

fn clear(box_: &gtk::Box) {
    let mut cur = box_.first_child();
    while let Some(child) = cur {
        let next = child.next_sibling();
        box_.remove(&child);
        cur = next;
    }
}

impl Palette {
    pub fn new(parent: &impl IsA<gtk::Window>) -> Self {
        let window = gtk::Window::builder()
            .title("Komut")
            .modal(false)
            .transient_for(parent)
            .decorated(false)
            .resizable(false)
            .default_width(660)
            .build();
        window.add_css_class("assistant-window");

        // Dışarı tıklanınca (pencere odağı kaybedince) kapan.
        let was_active = Rc::new(Cell::new(false));
        let wa = was_active.clone();
        let win_act = window.downgrade();
        window.connect_notify_local(Some("is-active"), move |w, _| {
            if w.is_active() {
                wa.set(true);
            } else if wa.replace(false) {
                if let Some(win) = win_act.upgrade() {
                    win.close();
                }
            }
        });

        let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        outer.set_margin_top(30);
        outer.set_margin_bottom(30);
        outer.set_margin_start(30);
        outer.set_margin_end(30);

        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("assistant-card");

        let top_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        top_row.add_css_class("assistant-top");

        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some("Bir komut yaz…"));
        entry.set_has_frame(false);
        entry.add_css_class("assistant-entry");
        entry.set_hexpand(true);
        top_row.append(&entry);

        let close_btn = gtk::Button::from_icon_name("window-close-symbolic");
        close_btn.add_css_class("flat");
        close_btn.add_css_class("assistant-close");
        close_btn.set_tooltip_text(Some("Kapat (Esc)"));
        close_btn.set_valign(gtk::Align::Center);
        let win_close = window.downgrade();
        close_btn.connect_clicked(move |_| {
            if let Some(w) = win_close.upgrade() {
                w.close();
            }
        });
        top_row.append(&close_btn);
        card.append(&top_row);

        let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
        body.add_css_class("assistant-body");
        body.set_visible(false);
        card.append(&body);

        outer.append(&card);
        window.set_child(Some(&outer));

        let history: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let hist_pos = Rc::new(Cell::new(0usize));
        let submit_cb: SubmitCb = Rc::new(RefCell::new(None));
        let pick_cb: PickCb = Rc::new(RefCell::new(None));
        let confirm_cb: ConfirmCb = Rc::new(RefCell::new(None));

        // Esc: kapat.
        let esc = gtk::EventControllerKey::new();
        esc.set_propagation_phase(gtk::PropagationPhase::Capture);
        let win_w = window.downgrade();
        esc.connect_key_pressed(move |_, keyval, _, _| {
            if keyval == gtk::gdk::Key::Escape {
                if let Some(w) = win_w.upgrade() {
                    w.close();
                }
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(esc);

        // ↑/↓: komut geçmişi.
        let hist_keys = gtk::EventControllerKey::new();
        hist_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let entry_w = entry.downgrade();
        let hist_c = history.clone();
        let pos_c = hist_pos.clone();
        hist_keys.connect_key_pressed(move |_, keyval, _, _| {
            let Some(e) = entry_w.upgrade() else {
                return glib::Propagation::Proceed;
            };
            match keyval {
                gtk::gdk::Key::Up => {
                    let hist = hist_c.borrow();
                    let pos = pos_c.get();
                    if !hist.is_empty() && pos < hist.len() {
                        let np = pos + 1;
                        pos_c.set(np);
                        e.set_text(&hist[hist.len() - np]);
                        e.set_position(-1);
                    }
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::Down => {
                    let pos = pos_c.get();
                    if pos > 0 {
                        let np = pos - 1;
                        pos_c.set(np);
                        if np == 0 {
                            e.set_text("");
                        } else {
                            let hist = hist_c.borrow();
                            if let Some(s) = hist.get(hist.len() - np) {
                                e.set_text(s);
                                e.set_position(-1);
                            }
                        }
                    }
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        entry.add_controller(hist_keys);

        // Enter: gönder.
        let submit_c = submit_cb.clone();
        let hist_enter = history.clone();
        let pos_enter = hist_pos.clone();
        entry.connect_activate(move |e| {
            let text = e.text().trim().to_string();
            if text.is_empty() {
                return;
            }
            {
                let mut h = hist_enter.borrow_mut();
                if h.last().map(String::as_str) != Some(text.as_str()) {
                    h.push(text.clone());
                }
                if h.len() > 30 {
                    h.remove(0);
                }
            }
            pos_enter.set(0);
            let cb = submit_c.borrow().clone();
            if let Some(cb) = cb {
                cb(text);
            }
        });

        Self {
            window,
            entry,
            body,
            stream_label: RefCell::new(None),
            submit_cb,
            pick_cb,
            confirm_cb,
        }
    }

    pub fn connect_submit(&self, cb: impl Fn(String) + 'static) {
        *self.submit_cb.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn present(&self) {
        self.window.present();
        self.entry.grab_focus();
    }

    pub fn close(&self) {
        self.window.close();
    }

    pub fn is_open(&self) -> bool {
        self.window.is_visible()
    }

    fn reset_callbacks(&self) {
        *self.pick_cb.borrow_mut() = None;
        *self.confirm_cb.borrow_mut() = None;
        *self.stream_label.borrow_mut() = None;
    }

    fn begin_body(&self) {
        self.reset_callbacks();
        clear(&self.body);
        self.body.set_visible(true);
    }

    pub fn set_loading(&self) {
        self.begin_body();
        let sp = gtk::Spinner::new();
        sp.add_css_class("assistant-spinner");
        sp.set_halign(gtk::Align::Start);
        sp.set_margin_top(4);
        sp.set_margin_bottom(4);
        sp.start();
        self.body.append(&sp);
    }

    pub fn show_error(&self, message: &str) {
        self.begin_body();
        let lbl = gtk::Label::new(Some(message));
        lbl.add_css_class("assistant-error");
        lbl.set_xalign(0.0);
        lbl.set_wrap(true);
        lbl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        self.body.append(&lbl);
    }

    pub fn show_text(&self, text: &str) {
        self.begin_body();
        let lbl = gtk::Label::new(Some(text));
        lbl.add_css_class("assistant-text");
        lbl.set_xalign(0.0);
        lbl.set_wrap(true);
        lbl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        lbl.set_max_width_chars(72);
        self.body.append(&lbl);
    }

    pub fn append_stream_delta(&self, delta: &str) {
        if let Some(lbl) = self.stream_label.borrow().as_ref() {
            let mut cur = lbl.text().to_string();
            cur.push_str(delta);
            lbl.set_text(&cur);
            return;
        }
        self.begin_body();
        let lbl = gtk::Label::new(Some(delta));
        lbl.add_css_class("assistant-text");
        lbl.set_xalign(0.0);
        lbl.set_wrap(true);
        lbl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        lbl.set_max_width_chars(72);
        self.body.append(&lbl);
        *self.stream_label.borrow_mut() = Some(lbl);
    }

    pub fn has_stream_text(&self) -> bool {
        self.stream_label.borrow().is_some()
    }

    pub fn show_options(
        &self,
        question: &str,
        options: &[String],
        on_pick: impl Fn(String) + 'static,
    ) {
        self.begin_body();
        let q = gtk::Label::new(Some(question));
        q.add_css_class("assistant-text");
        q.set_xalign(0.0);
        q.set_wrap(true);
        q.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        self.body.append(&q);
        let cb: Rc<dyn Fn(String)> = Rc::new(on_pick);
        *self.pick_cb.borrow_mut() = Some(cb.clone());
        for opt in options {
            let b = gtk::Button::with_label(opt);
            b.add_css_class("assistant-choice");
            b.set_halign(gtk::Align::Start);
            let choice = opt.clone();
            let cb_c = cb.clone();
            b.connect_clicked(move |_| cb_c(choice.clone()));
            self.body.append(&b);
        }
    }

    pub fn show_confirm(
        &self,
        summary: &str,
        confirm_label: &str,
        destructive: bool,
        on_confirm: impl Fn() + 'static,
    ) {
        self.begin_body();
        let lbl = gtk::Label::new(Some(summary));
        lbl.add_css_class("assistant-summary");
        lbl.set_xalign(0.0);
        lbl.set_wrap(true);
        lbl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        self.body.append(&lbl);

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.add_css_class("assistant-actions");
        actions.set_halign(gtk::Align::End);
        actions.set_margin_top(2);

        let cancel = gtk::Button::with_label("Vazgeç");
        cancel.add_css_class("flat");
        let win_c = self.window.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(w) = win_c.upgrade() {
                w.close();
            }
        });
        actions.append(&cancel);

        let ok = gtk::Button::with_label(confirm_label);
        if destructive {
            ok.add_css_class("destructive-action");
        } else {
            ok.add_css_class("suggested-action");
        }
        let cb: Rc<dyn Fn()> = Rc::new(on_confirm);
        *self.confirm_cb.borrow_mut() = Some(cb.clone());
        ok.connect_clicked(move |_| {
            cb();
        });
        actions.append(&ok);
        self.body.append(&actions);
    }
}
