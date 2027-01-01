//! Modern komut paneli: eklemeli konuşma akışı, canlı araç durumu ve öneri kartları.

use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

type SubmitCb = Rc<RefCell<Option<Rc<dyn Fn(String)>>>>;
type StopCb = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

#[derive(Clone)]
pub struct AssistantCard {
    pub id: u64,
    pub name: String,
    pub meta: String,
    pub reason: String,
}

struct ToolRow {
    id: String,
    icon: gtk::Label,
    label: gtk::Label,
}

struct ActivityState {
    root: gtk::Box,
    header: gtk::Button,
    header_label: gtk::Label,
    chevron: gtk::Label,
    rows: gtk::Box,
    expanded: Rc<Cell<bool>>,
    count: usize,
    has_error: bool,
}

#[derive(Default)]
struct PaletteState {
    assistant_box: Option<gtk::Box>,
    stream_label: Option<gtk::Label>,
    stream_text: String,
    thinking: Option<gtk::Box>,
    activity: Option<ActivityState>,
    tool_rows: Vec<ToolRow>,
}

pub struct Palette {
    window: gtk::Window,
    entry: gtk::Entry,
    body: gtk::Box,
    scroll: gtk::ScrolledWindow,
    stop_btn: gtk::Button,
    running: Rc<Cell<bool>>,
    state: Rc<RefCell<PaletteState>>,
    submit_cb: SubmitCb,
    stop_cb: StopCb,
}

fn scroll_bottom(sw: &gtk::ScrolledWindow) {
    let adj = sw.vadjustment();
    glib::timeout_add_local_once(Duration::from_millis(12), move || {
        adj.set_value(adj.upper());
    });
}

fn add_shimmer(label: &gtk::Label) {
    if crate::theme::animations_enabled() {
        label.add_css_class("assistant-shimmer");
    }
}

fn label_styled(text: &str, class: &str) -> gtk::Label {
    let lbl = gtk::Label::new(Some(text));
    lbl.add_css_class(class);
    lbl.set_xalign(0.0);
    lbl.set_wrap(true);
    lbl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    lbl.set_max_width_chars(72);
    lbl.set_halign(gtk::Align::Fill);
    lbl.set_hexpand(true);
    lbl
}

impl Palette {
    pub fn new(parent: &impl IsA<gtk::Window>) -> Self {
        let window = gtk::Window::builder()
            .title("AnimeciX Asistan")
            .modal(false)
            .transient_for(parent)
            .decorated(false)
            .resizable(false)
            .default_width(660)
            .build();
        window.add_css_class("assistant-window");

        let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        outer.set_margin_top(30);
        outer.set_margin_bottom(30);
        outer.set_margin_start(30);
        outer.set_margin_end(30);

        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("assistant-card");

        let top_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        top_row.add_css_class("assistant-top");

        let badge = gtk::Label::new(Some("AI"));
        badge.add_css_class("assistant-badge");
        badge.set_size_request(28, 28);
        badge.set_xalign(0.5);
        badge.set_yalign(0.5);
        badge.set_halign(gtk::Align::Center);
        badge.set_valign(gtk::Align::Center);
        top_row.append(&badge);

        let heading = gtk::Label::new(Some("Asistan"));
        heading.add_css_class("assistant-heading");
        heading.set_hexpand(true);
        heading.set_halign(gtk::Align::Start);
        top_row.append(&heading);

        let stop_btn = gtk::Button::with_label("Durdur");
        stop_btn.add_css_class("flat");
        stop_btn.add_css_class("assistant-stop");
        stop_btn.set_visible(false);
        stop_btn.set_tooltip_text(Some("Durdur (Esc)"));
        top_row.append(&stop_btn);

        let close_btn = gtk::Button::from_icon_name("window-close-symbolic");
        close_btn.add_css_class("flat");
        close_btn.add_css_class("assistant-close");
        close_btn.set_tooltip_text(Some("Kapat (Esc)"));
        close_btn.set_valign(gtk::Align::Center);
        top_row.append(&close_btn);
        card.append(&top_row);

        let input_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        input_row.add_css_class("assistant-input-row");

        let search_icon = gtk::Image::from_icon_name("system-search-symbolic");
        search_icon.add_css_class("assistant-input-icon");
        search_icon.set_valign(gtk::Align::Center);
        input_row.append(&search_icon);

        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some("Bir şey sor, ara ya da yap…"));
        entry.set_has_frame(false);
        entry.add_css_class("assistant-entry");
        entry.set_hexpand(true);
        input_row.append(&entry);

