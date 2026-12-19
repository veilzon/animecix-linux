use crate::api::FansubInfo;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub fn show_fansub_dialog(
    parent: &impl IsA<gtk::Window>,
    title: &str,
    fansubs: Vec<FansubInfo>,
    quality_rx: Option<std::sync::mpsc::Receiver<(i64, String)>>,
    on_select: impl Fn(FansubInfo, bool) + 'static,
) {
    let dialog = gtk::Window::builder()
        .title(title)
        .modal(true)
        .transient_for(parent)
        .default_width(420)
        .default_height(360)
        .resizable(false)
        .build();

    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 8);
    vbox.set_margin_top(16);
    vbox.set_margin_bottom(16);
    vbox.set_margin_start(16);
    vbox.set_margin_end(16);

    let header = gtk::Label::new(Some("Çeviri Seç"));
    header.add_css_class("title-2");
    header.set_xalign(0.0);
    vbox.append(&header);

    let count_text = if fansubs.is_empty() {
        "Çeviri bulunamadı".to_string()
    } else {
        format!("{} çeviri mevcut", fansubs.len())
    };
    let subtitle = gtk::Label::new(Some(&count_text));
    subtitle.add_css_class("dim-label");
    subtitle.set_xalign(0.0);
    vbox.append(&subtitle);

    let scrolled = gtk::ScrolledWindow::new();
    crate::ui::smooth_scroll::attach(&scrolled);
    scrolled.set_vexpand(true);
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);

    let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let on_select = Rc::new(on_select);
    // "Diğer bölümler için de bu çeviriyi otomatik aç" tiki.
    let remember = Rc::new(Cell::new(false));
    let quality_labels = Rc::new(RefCell::new(HashMap::<i64, gtk::Label>::new()));
    let probing = quality_rx.is_some();

    for fs in &fansubs {
        let row = gtk::Button::new();
        row.add_css_class("card");
        row.set_halign(gtk::Align::Fill);

        let hbox = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        hbox.set_margin_top(10);
        hbox.set_margin_bottom(10);
        hbox.set_margin_start(12);
        hbox.set_margin_end(12);

        let vb = gtk::Box::new(gtk::Orientation::Vertical, 2);
        vb.set_hexpand(true);
        let name_lbl = gtk::Label::new(Some(&fs.name));
        name_lbl.add_css_class("title-4");
        name_lbl.set_xalign(0.0);
        name_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        vb.append(&name_lbl);
        let quality_text = if crate::veilzonsubs::is_client_source(fs) {
            format!("Kalite: {}", crate::veilzonsubs::STATIC_QUALITY)
        } else if probing {
            "Kalite: ölçülüyor…".to_string()
        } else {
            "Kalite: otomatik".to_string()
        };
        let q_lbl = gtk::Label::new(Some(&quality_text));
        q_lbl.add_css_class("dim-label");
        q_lbl.add_css_class("caption");
        q_lbl.set_xalign(0.0);
        vb.append(&q_lbl);
        quality_labels.borrow_mut().insert(fs.template_id, q_lbl);
        hbox.append(&vb);

        if let Some(badge) = crate::veilzonsubs::source_badge(fs) {
            let new_lbl = gtk::Label::new(Some(badge));
            new_lbl.add_css_class("new-pill");
            new_lbl.set_xalign(0.5);
            hbox.append(&new_lbl);
        } else if fs.rating > 0.0 {
            let stars = format!("★ {:.1}", fs.rating);
            let pts_lbl = gtk::Label::new(Some(&stars));
            pts_lbl.add_css_class("accent");
            pts_lbl.set_xalign(0.5);
            hbox.append(&pts_lbl);
        }

        if !fs.approved_only {
            let warn_lbl = gtk::Label::new(Some("eski"));
            warn_lbl.add_css_class("dim-label");
            warn_lbl.set_xalign(0.5);
            hbox.append(&warn_lbl);
        }

        row.set_child(Some(&hbox));
        if crate::veilzonsubs::is_client_source(fs) {
            row.set_tooltip_text(Some(crate::veilzonsubs::CLIENT_SOURCE_HINT));
        }

        let fs_clone = fs.clone();
        let on_sel = on_select.clone();
        let dlg = dialog.clone();
        // Tik durumu tıklama anında okunur (aşağıda tanımlanır; Rc paylaşılır).
        let remember = remember.clone();
        row.connect_clicked(move |_| {
            on_sel(fs_clone.clone(), remember.get());
            dlg.close();
        });

        list.append(&row);
    }

    scrolled.set_child(Some(&list));
    vbox.append(&scrolled);

    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let remember_check =
        gtk::CheckButton::with_label("Diğer bölümler için de bu çeviriyi otomatik aç");
    remember_check.set_hexpand(true);
    {
        let remember_c = remember.clone();
        remember_check.connect_toggled(move |b| remember_c.set(b.is_active()));
    }
    bottom.append(&remember_check);

    let close_btn = gtk::Button::with_label("İptal");
    close_btn.set_halign(gtk::Align::End);
    let dlg2 = dialog.clone();
    close_btn.connect_clicked(move |_| dlg2.close());
    bottom.append(&close_btn);
    vbox.append(&bottom);

    dialog.set_child(Some(&vbox));
    if let Some(rx) = quality_rx {
        let labels = quality_labels.clone();
        let dlg = dialog.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
            while let Ok((id, q)) = rx.try_recv() {
                if let Some(lbl) = labels.borrow().get(&id) {
                    lbl.set_text(&format!("Kalite: {q}"));
                    lbl.remove_css_class("dim-label");
                }
            }
            if dlg.is_visible() {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
    }
    dialog.present();
}