        let enter_hint = gtk::Label::new(Some("↵"));
        enter_hint.add_css_class("assistant-enter-hint");
        enter_hint.set_valign(gtk::Align::Center);
        input_row.append(&enter_hint);
        card.append(&input_row);

        let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
        body.add_css_class("assistant-body");

        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .propagate_natural_height(true)
            .max_content_height(470)
            .min_content_height(0)
            .build();
        scroll.add_css_class("assistant-scroll");
        scroll.set_child(Some(&body));
        scroll.set_visible(false);
        card.append(&scroll);

        outer.append(&card);
        window.set_child(Some(&outer));

        let submit_cb: SubmitCb = Rc::new(RefCell::new(None));
        let stop_cb: StopCb = Rc::new(RefCell::new(None));
        let running = Rc::new(Cell::new(false));
        let state = Rc::new(RefCell::new(PaletteState::default()));
        let history: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let hist_pos = Rc::new(Cell::new(0usize));

        // Dışarı tıklayınca yalnızca boştayken kapan; iş sürerken açık kal.
        let was_active = Rc::new(Cell::new(false));
        let wa = was_active.clone();
        let win_act = window.downgrade();
        let run_focus = running.clone();
        window.connect_notify_local(Some("is-active"), move |w, _| {
            if w.is_active() {
                wa.set(true);
            } else if wa.replace(false) && !run_focus.get() {
                if let Some(win) = win_act.upgrade() {
                    win.close();
                }
            }
        });

        // Esc: çalışıyorsa durdur, boştaysa kapat.
        let esc = gtk::EventControllerKey::new();
        esc.set_propagation_phase(gtk::PropagationPhase::Capture);
        let win_w = window.downgrade();
        let run_esc = running.clone();
        let stop_esc = stop_cb.clone();
        esc.connect_key_pressed(move |_, keyval, _, _| {
            if keyval == gtk::gdk::Key::Escape {
                if run_esc.get() {
                    let cb = stop_esc.borrow().clone();
                    if let Some(cb) = cb {
                        cb();
                    }
                } else if let Some(w) = win_w.upgrade() {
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
        let entry_clear = entry.clone();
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
            entry_clear.set_text("");
            let cb = submit_c.borrow().clone();
            if let Some(cb) = cb {
                cb(text);
            }
        });

        let palette = Self {
            window,
            entry,
            body,
            scroll,
            stop_btn,
            running,
            state,
            submit_cb,
            stop_cb,
        };

        // Durdur düğmesi.
        {
            let run = palette.running.clone();
            let stop_c = palette.stop_cb.clone();
            palette.stop_btn.connect_clicked(move |_| {
                if run.get() {
                    let cb = stop_c.borrow().clone();
                    if let Some(cb) = cb {
                        cb();
                    }
                }
            });
        }
        // Kapat düğmesi.
        {
            let win_c = palette.window.downgrade();
            let run = palette.running.clone();
            let stop_c = palette.stop_cb.clone();
            close_btn.connect_clicked(move |_| {
                if run.get() {
                    let cb = stop_c.borrow().clone();
                    if let Some(cb) = cb {
                        cb();
                    }
                } else if let Some(w) = win_c.upgrade() {
                    w.close();
                }
            });
        }
        palette
    }

    pub fn connect_submit(&self, cb: impl Fn(String) + 'static) {
        *self.submit_cb.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn connect_stop(&self, cb: impl Fn() + 'static) {
        *self.stop_cb.borrow_mut() = Some(Rc::new(cb));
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

    pub fn is_running(&self) -> bool {
        self.running.get()
    }

    fn remove_thinking(&self) {
        let thinking = self.state.borrow_mut().thinking.take();
        if let Some(w) = thinking {
            w.unparent();
        }
    }

    pub fn begin_turn(&self, user_text: &str) {
        self.remove_thinking();
        {
            let mut st = self.state.borrow_mut();
            st.activity = None;
            st.tool_rows.clear();
            st.stream_label = None;
            st.stream_text.clear();
        }
        self.running.set(true);
        self.stop_btn.set_visible(true);

        let turn = gtk::Box::new(gtk::Orientation::Vertical, 10);
        turn.add_css_class("assistant-turn");

        let user_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        user_row.set_halign(gtk::Align::End);
        let bubble = gtk::Label::new(Some(user_text));
        bubble.add_css_class("assistant-user-bubble");
        bubble.set_wrap(true);
        bubble.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        bubble.set_xalign(0.0);
        bubble.set_max_width_chars(56);
        user_row.append(&bubble);
        turn.append(&user_row);

        let assistant_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        assistant_box.add_css_class("assistant-assistant");
        assistant_box.set_hexpand(true);
        turn.append(&assistant_box);

        self.body.append(&turn);
        self.scroll.set_visible(true);
        self.state.borrow_mut().assistant_box = Some(assistant_box);
        self.set_thinking();
        scroll_bottom(&self.scroll);
    }

    pub fn set_thinking(&self) {
        self.remove_thinking();
        let Some(assistant_box) = self.state.borrow().assistant_box.clone() else {
            return;
        };
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.add_css_class("assistant-thinking");
        let spinner = gtk::Spinner::new();
        spinner.add_css_class("assistant-spinner");
        spinner.start();
        row.append(&spinner);
        let lbl = gtk::Label::new(Some("Düşünüyor"));
        lbl.add_css_class("assistant-status");
        add_shimmer(&lbl);
        row.append(&lbl);
        assistant_box.append(&row);
        self.state.borrow_mut().thinking = Some(row);
        scroll_bottom(&self.scroll);
    }

    pub fn begin_model_turn(&self) {
        self.remove_thinking();
        let mut st = self.state.borrow_mut();
        st.stream_label = None;
        st.stream_text.clear();
    }

    pub fn append_stream_delta(&self, delta: &str) {
        self.remove_thinking();
        let mut st = self.state.borrow_mut();
        if st.stream_label.is_none() {
            let Some(assistant_box) = st.assistant_box.clone() else {
                return;
            };
            let lbl = label_styled("", "assistant-text");
            assistant_box.append(&lbl);
            st.stream_label = Some(lbl);
            st.stream_text.clear();
        }
        st.stream_text.push_str(delta);
        if let Some(lbl) = st.stream_label.as_ref() {
            lbl.set_markup(&markdown_to_pango(&st.stream_text));
        }
        drop(st);
        scroll_bottom(&self.scroll);
    }

    pub fn current_reply_text(&self) -> String {
        self.state.borrow().stream_text.clone()
    }

    fn ensure_activity(&self) -> Option<()> {
        if self.state.borrow().activity.is_some() {
            return Some(());
        }
        let assistant_box = self.state.borrow().assistant_box.clone()?;
        let root = gtk::Box::new(gtk::Orientation::Vertical, 4);
        root.add_css_class("assistant-activity");

        let header = gtk::Button::new();
        header.add_css_class("flat");
        header.add_css_class("assistant-activity-head");
        header.set_halign(gtk::Align::Start);

        let head_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let chevron = gtk::Label::new(Some("▾"));
        chevron.add_css_class("assistant-chevron");
        head_row.append(&chevron);
        let header_label = gtk::Label::new(Some("Çalışıyor"));
        header_label.add_css_class("assistant-activity-title");
        add_shimmer(&header_label);
        head_row.append(&header_label);
        header.set_child(Some(&head_row));

        let rows = gtk::Box::new(gtk::Orientation::Vertical, 4);
        rows.add_css_class("assistant-activity-rows");

        let expanded = Rc::new(Cell::new(true));
        {
            let rows_c = rows.clone();
            let chevron_c = chevron.clone();
            let exp_c = expanded.clone();
            header.connect_clicked(move |_| {
                let now = !exp_c.get();
                exp_c.set(now);
                rows_c.set_visible(now);
                chevron_c.set_text(if now { "▾" } else { "▸" });
            });
        }

        root.append(&header);
        root.append(&rows);
        assistant_box.append(&root);

        let activity = ActivityState {
            root,
            header,
            header_label,
            chevron,
            rows,
            expanded,
            count: 0,
            has_error: false,
        };
        self.state.borrow_mut().activity = Some(activity);
        Some(())
    }

    pub fn begin_activity(&self) {
        self.remove_thinking();
        if let Some(()) = self.ensure_activity() {
            if let Some(act) = self.state.borrow().activity.as_ref() {
                act.header.set_visible(false);
            }
        }
    }

    pub fn tool_started(&self, id: &str, label: &str) {
        self.remove_thinking();
        if self.ensure_activity().is_none() {
            return;
        }
        let mut st = self.state.borrow_mut();
        let Some(act) = st.activity.as_mut() else {
            return;
        };
        act.count += 1;
        act.header.set_visible(act.count > 1);
        let text = if act.count > 1 {
            format!("Çalışıyor · {} işlem", act.count)
        } else {
            "Çalışıyor".to_string()
        };
        act.header_label.set_text(&text);
        add_shimmer(&act.header_label);

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.add_css_class("assistant-tool-row");
        let icon = gtk::Label::new(Some("●"));
        icon.add_css_class("assistant-tool-icon");
        icon.add_css_class("assistant-tool-active");
        row.append(&icon);
        let lbl = gtk::Label::new(Some(&format!("{label}…")));
        lbl.add_css_class("assistant-tool-label");
        lbl.set_xalign(0.0);
        lbl.set_wrap(true);
        lbl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        lbl.set_hexpand(true);
        add_shimmer(&lbl);
        row.append(&lbl);
        act.rows.append(&row);
        st.tool_rows.push(ToolRow {
            id: id.to_string(),
            icon,
            label: lbl,
        });
        drop(st);
        scroll_bottom(&self.scroll);
    }

    pub fn tool_finished(&self, id: &str, done_label: &str, ok: bool) {
        let mut st = self.state.borrow_mut();
        if let Some(row) = st.tool_rows.iter().find(|r| r.id == id) {
            row.icon.remove_css_class("assistant-tool-active");
            row.icon.add_css_class(if ok {
                "assistant-tool-done"
            } else {
                "assistant-tool-error"
            });
            row.icon.set_text(if ok { "✓" } else { "!" });
            row.label.remove_css_class("assistant-shimmer");
            row.label.set_text(done_label);
        }
        if !ok {
            if let Some(act) = st.activity.as_mut() {
                act.has_error = true;
            }
        }
    }

    fn finish_activity(&self) {
        let act = self.state.borrow_mut().activity.take();
        if let Some(act) = act {
            if act.count == 0 {
                act.root.unparent();
                return;
            }
            act.header_label.remove_css_class("assistant-shimmer");
            if act.count == 1 {
                act.header.set_visible(false);
                return;
            }
            act.header.set_visible(true);
            act.header_label
                .set_text(&format!("Toplam {} işlem", act.count));
            if !act.has_error {
                act.rows.set_visible(false);
                act.chevron.set_text("▸");
                act.expanded.set(false);
            }
        }
    }

    pub fn finish_turn(&self) {
        self.remove_thinking();
        self.finish_activity();
        self.running.set(false);
        self.stop_btn.set_visible(false);
        scroll_bottom(&self.scroll);
    }

    pub fn append_error(&self, message: &str) {
        self.remove_thinking();
        let lbl = label_styled(message, "assistant-error");
        if let Some(assistant_box) = self.state.borrow().assistant_box.clone() {
            assistant_box.append(&lbl);
        }
        scroll_bottom(&self.scroll);
    }

    pub fn append_note(&self, message: &str) {
        self.remove_thinking();
        let lbl = label_styled(message, "assistant-note");
        if let Some(assistant_box) = self.state.borrow().assistant_box.clone() {
            assistant_box.append(&lbl);
        }
        scroll_bottom(&self.scroll);
    }

    pub fn show_stopped(&self) {
        self.remove_thinking();
        self.finish_activity();
        self.running.set(false);
        self.stop_btn.set_visible(false);
        let lbl = label_styled("Durduruldu.", "assistant-stopped");
        if let Some(assistant_box) = self.state.borrow().assistant_box.clone() {
            assistant_box.append(&lbl);
        }
        scroll_bottom(&self.scroll);
    }

    pub fn show_options(
        &self,
        question: &str,
        options: &[String],
        on_pick: impl Fn(String) + 'static,
    ) {
        self.remove_thinking();
        let Some(assistant_box) = self.state.borrow().assistant_box.clone() else {
            return;
        };
        let wrap = gtk::Box::new(gtk::Orientation::Vertical, 8);
        wrap.add_css_class("assistant-options");
        let q = label_styled(question, "assistant-text");
        wrap.append(&q);
        let buttons: Rc<RefCell<Vec<gtk::Button>>> = Rc::new(RefCell::new(Vec::new()));
        let cb: Rc<dyn Fn(String)> = Rc::new(on_pick);
        for opt in options {
            let b = gtk::Button::with_label(opt);
            b.add_css_class("assistant-choice");
            b.set_halign(gtk::Align::Start);
            let choice = opt.clone();
            let cb_c = cb.clone();
            let btns = buttons.clone();
            b.connect_clicked(move |_| {
                for b in btns.borrow().iter() {
                    b.set_sensitive(false);
                }
                cb_c(choice.clone());
            });
            buttons.borrow_mut().push(b.clone());
            wrap.append(&b);
        }
        assistant_box.append(&wrap);
        scroll_bottom(&self.scroll);
    }

    pub fn show_confirm(
        &self,
        summary: &str,
        confirm_label: &str,
        destructive: bool,
        on_confirm: impl Fn() + 'static,
        on_cancel: impl Fn() + 'static,
    ) {
        self.remove_thinking();
        let Some(assistant_box) = self.state.borrow().assistant_box.clone() else {
            return;
        };
        let wrap = gtk::Box::new(gtk::Orientation::Vertical, 8);
        wrap.add_css_class("assistant-confirm");
        let lbl = label_styled(summary, "assistant-summary");
        wrap.append(&lbl);

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.add_css_class("assistant-actions");
        actions.set_halign(gtk::Align::End);

        let cancel = gtk::Button::with_label("Vazgeç");
        cancel.add_css_class("flat");
        actions.append(&cancel);

        let ok = gtk::Button::with_label(confirm_label);
        if destructive {
            ok.add_css_class("destructive-action");
        } else {
            ok.add_css_class("suggested-action");
        }
        actions.append(&ok);
        wrap.append(&actions);

        let cancel_c = cancel.clone();
        let ok_c = ok.clone();
        let cancel_cb: Rc<dyn Fn()> = Rc::new(on_cancel);
        let confirm_cb: Rc<dyn Fn()> = Rc::new(on_confirm);
        {
            let cb = cancel_cb.clone();
            let c1 = cancel_c.clone();
            let o1 = ok_c.clone();
            cancel.connect_clicked(move |_| {
                c1.set_sensitive(false);
                o1.set_sensitive(false);
                cb();
            });
        }
        {
            let cb = confirm_cb.clone();
            let c2 = cancel_c.clone();
            let o2 = ok_c.clone();
            ok.connect_clicked(move |_| {
                c2.set_sensitive(false);
                o2.set_sensitive(false);
                cb();
            });
        }
        assistant_box.append(&wrap);
        scroll_bottom(&self.scroll);
    }

    pub fn show_cards(
        &self,
        cards: &[AssistantCard],
        on_action: impl Fn(u64, &'static str) + 'static,
    ) {
        if cards.is_empty() {
            return;
        }
        let Some(assistant_box) = self.state.borrow().assistant_box.clone() else {
            return;
        };
        let wrap = gtk::Box::new(gtk::Orientation::Vertical, 6);
        wrap.add_css_class("assistant-cards");
        let cb: Rc<dyn Fn(u64, &'static str)> = Rc::new(on_action);
        for card in cards {
            let card_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
            card_box.add_css_class("assistant-rec-card");

            let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let name = gtk::Label::new(Some(&card.name));
            name.add_css_class("assistant-rec-name");
            name.set_xalign(0.0);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.set_hexpand(true);
            head.append(&name);
            if !card.meta.is_empty() {
                let meta = gtk::Label::new(Some(&card.meta));
                meta.add_css_class("assistant-rec-meta");
                meta.set_xalign(1.0);
                head.append(&meta);
            }
            card_box.append(&head);

            if !card.reason.is_empty() {
                let reason = gtk::Label::new(Some(&card.reason));
                reason.add_css_class("assistant-rec-reason");
                reason.set_xalign(0.0);
                reason.set_wrap(true);
                reason.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                reason.set_max_width_chars(64);
                card_box.append(&reason);
            }

            let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let details = gtk::Button::with_label("Bölümleri aç");
            details.add_css_class("flat");
            details.add_css_class("assistant-rec-btn");
            let fav = gtk::Button::with_label("Favorilere ekle");
            fav.add_css_class("flat");
            fav.add_css_class("assistant-rec-btn");
            let id = card.id;
            let cb1 = cb.clone();
            details.connect_clicked(move |_| cb1(id, "details"));
            let cb2 = cb.clone();
            fav.connect_clicked(move |_| cb2(id, "favorite"));
            actions.append(&details);
            actions.append(&fav);
            card_box.append(&actions);

            wrap.append(&card_box);
        }
        assistant_box.append(&wrap);
        scroll_bottom(&self.scroll);
    }
}

fn escape_pango(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_attr(s: &str) -> String {
    escape_pango(s).replace('"', "&quot;")
}

fn inline_markdown(s: &str) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    let mut text_start = 0usize;
    while i < s.len() {
        let rest = &s[i..];
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(rel) = after.find("**") {
                let inner = &after[..rel];
                if !inner.is_empty() {
                    out.push_str(&escape_pango(&s[text_start..i]));
                    out.push_str("<b>");
                    out.push_str(&inline_markdown(inner));
                    out.push_str("</b>");
                    i += 2 + rel + 2;
                    text_start = i;
                    continue;
                }
            }
            i += 2;
            continue;
        }
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(rel) = after.find('`') {
                let inner = &after[..rel];
                if !inner.is_empty() {
                    out.push_str(&escape_pango(&s[text_start..i]));
                    out.push_str("<tt>");
                    out.push_str(&escape_pango(inner));
                    out.push_str("</tt>");
                    i += 1 + rel + 1;
                    text_start = i;
                    continue;
                }
            }
            i += 1;
            continue;
        }
        if rest.starts_with('[') {
            if let Some(close) = rest.find("](") {
                if let Some(end_rel) = rest[close + 2..].find(')') {
                    let end = close + 2 + end_rel;
                    let label = &rest[1..close];
                    let url = &rest[close + 2..end];
                    if !label.is_empty() && !url.is_empty() {
                        out.push_str(&escape_pango(&s[text_start..i]));
                        out.push_str("<a href=\"");
                        out.push_str(&escape_attr(url));
                        out.push_str("\">");
                        out.push_str(&inline_markdown(label));
                        out.push_str("</a>");
                        i += end + 1;
                        text_start = i;
                        continue;
                    }
                }
            }
            i += 1;
            continue;
        }
        if let Some(after) = rest.strip_prefix('*') {
            if let Some(rel) = after.find('*') {
                let inner = &after[..rel];
                if !inner.is_empty() {
                    out.push_str(&escape_pango(&s[text_start..i]));
                    out.push_str("<i>");
                    out.push_str(&inline_markdown(inner));
                    out.push_str("</i>");
                    i += 1 + rel + 1;
                    text_start = i;
                    continue;
                }
            }
            i += 1;
            continue;
        }
        let ch = rest.chars().next().unwrap();
        i += ch.len_utf8();
    }
    out.push_str(&escape_pango(&s[text_start..]));
    out
}

pub fn markdown_to_pango(input: &str) -> String {
    let normalized = input.replace("\r\n", "\n");
    let mut out = String::new();
    let mut in_code = false;
    let mut code_buf = String::new();
    for raw_line in normalized.split('\n') {
        let trimmed = raw_line.trim_start();
        if trimmed.starts_with("```") {
            if in_code {
                out.push_str("<tt>");
                out.push_str(&escape_pango(code_buf.trim_end_matches('\n')));
                out.push_str("</tt>\n");
                code_buf.clear();
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push_str(raw_line);
            code_buf.push('\n');
            continue;
        }
        let hashes = trimmed.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes)
            && trimmed
                .chars()
                .nth(hashes)
                .map(|c| c == ' ')
                .unwrap_or(false)
        {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            let rest = trimmed[hashes + 1..].trim().trim_end_matches('#').trim();
            out.push_str("<b>");
            out.push_str(&inline_markdown(rest));
            out.push_str("</b>\n");
            continue;
        }
        if matches!(trimmed, "---" | "***" | "___") {
            if !out.ends_with("\n\n") {
                out.push('\n');
            }
            continue;
        }
        let indent = raw_line.len() - trimmed.len();
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            if indent > 0 {
                for _ in 0..(indent / 2).min(3) {
                    out.push_str("  ");
                }
            }
            out.push_str("• ");
            out.push_str(&inline_markdown(rest));
            out.push('\n');
            continue;
        }
        if trimmed.is_empty() {
            if !out.ends_with("\n\n") {
                out.push('\n');
            }
            continue;
        }
        out.push_str(&inline_markdown(raw_line));
        out.push('\n');
    }
    if in_code && !code_buf.is_empty() {
        out.push_str("<tt>");
        out.push_str(&escape_pango(code_buf.trim_end_matches('\n')));
        out.push_str("</tt>\n");
    }
    while out.ends_with('\n') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_renders_bold_bullets_and_paragraphs() {
        let input = "- **Dan Da Dan** (8.9) — Lise aşkı, paranormal gizem.\n- **SPY×FAMILY** (8.7) — Komedi ve aksiyon.\n\nDaha sakin bir şey istersen söyle.";
        let html = markdown_to_pango(input);
        assert!(html.contains("• <b>Dan Da Dan</b> (8.9)"));
        assert!(html.contains("• <b>SPY×FAMILY</b> (8.7)"));
        assert!(!html.contains("**"));
        assert!(!html.contains("\n- "));
        assert!(html.contains("\n\nDaha sakin"));
    }

    #[test]
    fn markdown_renders_inline_code_italic_links_and_escapes() {
        let html = markdown_to_pango(
            "Denemek için `kubectl` ya da *yardım*. Ayrıca [Kaynak](https://example.com/a?x=1&y=2) ve 5 < 6 & 7 > 2.",
        );
        assert!(html.contains("<tt>kubectl</tt>"));
        assert!(html.contains("<i>yardım</i>"));
        assert!(html.contains("<a href=\"https://example.com/a?x=1&amp;y=2\">Kaynak</a>"));
        assert!(html.contains("5 &lt; 6 &amp; 7 &gt; 2"));
    }

    #[test]
    fn markdown_renders_headings_and_code_blocks() {
        let html = markdown_to_pango("## Başlık\n\n```\nlet x = 1 < 2;\n```");
        assert!(html.contains("<b>Başlık</b>"));
        assert!(html.contains("<tt>let x = 1 &lt; 2;</tt>"));
    }

    #[test]
    fn markdown_leaves_unclosed_markers_as_text() {
        let html = markdown_to_pango("**yarım cümle");
        assert!(html.contains("**yarım cümle"));
        let html = markdown_to_pango("normal *işaretsiz metin");
        assert!(html.contains("*işaretsiz metin"));
    }
}
