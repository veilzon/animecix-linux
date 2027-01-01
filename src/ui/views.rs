use crate::api::{marathon_summary, Client, HistoryEntry, Settings, Title};
use crate::ui::episodes_view;
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub struct MarathonView;

impl MarathonView {
    pub fn build(
        client: std::sync::Arc<Client>,
        on_item_click: impl Fn(Title) + 'static,
        on_toggle_completed: impl Fn(u64, bool) + 'static,
        on_remove_item: impl Fn(u64) + 'static,
        on_clear_all: impl Fn() + 'static,
        on_reorder: impl Fn(u64, usize) + 'static,
        cover_loader: impl Fn(Option<&str>, &gtk::Picture, i32, i32) + 'static,
    ) -> gtk::Box {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.set_margin_top(12);
        root.set_margin_bottom(12);
        root.set_margin_start(16);
        root.set_margin_end(16);

        let marathon_items = client.get_marathon();
        if marathon_items.is_empty() {
            let sp = crate::ui::components::create_status_page(
                "İzleme Maratonunuz Boş 🏃‍♂️",
                "Gelecekte izleyeceğiniz anime, dizi ve filmleri detay sayfasındaki maraton butonuna (🏁) tıklayarak ekleyebilirsiniz.",
                "media-playlist-repeat-symbolic",
            );
            root.append(&sp);
            return root;
        }

        let total_count = marathon_items.len();

        let summary_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
        summary_card.add_css_class("marathon-summary-card");

        let top_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let header_lbl = gtk::Label::new(Some("🏃‍♂️ İzleme Maratonu İlerlemesi"));
        header_lbl.add_css_class("title-2");
        header_lbl.set_xalign(0.0);
        header_lbl.set_hexpand(true);

        let clear_btn = gtk::Button::with_label("Tümünü Temizle");
        clear_btn.add_css_class("destructive-action");
        clear_btn.add_css_class("pill");
        let on_clear_all_rc = Rc::new(on_clear_all);
        let on_clear_c = on_clear_all_rc.clone();
        clear_btn.connect_clicked(move |_| on_clear_c());

        top_row.append(&header_lbl);
        top_row.append(&clear_btn);

        let stats_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let stats_lbl = gtk::Label::new(Some(&format!("… / {} Anime Tamamlandı", total_count)));
        stats_lbl.add_css_class("title-4");
        stats_lbl.add_css_class("dim-label");
        stats_lbl.set_xalign(0.0);
        stats_lbl.set_hexpand(true);

        let percent_pill = gtk::Label::new(Some("%…"));
        percent_pill.add_css_class("marathon-percent-pill");

        stats_row.append(&stats_lbl);
        stats_row.append(&percent_pill);

        let pbar = gtk::ProgressBar::new();
        pbar.add_css_class("episode-progress");
        pbar.set_fraction(0.0);

        summary_card.append(&top_row);
        summary_card.append(&stats_row);
        summary_card.append(&pbar);

        root.append(&summary_card);

        let summary_titles: Vec<Title> = marathon_items.iter().map(|m| m.title.clone()).collect();
        let client_s = client.clone();
        let (stx, srx) = std::sync::mpsc::channel::<(usize, u32)>();
        std::thread::spawn(move || {
            let fracs: Vec<f64> = summary_titles
                .iter()
                .map(|t| client_s.title_progress_frac(t))
                .collect();
            let _ = stx.send(marathon_summary(&fracs));
        });
        glib::idle_add_local(move || match srx.try_recv() {
            Ok((done, percent)) => {
                stats_lbl.set_text(&format!("{} / {} Anime Tamamlandı", done, total_count));
                percent_pill.set_text(&format!("%{}", percent));
                pbar.set_fraction((percent as f64 / 100.0).clamp(0.0, 1.0));
                glib::ControlFlow::Break
            }
            Err(_) => glib::ControlFlow::Continue,
        });

        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 8);

        let on_item_click_rc = Rc::new(on_item_click);
        let on_toggle_rc = Rc::new(on_toggle_completed);
        let on_remove_rc = Rc::new(on_remove_item);
        let on_reorder_rc = Rc::new(on_reorder);
        let cover_loader_rc = Rc::new(cover_loader);

        for (idx, item) in marathon_items.iter().enumerate() {
            let card_box = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            card_box.add_css_class("marathon-item-card");

            let num = gtk::Label::new(Some(&format!("{}", idx + 1)));
            num.add_css_class("marathon-index");
            num.set_xalign(0.5);
            num.set_yalign(0.5);
            num.set_valign(gtk::Align::Center);
            card_box.append(&num);

            let drag = gtk::DragSource::new();
            drag.set_actions(gtk::gdk::DragAction::MOVE);
            let card_for_icon = card_box.clone();
            let src_id = item.title.id;
            drag.connect_prepare(move |drag, _, _| {
                let alloc = card_for_icon.allocation();
                let paintable = gtk::WidgetPaintable::new(Some(&card_for_icon));
                drag.set_icon(Some(&paintable), alloc.width() / 2, alloc.height() / 2);
                Some(gtk::gdk::ContentProvider::for_value(&glib::Value::from(
                    src_id.to_string(),
                )))
            });
            let card_dim = card_box.clone();
            drag.connect_drag_begin(move |_, _| {
                card_dim.set_opacity(0.35);
            });
            let card_restore = card_box.clone();
            drag.connect_drag_end(move |_, _, _| {
                card_restore.set_opacity(1.0);
            });
            card_box.add_controller(drag);

            let drop = gtk::DropTarget::new(glib::Type::STRING, gtk::gdk::DragAction::MOVE);
            let self_id = item.title.id;
            let on_r = on_reorder_rc.clone();
            drop.connect_drop(move |_, value, _, _| {
                if let Ok(s) = value.get::<String>() {
                    if let Ok(src_id) = s.parse::<u64>() {
                        if src_id != self_id {
                            on_r(src_id, idx);
                        }
                    }
                }
                true
            });
            card_box.add_controller(drop);

            let chk = gtk::CheckButton::new();
            chk.set_active(item.completed);
            chk.set_valign(gtk::Align::Center);
            chk.set_tooltip_text(Some(if item.completed {
                "Tamamlandı olarak işaretli"
            } else {
                "Tamamlandı olarak işaretle"
            }));
            let tid = item.title.id;
            let on_t_c = on_toggle_rc.clone();
            let chk_guard = Rc::new(std::cell::Cell::new(false));
            let chk_guard_c = chk_guard.clone();
            chk.connect_toggled(move |c| {
                if chk_guard_c.get() {
                    return;
                }
                on_t_c(tid, c.is_active());
            });

            let pic = gtk::Picture::new();
            pic.set_width_request(48);
            pic.set_height_request(72);
            pic.set_hexpand(false);
            pic.set_vexpand(false);
            pic.set_can_shrink(true);
            pic.set_content_fit(gtk::ContentFit::Cover);
            pic.set_css_classes(&["cover", "cover-thumb"]);
            pic.set_valign(gtk::Align::Center);
            cover_loader_rc(item.title.poster.as_deref(), &pic, 48, 72);

            let info_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
            info_box.set_valign(gtk::Align::Center);
            info_box.set_hexpand(true);
            let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let name_lbl = gtk::Label::new(Some(&item.title.name));
            name_lbl.add_css_class("title-3");
            name_lbl.set_xalign(0.0);
            name_lbl.set_wrap(false);
            name_lbl.set_single_line_mode(true);
            name_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            if item.completed {
                name_lbl.add_css_class("dim-label");
            }
            let status_badge = gtk::Label::new(Some(if item.completed {
                "🏁 Tamamlandı"
            } else {
                "⏳ Devam Ediyor"
            }));
            status_badge.add_css_class(if item.completed {
                "status-badge-completed"
            } else {
                "status-badge-progress"
            });
            title_row.append(&name_lbl);
            title_row.append(&status_badge);
            info_box.append(&title_row);
            episodes_view::append_title_submeta(&info_box, &item.title);

            let prog = gtk::ProgressBar::new();
            prog.add_css_class("episode-progress");
            prog.set_margin_top(4);
            prog.set_valign(gtk::Align::Center);
            info_box.append(&prog);
            let client_c = client.clone();
            let t_c = item.title.clone();
            let (tx, rx) = std::sync::mpsc::channel::<f64>();
            std::thread::spawn(move || {
                let _ = tx.send(client_c.title_progress_frac(&t_c));
            });
            let chk_u = chk.clone();
            let badge_u = status_badge.clone();
            let name_u = name_lbl.clone();
            let guard_u = chk_guard.clone();
            glib::idle_add_local(move || match rx.try_recv() {
                Ok(frac) => {
                    prog.set_fraction(frac);
                    let done = frac >= 0.999;
                    guard_u.set(true);
                    chk_u.set_active(done);
                    guard_u.set(false);
                    chk_u.set_tooltip_text(Some(if done {
                        "Tamamlandı olarak işaretli"
                    } else {
                        "Tamamlandı olarak işaretle"
                    }));
                    badge_u.set_text(if done {
                        "🏁 Tamamlandı"
                    } else {
                        "⏳ Devam Ediyor"
                    });
                    badge_u.remove_css_class("status-badge-completed");
                    badge_u.remove_css_class("status-badge-progress");
                    badge_u.add_css_class(if done {
                        "status-badge-completed"
                    } else {
                        "status-badge-progress"
                    });
                    if done {
                        name_u.add_css_class("dim-label");
                    } else {
                        name_u.remove_css_class("dim-label");
                    }
                    glib::ControlFlow::Break
                }
                Err(_) => glib::ControlFlow::Continue,
            });

            let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            actions.set_valign(gtk::Align::Center);
            let play_btn = gtk::Button::with_label("▶ İzle");
            play_btn.add_css_class("suggested-action");
            play_btn.add_css_class("pill");
            let on_ic = on_item_click_rc.clone();
            let t_clone = item.title.clone();
            play_btn.connect_clicked(move |_| on_ic(t_clone.clone()));
            let del_btn = gtk::Button::from_icon_name("user-trash-symbolic");
            del_btn.add_css_class("flat");
            del_btn.add_css_class("circular");
            del_btn.add_css_class("destructive-action");
            del_btn.set_tooltip_text(Some("Maratondan Kaldır"));
            let on_rem = on_remove_rc.clone();
            del_btn.connect_clicked(move |_| on_rem(tid));
            actions.append(&play_btn);
            actions.append(&del_btn);

            card_box.append(&chk);
            card_box.append(&pic);
            card_box.append(&info_box);
            card_box.append(&actions);
            list_box.append(&card_box);
        }

        root.append(&list_box);
        root
    }
}

/// Geçmiş kaydı için göreli zaman etiketi (saf).
/// `ts` ve `now_sec` epoch saniyesidir; 0 veya gelecek zaman boş döner.
fn relative_time_label(ts: u64, now_sec: u64) -> String {
    if ts == 0 || ts > now_sec {
        return String::new();
    }
    let diff = now_sec - ts;
    if diff < 60 {
        "Az önce".to_string()
    } else if diff < 3_600 {
        format!("{} dk önce", diff / 60)
    } else if diff < 86_400 {
        format!("{} saat önce", diff / 3_600)
    } else if diff < 86_400 * 30 {
        format!("{} gün önce", diff / 86_400)
    } else if diff < 86_400 * 365 {
        format!("{} ay önce", diff / (86_400 * 30))
    } else {
        format!("{} yıl önce", diff / (86_400 * 365))
    }
}

pub struct HistoryView;

impl HistoryView {
    pub fn build(
        _client: &Client,
        history: &[HistoryEntry],
        on_delete_selected: impl Fn(Vec<u64>) + 'static,
        on_clear_all: impl Fn() + 'static,
        on_item_click: impl Fn(HistoryEntry) + 'static,
        cover_loader: impl Fn(Option<&str>, &gtk::Picture, i32, i32) + 'static,
    ) -> gtk::Box {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.set_margin_top(8);
        root.set_margin_bottom(8);
        root.set_margin_start(12);
        root.set_margin_end(12);

        if history.is_empty() {
            let sp = crate::ui::components::create_status_page(
                "İzleme Geçmişi Boş",
                "Henüz bir bölüm veya film izlemediniz.",
                "document-open-recent-symbolic",
            );
            root.append(&sp);
            return root;
        }

        let action_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        action_bar.set_margin_bottom(6);

        let select_all_chk = gtk::CheckButton::with_label("Tümünü Seç");
        select_all_chk.set_valign(gtk::Align::Center);

        let delete_sel_btn = gtk::Button::with_label("Seçilenleri Sil (0)");
        delete_sel_btn.add_css_class("destructive-action");
        delete_sel_btn.add_css_class("pill");
        delete_sel_btn.set_sensitive(false);
        delete_sel_btn.set_valign(gtk::Align::Center);

        let clear_all_btn = gtk::Button::with_label("Tümünü Temizle");
        clear_all_btn.add_css_class("flat");
        clear_all_btn.add_css_class("pill");
        clear_all_btn.set_valign(gtk::Align::Center);

        action_bar.append(&select_all_chk);
        action_bar.append(&delete_sel_btn);

        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        action_bar.append(&spacer);
        action_bar.append(&clear_all_btn);

        root.append(&action_bar);

        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 5);
        list_box.set_vexpand(false);

        let selected_ids = Rc::new(RefCell::new(Vec::<u64>::new()));
        let check_buttons = Rc::new(RefCell::new(Vec::<(u64, gtk::CheckButton)>::new()));
        let on_item_click_rc = Rc::new(on_item_click);

        let update_delete_btn = {
            let selected_ids = selected_ids.clone();
            let delete_sel_btn = delete_sel_btn.clone();
            move || {
                let count = selected_ids.borrow().len();
                delete_sel_btn.set_label(&format!("Seçilenleri Sil ({count})"));
                delete_sel_btn.set_sensitive(count > 0);
            }
        };

        let now_sec = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        for h in history {
            let row_box = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            row_box.add_css_class("history-item-card");
            row_box.set_vexpand(false);
            row_box.set_height_request(84);

            let chk = gtk::CheckButton::new();
            chk.set_valign(gtk::Align::Center);

            let tid = h.title.id;
            let sel_clone = selected_ids.clone();
            let upd_clone = update_delete_btn.clone();
            chk.connect_toggled(move |b| {
                let mut ids = sel_clone.borrow_mut();
                if b.is_active() {
                    if !ids.contains(&tid) {
                        ids.push(tid);
                    }
                } else {
                    ids.retain(|&id| id != tid);
                }
                drop(ids);
                upd_clone();
            });
            check_buttons.borrow_mut().push((tid, chk.clone()));

            let pic = crate::covers::new_sized_picture(48, 72);
            pic.set_valign(gtk::Align::Center);
            cover_loader(h.title.poster.as_deref(), &pic, 48, 72);

            let text_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
            text_box.set_vexpand(true);
            text_box.set_valign(gtk::Align::Center);
            text_box.set_hexpand(true);

            let name = gtk::Label::new(Some(&h.title.name));
            name.set_xalign(0.0);
            name.set_wrap(false);
            name.set_single_line_mode(true);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.add_css_class("title-3");

            let sub_text = crate::ui::components::episode_label_spaced_for(
                h.title.title_type.as_deref(),
                h.episode.season,
                h.episode.episode,
                &h.episode.name,
            );
            let sub = gtk::Label::new(Some(&sub_text));
            sub.set_xalign(0.0);
            sub.set_wrap(false);
            sub.set_single_line_mode(true);
            sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
            sub.add_css_class("dim-label");

            text_box.append(&name);
            text_box.append(&sub);
            episodes_view::append_title_submeta(&text_box, &h.title);

            let click_btn = gtk::Button::with_label("▶ İzle");
            click_btn.add_css_class("suggested-action");
            click_btn.add_css_class("pill");
            click_btn.set_valign(gtk::Align::Center);

            let h_clone = h.clone();
            let on_ic = on_item_click_rc.clone();
            click_btn.connect_clicked(move |_| {
                on_ic(h_clone.clone());
            });

            row_box.append(&chk);
            row_box.append(&pic);
            row_box.append(&text_box);

            let time_str = relative_time_label(h.ts, now_sec);
            if !time_str.is_empty() {
                let time = gtk::Label::new(Some(&time_str));
                time.add_css_class("dim-label");
                time.add_css_class("history-time");
                time.set_valign(gtk::Align::Center);
                time.set_xalign(1.0);
                time.set_margin_end(4);
                row_box.append(&time);
            }

            row_box.append(&click_btn);

            list_box.append(&row_box);
        }

        let check_buttons_clone = check_buttons.clone();
        select_all_chk.connect_toggled(move |b| {
            let active = b.is_active();
            for (_, chk) in check_buttons_clone.borrow().iter() {
                chk.set_active(active);
            }
        });

        let selected_ids_clone = selected_ids.clone();
        let on_del = Rc::new(on_delete_selected);
        delete_sel_btn.connect_clicked(move |_| {
            let ids = selected_ids_clone.borrow().clone();
            if !ids.is_empty() {
                on_del(ids);
            }
        });

        let on_ca = Rc::new(on_clear_all);
        clear_all_btn.connect_clicked(move |_| {
            on_ca();
        });

        root.append(&list_box);
        root
    }
}

fn socket_combo_labels(candidates: &[crate::discord_rpc::SocketCandidate]) -> Vec<String> {
    let mut labels = vec![
        "Otomatik (ilk canlı soket)".to_string(),
        "Elle girilen yol".to_string(),
    ];
    labels.extend(candidates.iter().map(|c| c.display_label()));
    labels
}

fn socket_combo_index(path: &str, candidates: &[crate::discord_rpc::SocketCandidate]) -> u32 {
    let path = path.trim();
    if path.is_empty() {
        return 0;
    }
    candidates
        .iter()
        .position(|c| c.path.to_string_lossy().as_ref() == path)
        .map(|i| (i + 2) as u32)
        .unwrap_or(1)
}

fn socket_status_text(path: &str, candidates: &[crate::discord_rpc::SocketCandidate]) -> String {
    let path = path.trim();
    if path.is_empty() {
        return match candidates.iter().find(|c| c.live) {
            Some(c) => format!("Otomatik: {} seçilecek", c.display_label()),
            None if candidates.is_empty() => {
                "Soket bulunamadı. Discord/Equibop açık mı?".to_string()
            }
            None => "Canlı soket yok; bulunan soketler bayat.".to_string(),
        };
    }
    match candidates
        .iter()
        .find(|c| c.path.to_string_lossy().as_ref() == path)
    {
        Some(c) if c.live => format!("Seçili: {}", c.display_label()),
        Some(c) => format!("Seçili: {} — soket dinlemiyor", c.display_label()),
        None => "Bu yol keşif listesinde yok; Test Et ile doğrula.".to_string(),
    }
}

fn refresh_socket_combo(combo: &adw::ComboRow, candidates: &[crate::discord_rpc::SocketCandidate]) {
    let labels = socket_combo_labels(candidates);
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    combo.set_model(Some(&gtk::StringList::new(&refs)));
}

fn build_sync_group() -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    group.set_title("Telefonla Eşitleme (QR)");
    let _ = crate::sync::ensure_daemon_running();
    match crate::sync::qr_info() {
        Ok((payload, host, pairing)) => {
            let row = adw::ActionRow::new();
            row.set_title("QR Kodu");
            row.set_subtitle(&format!(
                "Telefondan AnimeciX > Ayarlar > Cihaz Eşitleme bölümünden QR kodu okutun. Adres: {host}:{}",
                pairing.port
            ));
            group.add(&row);

            let area = gtk::DrawingArea::new();
            area.set_content_width(240);
            area.set_content_height(240);
            area.set_halign(gtk::Align::Center);
            area.set_margin_top(12);
            area.set_margin_bottom(12);
            let (size, modules) = crate::sync::qr_matrix(&payload).unwrap_or((0, Vec::new()));
            area.set_draw_func(move |_, cr, w, h| {
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.rectangle(0.0, 0.0, w as f64, h as f64);
                let _ = cr.fill();
                if size > 0 && !modules.is_empty() {
                    let quiet = 4usize;
                    let total = size + quiet * 2;
                    let side = w.min(h) as f64;
                    let module = (side / total as f64).floor().max(1.0);
                    let origin_x = (w as f64 - module * total as f64) / 2.0;
                    let origin_y = (h as f64 - module * total as f64) / 2.0;
                    cr.set_source_rgb(0.05, 0.05, 0.06);
                    for y in 0..size {
                        for x in 0..size {
                            if modules[y * size + x] {
                                cr.rectangle(
                                    origin_x + (x + quiet) as f64 * module,
                                    origin_y + (y + quiet) as f64 * module,
                                    module,
                                    module,
                                );
                            }
                        }
                    }
                    let _ = cr.fill();
                }
            });
            group.add(&area);

            let info = adw::ActionRow::new();
            info.set_title("Bağlantı Bilgisi");
            info.set_subtitle(&format!("{host} • Port {}", pairing.port));
            group.add(&info);

            let hint = gtk::Label::new(Some(
                "Telefon ve bilgisayar aynı Wi-Fi ağında olmalı. Eşitleme uygulamalar kapalıyken de arka planda sürer.",
            ));
            hint.set_wrap(true);
            hint.set_xalign(0.0);
            hint.add_css_class("dim-label");
            hint.set_margin_start(14);
            hint.set_margin_end(14);
            hint.set_margin_bottom(8);
            group.add(&hint);
        }
        Err(e) => {
            let row = adw::ActionRow::new();
            row.set_title("QR kodu oluşturulamadı");
            row.set_subtitle(&e);
            group.add(&row);
        }
    }
    group
}

pub struct SettingsView;

impl SettingsView {
    pub fn build(
        settings: &Settings,
        on_save: impl Fn(Settings) + 'static,
        on_export: impl Fn(std::path::PathBuf) + 'static,
        on_import: impl Fn(std::path::PathBuf) + 'static,
        on_restore_backup: impl Fn(std::path::PathBuf) + 'static,
        on_delete_backups: impl Fn() + 'static,
        on_wipe: impl Fn() + 'static,
        on_uninstall: impl Fn() + 'static,
        on_check: impl Fn() + 'static,
    ) -> gtk::Box {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.set_margin_top(12);
        root.set_margin_bottom(12);
        root.set_margin_start(16);
        root.set_margin_end(16);

        let settings_search = gtk::SearchEntry::new();
        settings_search.set_placeholder_text(Some("Ayarlarda ara…"));
        settings_search.set_hexpand(true);
        root.append(&settings_search);

        let ep_group = adw::PreferencesGroup::new();
        ep_group.set_title("Hızlı Bölüm Arama");

        let (search_toggle_row, search_toggle) = crate::ui::components::switch_row(
            "Aktif",
            "Bölüm ekranında klavye kısayolu ile hızlı bölüm arama çubuğunu aktif et",
            settings.quick_search_enabled,
        );

        let shortcut_row = adw::ComboRow::new();
        shortcut_row.set_title("Kısayol Tuşu");
        shortcut_row.set_subtitle("Bölüm sayfasında aramayı başlatacak klavye kısayolu");
        let ep_shortcuts = &["/", "Ctrl+F", "F3"];
        let ep_shortcut_model = gtk::StringList::new(ep_shortcuts);
        shortcut_row.set_model(Some(&ep_shortcut_model));
        let current_ep_sc = ep_shortcuts
            .iter()
            .position(|&s| s == settings.quick_search_shortcut)
            .unwrap_or(0);
        shortcut_row.set_selected(current_ep_sc as u32);
        shortcut_row.set_sensitive(settings.quick_search_enabled);

        ep_group.add(&search_toggle_row);
        ep_group.add(&shortcut_row);
        root.append(&ep_group);

        let search_group = adw::PreferencesGroup::new();
        search_group.set_title("Anime / Dizi Arama Kısayolu");

        let search_sc_row = adw::ComboRow::new();
        search_sc_row.set_title("Kısayol Tuşu");
        search_sc_row.set_subtitle("Ana ekranda arama çubuğunu açacak klavye kısayolu");
        let search_shortcuts = &["Ctrl+S", "F2", "/"];
        let search_sc_model = gtk::StringList::new(search_shortcuts);
        search_sc_row.set_model(Some(&search_sc_model));
        let current_sc = search_shortcuts
            .iter()
            .position(|&s| s == settings.search_shortcut)
            .unwrap_or(0);
        search_sc_row.set_selected(current_sc as u32);
        search_group.add(&search_sc_row);
        root.append(&search_group);

        let assistant_group = adw::PreferencesGroup::new();
        assistant_group.set_title("AI Asistanı");
        let (assistant_sw_row, assistant_sw) = crate::ui::components::switch_row(
            "Asistan",
            "Komut paletini etkinleştir (Ctrl+K)",
            settings.assistant_enabled,
        );
        assistant_group.add(&assistant_sw_row);
        let assistant_key_row = adw::ActionRow::new();
        assistant_key_row.set_title("OpenCode Go API Anahtarı");
        assistant_key_row.set_subtitle("Cihazda saklanır, günlüklere yazılmaz");
        let assistant_key_entry = gtk::PasswordEntry::new();
        assistant_key_entry.set_placeholder_text(Some("API anahtarı"));
        assistant_key_entry.set_text(&settings.assistant_api_key);
        assistant_key_entry.set_width_chars(22);
        assistant_key_row.add_suffix(&assistant_key_entry);
        assistant_group.add(&assistant_key_row);
        let assistant_sc_row = adw::ComboRow::new();
        assistant_sc_row.set_title("Komut Kısayolu");
        assistant_sc_row.set_subtitle("Ana ekranda komut paletini açacak klavye kısayolu");
        let assistant_sc_model = gtk::StringList::new(crate::assistant::SHORTCUTS);
        assistant_sc_row.set_model(Some(&assistant_sc_model));
        let current_asc = crate::assistant::SHORTCUTS
            .iter()
            .position(|&s| s == settings.assistant_shortcut)
            .unwrap_or(0);
        assistant_sc_row.set_selected(current_asc as u32);
        assistant_group.add(&assistant_sc_row);
        let assistant_test_row = adw::ActionRow::new();
        assistant_test_row.set_title("Bağlantı Testi");
        let assistant_test_btn = gtk::Button::with_label("Test et");
        assistant_test_btn.add_css_class("pill");
        let assistant_test_status = gtk::Label::new(None);
        assistant_test_status.add_css_class("dim-label");
        assistant_test_row.add_suffix(&assistant_test_status);
        assistant_test_row.add_suffix(&assistant_test_btn);
        assistant_group.add(&assistant_test_row);
        root.append(&assistant_group);

        {
            let key_entry = assistant_key_entry.clone();
            let status = assistant_test_status.clone();
            assistant_test_btn.connect_clicked(move |_| {
                let key = key_entry.text().to_string();
                if key.trim().is_empty() {
                    status.set_text("API anahtarı gerekli");
                    return;
                }
                status.set_text("Test ediliyor…");
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(crate::assistant::test_connection(&key));
                });
                let status_c = status.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(40), move || {
                    match rx.try_recv() {
                        Ok(Ok(msg)) => {
                            status_c.set_text(&msg);
                            glib::ControlFlow::Break
                        }
                        Ok(Err(e)) => {
                            status_c.set_text(&e);
                            glib::ControlFlow::Break
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            status_c.set_text("İstek başarısız");
                            glib::ControlFlow::Break
                        }
                    }
                });
            });
        }

        let view_group = adw::PreferencesGroup::new();
        view_group.set_title("Görünüm");

        let scale_row = adw::ActionRow::new();
        scale_row.set_title("Arayüz Ölçeği (%)");
        scale_row.set_subtitle("100 ile 125 arasında, anında uygulanır");
        let scale_adj = gtk::Adjustment::new(
            (settings.ui_scale.clamp(1.0, 1.25) * 100.0) as f64,
            100.0,
            125.0,
            1.0,
            5.0,
            0.0,
        );
        let scale_spin = gtk::SpinButton::new(Some(&scale_adj), 1.0, 0);
        scale_spin.set_numeric(true);
        scale_spin.set_value((settings.ui_scale.clamp(1.0, 1.25) * 100.0) as f64);
        scale_row.add_suffix(&scale_spin);
        view_group.add(&scale_row);

        let news_font_row = adw::ComboRow::new();
        news_font_row.set_title("Haber Yazı Boyutu");
        news_font_row.set_subtitle("Haber okuma ekranındaki gövde metni");
        let news_font_names: Vec<&str> = crate::api::NEWS_FONT_OPTIONS
            .iter()
            .map(|(_, n)| *n)
            .collect();
        let news_font_model = gtk::StringList::new(&news_font_names);
        news_font_row.set_model(Some(&news_font_model));
        let current_news_font = crate::api::NEWS_FONT_OPTIONS
            .iter()
            .position(|(id, _)| *id == settings.news_font_size)
            .unwrap_or(1);
        news_font_row.set_selected(current_news_font as u32);
        view_group.add(&news_font_row);

        let theme_row = adw::ComboRow::new();
        theme_row.set_title("Tema");
        theme_row
            .set_subtitle("Koyu renklerde gradyan veya animasyonlu arka plan, anında uygulanır");
        let theme_names: Vec<&str> = crate::theme::THEMES.iter().map(|(_, n)| *n).collect();
        let theme_model = gtk::StringList::new(&theme_names);
        theme_row.set_model(Some(&theme_model));
        let current_theme = crate::theme::THEMES
            .iter()
            .position(|(id, _)| *id == settings.theme)
            .unwrap_or(0) as u32;
        theme_row.set_selected(current_theme);
        view_group.add(&theme_row);

        let (theme_anim_row, theme_anim_sw) = crate::ui::components::switch_row(
            "Animasyonlu Tema Arka Planı",
            "Animasyonlu temalarda renkler yavaşça süzülür; kapalıysa sabit kalır",
            settings.theme_animation,
        );
        view_group.add(&theme_anim_row);

        let (hero_row, hero_sw) = crate::ui::components::switch_row(
            "Ana Sayfa Hero",
            "Büyük öne çıkan alanı gizle; hızlı arama çubuğu kalır",
            settings.show_home_hero,
        );
        view_group.add(&hero_row);

        let (focus_row, focus_sw) = crate::ui::components::switch_row(
            "Klavye Odak Halkası",
            "Klavye ile gezinirken odaklanan düğmenin etrafında halka gösterir",
            settings.keyboard_focus_ring,
        );
        view_group.add(&focus_row);
        root.append(&view_group);

        let common_group = adw::PreferencesGroup::new();
        common_group.set_title("Ortak Oynatıcı Ayarları");

        let (fs_row, fs_sw) = crate::ui::components::switch_row(
            "Oynatıcı Otomatik Tam Ekran",
            "Video başladığında oynatıcıyı otomatik tam ekran modunda açar",
            settings.auto_fullscreen,
        );
        common_group.add(&fs_row);

        let (embed_row, embed_sw) = crate::ui::components::switch_row(
            "Gömülü Oynatıcı",
            "Varsayılan: video uygulamanın içinde açılır. Kapatırsan normal mpv penceresi kullanılır.",
            settings.embedded_player,
        );
        common_group.add(&embed_row);

        let (play_q_row, play_q_sw) = crate::ui::components::switch_row(
            "Oynatırken Kalite Sor",
            "Bölüm açılırken kalite seçilsin (kapalıysa en iyi açılır)",
            settings.play_ask_quality,
        );
        common_group.add(&play_q_row);

        let (vvc_row, vvc_sw) = crate::ui::components::switch_row(
            "VeilzonSubs bölümlerini VVC desteğiyle oynat",
            "VeilzonSubs bölümlerini modern video kodeği olan VVC desteği ile oynatır. Bölüm boyutları normale göre yaklaşık yarı yarıya düşürülmüştür.",
            settings.veilzonsubs_vvc,
        );
        common_group.add(&vvc_row);

        let (auto_next_row, auto_next_sw) = crate::ui::components::switch_row(
            "Otomatik Sonraki Bölüm",
            "Bölüm bitince sıradakini kendiliğinden açar (kapalıysa n/p ile geçilir)",
            settings.auto_next,
        );
        common_group.add(&auto_next_row);

        let (outro_skip_row, outro_skip_sw) = crate::ui::components::switch_row(
            "Outro'yu Otomatik Atla",
            "Outro başlayınca sonunu beklemeden sonraki bölüme geçer.",
            settings.auto_skip_outro,
        );
        outro_skip_row.set_sensitive(settings.auto_next);
        common_group.add(&outro_skip_row);
        {
            let row_c = outro_skip_row.clone();
            auto_next_sw.connect_active_notify(move |sw| row_c.set_sensitive(sw.is_active()));
        }
        root.append(&common_group);

        let embedded_group = adw::PreferencesGroup::new();
        embedded_group.set_title("Gömülü Oynatıcı");

        let (embed_skip_row, embed_skip_sw) = crate::ui::components::switch_row(
            "İntro/Outro Atla Düğmesi",
            "Sağ alttaki atla düğmesini gösterir; S/E tuşları her zaman çalışır.",
            settings.embedded_skip_button,
        );
        embedded_group.add(&embed_skip_row);

        let (embed_song_row, embed_song_sw) = crate::ui::components::switch_row(
            "Şarkı Kartı",
            "Sol alttaki şarkı kartını gösterir.",
            settings.embedded_song_card,
        );
        embedded_group.add(&embed_song_row);

        let (embed_music_row, embed_music_sw) = crate::ui::components::switch_row(
            "Şarkıda 'Shift+M' İpucu",
            "Gömülü oynatıcıdaki şarkı kartında tarayıcı ipucunu gösterir.",
            settings.embedded_music_hint,
        );
        embedded_group.add(&embed_music_row);
        root.append(&embedded_group);

        let mpv_group = adw::PreferencesGroup::new();
        mpv_group.set_title("Normal MPV Oynatıcı");
        let (intro_hint_row, intro_hint_sw) = crate::ui::components::switch_row(
            "İntro/Outro Bildirimleri",
            "Harici mpv'de intro/outro başlayınca bilgi gösterir ('s'/'e' tuşları hep çalışır).",
            settings.show_intro_hint,
        );
        mpv_group.add(&intro_hint_row);

        let (music_hint_row, music_hint_sw) = crate::ui::components::switch_row(
            "Şarkıda 'Shift+M' İpucu",
            "Harici mpv'nin şarkı satırında tarayıcı ipucunu gösterir.",
            settings.show_music_hint,
        );
        mpv_group.add(&music_hint_row);
        root.append(&mpv_group);

        let cache_group = adw::PreferencesGroup::new();
        cache_group.set_title("Önbellek (Ortak)");

        let cache_fwd_row = adw::ActionRow::new();
        cache_fwd_row.set_title("İleri Önbellek (MB)");
        cache_fwd_row.set_subtitle(
            "Varsayılan 64 MB. Yüksek değer daha akıcı tampon sağlar, daha fazla RAM kullanır.",
        );
        let cache_fwd_adj = gtk::Adjustment::new(
            settings.mpv_cache_forward_mb.clamp(
                crate::api::MPV_CACHE_FORWARD_MIN_MB,
                crate::api::MPV_CACHE_FORWARD_MAX_MB,
            ) as f64,
            crate::api::MPV_CACHE_FORWARD_MIN_MB as f64,
            crate::api::MPV_CACHE_FORWARD_MAX_MB as f64,
            16.0,
            64.0,
            0.0,
        );
        let cache_fwd_spin = gtk::SpinButton::new(Some(&cache_fwd_adj), 16.0, 0);
        cache_fwd_spin.set_numeric(true);
        cache_fwd_spin.set_value(settings.mpv_cache_forward_mb.clamp(
            crate::api::MPV_CACHE_FORWARD_MIN_MB,
            crate::api::MPV_CACHE_FORWARD_MAX_MB,
        ) as f64);
        cache_fwd_row.add_suffix(&cache_fwd_spin);
        cache_group.add(&cache_fwd_row);

        let cache_back_row = adw::ActionRow::new();
        cache_back_row.set_title("Geri Önbellek (MB)");
        cache_back_row.set_subtitle(
            "Varsayılan 16 MB. Geri sarma tamponu; yüksek değer daha iyi geri sarma, daha fazla RAM.",
        );
        let cache_back_adj = gtk::Adjustment::new(
            settings.mpv_cache_back_mb.clamp(
                crate::api::MPV_CACHE_BACK_MIN_MB,
                crate::api::MPV_CACHE_BACK_MAX_MB,
            ) as f64,
            crate::api::MPV_CACHE_BACK_MIN_MB as f64,
            crate::api::MPV_CACHE_BACK_MAX_MB as f64,
            4.0,
            16.0,
            0.0,
        );
        let cache_back_spin = gtk::SpinButton::new(Some(&cache_back_adj), 4.0, 0);
        cache_back_spin.set_numeric(true);
        cache_back_spin.set_value(settings.mpv_cache_back_mb.clamp(
            crate::api::MPV_CACHE_BACK_MIN_MB,
            crate::api::MPV_CACHE_BACK_MAX_MB,
        ) as f64);
        cache_back_row.add_suffix(&cache_back_spin);
        cache_group.add(&cache_back_row);
        root.append(&cache_group);

        let discord_group = adw::PreferencesGroup::new();
        discord_group.set_title("Discord");
        let (discord_row, discord_sw) = crate::ui::components::switch_row(
            "Rich Presence",
            "Discord'da ne izlediğini gösterir (Discord açık değilse sessizce atlanır)",
            settings.discord_rpc_enabled,
        );
        discord_group.add(&discord_row);

        let saved_socket = settings.discord_rpc_socket.clone().unwrap_or_default();
        let socket_candidates = Rc::new(RefCell::new(crate::discord_rpc::discover_sockets()));
        let socket_combo_guard = Rc::new(std::cell::Cell::new(false));

        let discord_combo_row = adw::ComboRow::new();
        discord_combo_row.set_title("Bulunan RPC Soketleri");
        discord_combo_row.set_subtitle(
            "Sistemdeki discord-ipc soketleri; istemci adı ve canlı/bayat durumu ile listelenir.",
        );
        refresh_socket_combo(&discord_combo_row, &socket_candidates.borrow());
        discord_combo_row.set_selected(socket_combo_index(
            &saved_socket,
            &socket_candidates.borrow(),
        ));
        discord_combo_row.set_sensitive(settings.discord_rpc_enabled);
        discord_group.add(&discord_combo_row);

        let discord_refresh_row = adw::ActionRow::new();
        discord_refresh_row.set_title("Soket Listesini Güncelle");
        discord_refresh_row
            .set_subtitle("İstemciyi açtıktan veya kapattıktan sonra listeyi güncelle.");
        let discord_refresh_btn = gtk::Button::with_label("Yeniden Tara");
        discord_refresh_btn.add_css_class("flat");
        discord_refresh_btn.add_css_class("pill");
        discord_refresh_btn.set_valign(gtk::Align::Center);
        discord_refresh_btn.set_sensitive(settings.discord_rpc_enabled);
        discord_refresh_row.add_suffix(&discord_refresh_btn);
        discord_group.add(&discord_refresh_row);

        let discord_socket_row = adw::ActionRow::new();
        discord_socket_row.set_title("Elle Soket Yolu");
        discord_socket_row.set_subtitle(
            "Listede yoksa tam yolu yazıp Enter'a bas. Boş bırakırsan otomatik seçilir.",
        );
        let discord_socket_entry = gtk::Entry::new();
        discord_socket_entry.set_text(&saved_socket);
        discord_socket_entry.set_placeholder_text(Some("Otomatik"));
        discord_socket_entry.set_hexpand(true);
        discord_socket_entry.set_width_chars(28);
        discord_socket_entry.set_sensitive(settings.discord_rpc_enabled);
        discord_socket_row.add_suffix(&discord_socket_entry);
        discord_group.add(&discord_socket_row);

        let discord_status_row = adw::ActionRow::new();
        discord_status_row.set_title("RPC Bağlantı Durumu");
        discord_status_row.set_subtitle(&socket_status_text(
            &saved_socket,
            &socket_candidates.borrow(),
        ));
        let discord_test_btn = gtk::Button::with_label("Test Et");
        discord_test_btn.add_css_class("flat");
        discord_test_btn.add_css_class("pill");
        discord_test_btn.set_valign(gtk::Align::Center);
        discord_test_btn.set_sensitive(settings.discord_rpc_enabled);
        discord_status_row.add_suffix(&discord_test_btn);
        discord_group.add(&discord_status_row);
        root.append(&discord_group);

        let perf_group = adw::PreferencesGroup::new();
        perf_group.set_title("Performans");

        let (light_row, light_sw) = crate::ui::components::switch_row(
            "Hafif Mod (Düşük RAM)",
            "Arayüzü CPU ile çizer, bellek kullanımını ~%35 azaltır. Uygulamayı yeniden başlatınca geçerli olur.",
            settings.light_mode,
        );
        perf_group.add(&light_row);

        let patience_row = adw::ActionRow::new();
        patience_row.set_title("Kaynak Açılış Sabrı");
        patience_row.set_subtitle("Yavaş internet için artırın. Medya hiç açılmazsa ölü kaynakta bu kadar saniye (20-120) beklenir, sonra sıradakine geçilir.");
        let patience_adj = gtk::Adjustment::new(
            settings.source_patience_secs as f64,
            20.0,
            120.0,
            5.0,
            10.0,
            0.0,
        );
        let patience_spin = gtk::SpinButton::new(Some(&patience_adj), 1.0, 0);
        patience_spin.set_numeric(true);
        patience_spin.set_value(settings.source_patience_secs as f64);
        patience_row.add_suffix(&patience_spin);
        perf_group.add(&patience_row);
        root.append(&perf_group);

        // İndirilenler grubuna eklenecek satır (satır save_all'tan önce
        // yaratılmalı; gruba ekleme aşağıda dl_group bölümünde).
        let maxpar_row = adw::ActionRow::new();
        maxpar_row.set_title("Aynı Anda İndirilen Bölüm");
        maxpar_row.set_subtitle("Kaç bölüm eşzamanlı iner (1-32). Artırım yeni işlere uygulanır, devam edenler bölünmez.");
        let maxpar_adj = gtk::Adjustment::new(
            settings.max_parallel_downloads.clamp(1, 32) as f64,
            1.0,
            32.0,
            1.0,
            5.0,
            0.0,
        );
        let maxpar_spin = gtk::SpinButton::new(Some(&maxpar_adj), 1.0, 0);
        maxpar_spin.set_numeric(true);
        maxpar_spin.set_value(settings.max_parallel_downloads.clamp(1, 32) as f64);
        maxpar_row.add_suffix(&maxpar_spin);

        let img_group = adw::PreferencesGroup::new();
        img_group.set_title("Görüntü İyileştirme");
        let upscale_row = adw::ComboRow::new();
        upscale_row.set_title("Görüntü İyileştirme");
        upscale_row.set_subtitle("Düşük çözünürlüklü kaynağı yukarı ölçekler (1080p+ kaynaklarda sadece 'Keskinleştir' etkilidir)");
        let upscale_model = gtk::StringList::new(&[
            "Kapalı",
            "Keskinleştir",
            "Hafif",
            "Ultra",
            "Hafif + Keskinleştirme",
        ]);
        upscale_row.set_model(Some(&upscale_model));
        upscale_row.set_selected(match settings.upscale.as_str() {
            "hafif_keskin" => 4,
            "ultra" => 3,
            "hafif" => 2,
            "sharp" => 1,
            _ => 0,
        });
        img_group.add(&upscale_row);

        let cover_q_row = adw::ComboRow::new();
        cover_q_row.set_title("Kapak Kalitesi");
        cover_q_row.set_subtitle(
            "Liste ve film kapaklarının indirilen çözünürlüğü (değişim anında uygulanır)",
        );
        let cover_q_names: Vec<&str> = crate::api::COVER_QUALITIES
            .iter()
            .map(|(_, n)| *n)
            .collect();
        cover_q_row.set_model(Some(&gtk::StringList::new(&cover_q_names)));
        cover_q_row.set_selected(
            crate::api::COVER_QUALITIES
                .iter()
                .position(|(id, _)| *id == settings.cover_quality)
                .unwrap_or(1) as u32,
        );
        let upscale_desc = gtk::Label::new(Some(
            "Yalnızca kaynak çözünürlüğü ekrandan küçükse etki eder.\nHafif: DTD (iGPU dostu, hafif). Ultra: CNN (en kaliteli). Hafif + Keskinleştirme: DTD + keskinleştirme filtresi.",
        ));
        upscale_desc.set_wrap(true);
        upscale_desc.set_xalign(0.0);
        upscale_desc.set_margin_top(2);
        upscale_desc.set_margin_bottom(8);
        upscale_desc.set_margin_start(14);
        upscale_desc.set_selectable(false);
        upscale_desc.add_css_class("dim-label");
        img_group.add(&upscale_desc);

        let hwdec_row = adw::ComboRow::new();
        hwdec_row.set_title("Donanım Hızlandırma");
        hwdec_row.set_subtitle("Kapalı: CPU ile çözer, Anime4K ile en uyumlu. Otomatik: GPU decode kullanır; 4K/HEVC'de rahatlatır. Gömülü ve harici mpv için bir sonraki oynatmada geçerli.");
        let hwdec_model = gtk::StringList::new(&["Kapalı (yazılım)", "Otomatik (donanım)"]);
        hwdec_row.set_model(Some(&hwdec_model));
        hwdec_row.set_selected(if settings.hwdec == "auto" { 1 } else { 0 });
        img_group.add(&hwdec_row);

        let hwdec_desc = gtk::Label::new(Some(
            "Kasma olursa 'Kapalı', CPU yükü veya 4K'da takılma olursa 'Otomatik' seç. Otomatik'te siyah görüntü/takılma olursa Kapalı'ya dön.",
        ));
        hwdec_desc.set_wrap(true);
        hwdec_desc.set_xalign(0.0);
        hwdec_desc.set_margin_top(0);
        hwdec_desc.set_margin_bottom(8);
        hwdec_desc.set_margin_start(14);
        hwdec_desc.set_selectable(false);
        hwdec_desc.add_css_class("dim-label");
        img_group.add(&hwdec_desc);

        img_group.add(&cover_q_row);
        root.append(&img_group);

        let fansub_group = adw::PreferencesGroup::new();
        fansub_group.set_title("Çeviri (Fansub) Seçimi");
        let (ask_row, ask_sw) = crate::ui::components::switch_row(
            "Her bölümde sor",
            "Kapalıysa otomatik olarak en yüksek puanlı çeviri seçilir",
            settings.fansub_ask_each_time,
        );
        fansub_group.add(&ask_row);

        let auto_fs_cleared = std::rc::Rc::new(std::cell::Cell::new(false));
        let auto_fs_row = adw::ActionRow::new();
        auto_fs_row.set_title("Otomatik Çeviri");
        let auto_fs_subtitle = match settings.default_fansub_template {
            Some(_) if !settings.default_fansub_name.is_empty() => format!(
                "{} — diğer bölümlerde sorulmadan açılır",
                settings.default_fansub_name
            ),
            Some(id) => {
                format!("Kayıtlı çeviri (kimlik {id}) — diğer bölümlerde sorulmadan açılır")
            }
            None => "Henüz seçilmedi — çeviri seçerken alttaki kutuyu işaretleyin".into(),
        };
        auto_fs_row.set_subtitle(&auto_fs_subtitle);
        let auto_fs_clear_btn = gtk::Button::with_label("Kaldır");
        auto_fs_clear_btn.add_css_class("flat");
        auto_fs_clear_btn.add_css_class("pill");
        auto_fs_clear_btn.set_valign(gtk::Align::Center);
        auto_fs_clear_btn.set_sensitive(settings.default_fansub_template.is_some());
        auto_fs_row.add_suffix(&auto_fs_clear_btn);
        fansub_group.add(&auto_fs_row);
        let fansub_desc = gtk::Label::new(Some(
            "Bir bölüme tıkladığınızda mevcut çeviriler listelenir (örn. Kirigana, Wolwead). Puan yıldızı topluluk oylarına dayanır.",
        ));
        fansub_desc.set_wrap(true);
        fansub_desc.set_xalign(0.0);
        fansub_desc.set_margin_top(2);
        fansub_desc.set_margin_bottom(8);
        fansub_desc.set_margin_start(14);
        fansub_desc.set_selectable(false);
        fansub_desc.add_css_class("dim-label");
        fansub_group.add(&fansub_desc);
        root.append(&fansub_group);
        let update_group = adw::PreferencesGroup::new();
        update_group.set_title("Güncelleme");

        let on_save = Rc::new(on_save);

        let flatpak = crate::flatpak::is_flatpak();
        let update_supported = crate::update::self_update_supported();
        let update_desc = if flatpak {
            "Flatpak güncellemesini denetler; güncelleme varsa yetki isteyerek kurar"
        } else {
            match crate::update::install_kind() {
                crate::update::InstallKind::AppImage => {
                    "Başlatmada yeni sürümü kontrol eder ve AppImage'i kendisi günceller"
                }
                crate::update::InstallKind::Deb | crate::update::InstallKind::Rpm => {
                    "Başlatmada yeni sürümü kontrol eder; paketi indirip sistem paket yöneticisiyle kurar (yetki istenir)"
                }
                crate::update::InstallKind::Arch => {
                    "Başlatmada yeni sürümü kontrol eder; Arch paketini pacman deposundan günceller (yetki istenir)"
                }
                crate::update::InstallKind::Gentoo => {
                    "Başlatmada yeni sürümü kontrol eder; Gentoo'da güncelleme komutunu gösterir"
                }
                crate::update::InstallKind::Unknown => {
                    "Yalnızca AppImage, .deb, .rpm, Arch veya Gentoo kurulumlarında kullanılabilir"
                }
            }
        };
        let (auto_update_row, auto_update_sw) = crate::ui::components::switch_row(
            "Otomatik Güncelleme",
            update_desc,
            settings.auto_update,
        );
        auto_update_row.set_sensitive(update_supported);
        update_group.add(&auto_update_row);

        let (notify_row, notify_sw) = crate::ui::components::switch_row(
            "Güncel Sürüm Bildirimi",
            "Başlatmada güncel sürümdeyken bilgilendirme göster",
            settings.notify_uptodate,
        );
        notify_row.set_sensitive(update_supported);
        update_group.add(&notify_row);

        let check_btn = gtk::Button::with_label("Şimdi Güncelle");
        check_btn.add_css_class("flat");
        check_btn.add_css_class("pill");
        check_btn.set_margin_top(4);
        check_btn.set_sensitive(update_supported);
        let check_btn_c = check_btn.clone();
        let settings_for_suppress = settings.clone();
        let on_save_suppress = on_save.clone();
        check_btn.connect_clicked(move |_| {
            if let Some(win) = check_btn_c.root().and_downcast::<gtk::Window>() {
                let cur = settings_for_suppress.clone();
                let suppress = on_save_suppress.clone();
                crate::update::check_and_prompt(&win, true, move || {
                    let mut sup = cur.clone();
                    sup.notify_uptodate = false;
                    suppress(sup);
                });
            }
        });
        update_group.add(&check_btn);
        root.append(&update_group);

        let shortcut_row_c = shortcut_row.clone();
        search_toggle.connect_active_notify(move |r| {
            shortcut_row_c.set_sensitive(r.is_active());
        });

        // Yayın takibi: hafif arka plan takipçisinin GUI tarafı.
        let watch_group = adw::PreferencesGroup::new();
        watch_group.set_title("Yayın Takibi");

        let (watch_row, watch_sw) = crate::ui::components::switch_row(
            "Yeni Bölüm Bildirimi",
            "Takip ettiğin yapımların bölüm listesini denetler; yeni bölüm çıkınca bildirim gösterir",
            settings.calendar_watch,
        );
        watch_group.add(&watch_row);

        let interval_row = adw::ComboRow::new();
        interval_row.set_title("Kontrol Aralığı");
        interval_row.set_subtitle("Bölüm listeleri ne sıklıkla denetlensin");
        let watch_intervals = &["15 dakika", "30 dakika", "1 saat"];
        let watch_model = gtk::StringList::new(watch_intervals);
        interval_row.set_model(Some(&watch_model));
        interval_row.set_selected(match settings.calendar_watch_interval {
            30 => 1,
            60 => 2,
            _ => 0,
        });
        interval_row.set_sensitive(settings.calendar_watch);
        watch_group.add(&interval_row);

        let worker_ok = !flatpak && crate::desktop::follow_worker_available();
        let auto_subtitle = if flatpak {
            "Flatpak'ta otomatik başlatma portal desteği gerektirir"
        } else if !worker_ok {
            "Bu kurulumda arka plan takipçisi yok (paketi güncelleyin)"
        } else {
            "Hafif arka plan takipçisini oturum açılışında başlat"
        };
        let (auto_row, auto_sw) = crate::ui::components::switch_row(
            "Uygulama Kapalıyken Bildir",
            auto_subtitle,
            settings.calendar_watch_autostart,
        );
        auto_row.set_sensitive(worker_ok && settings.calendar_watch);
        watch_group.add(&auto_row);

        let follow_count = crate::follow_store::load_follows().items.len();
        let watch_status = adw::ActionRow::new();
        watch_status.set_title("Arka Plan Durumu");
        watch_status.set_subtitle(&watch_status_text());
        watch_group.add(&watch_status);
        {
            // Sayfa açıkken durum satırı canlı kalsın; satır yok edilince
            // weak referans düşer ve zamanlayıcı kendiliğinden biter.
            let weak = watch_status.downgrade();
            glib::timeout_add_seconds_local(2, move || {
                if let Some(row) = weak.upgrade() {
                    row.set_subtitle(&watch_status_text());
                    glib::ControlFlow::Continue
                } else {
                    glib::ControlFlow::Break
                }
            });
        }

        let list_row = adw::ActionRow::new();
        list_row.set_title("Takip Listesi");
        list_row.set_subtitle(&format!("{follow_count} yapım takipte"));
        watch_group.add(&list_row);

        let check_now = gtk::Button::with_label("Şimdi Kontrol Et");
        check_now.add_css_class("flat");
        check_now.add_css_class("pill");
        check_now.set_margin_top(4);
        check_now.set_sensitive(settings.calendar_watch);
        let on_check = Rc::new(on_check);
        let on_check_c = on_check.clone();
        check_now.connect_clicked(move |_| on_check_c());
        watch_group.add(&check_now);

        let s_base = settings.clone();

        let save_all = {
            let st_r = search_toggle.clone();
            let sc_r = shortcut_row.clone();
            let ssc_r = search_sc_row.clone();
            let asst_sw_r = assistant_sw.clone();
            let asst_key_r = assistant_key_entry.clone();
            let asst_sc_r = assistant_sc_row.clone();
            let scale_spin_c = scale_spin.clone();
            let nf_r = news_font_row.clone();
            let theme_r = theme_row.clone();
            let theme_anim_r = theme_anim_sw.clone();
            let hero_r = hero_sw.clone();
            let auto_fs_cleared_c = auto_fs_cleared.clone();
            let focus_r = focus_sw.clone();
            let fs_r = fs_sw.clone();
            let emb_r = embed_sw.clone();
            let esb_r = embed_skip_sw.clone();
            let esc_r = embed_song_sw.clone();
            let emh_r = embed_music_sw.clone();
            let ih_r = intro_hint_sw.clone();
            let mh_r = music_hint_sw.clone();
            let dr = discord_sw.clone();
            let ds = discord_socket_entry.clone();
            let pq_r = play_q_sw.clone();
            let vvc_r = vvc_sw.clone();
            let an_r = auto_next_sw.clone();
            let os_r = outro_skip_sw.clone();
            let au_r = auto_update_sw.clone();
            let notify_r = notify_sw.clone();
            let up_r = upscale_row.clone();
            let hw_r = hwdec_row.clone();
            let cq_r = cover_q_row.clone();
            let light_r = light_sw.clone();
            let patience_spin_c = patience_spin.clone();
            let maxpar_spin_c = maxpar_spin.clone();
            let cache_fwd_spin_c = cache_fwd_spin.clone();
            let cache_back_spin_c = cache_back_spin.clone();
            let ask_r = ask_sw.clone();
            let watch_r = watch_sw.clone();
            let wint_r = interval_row.clone();
            let auto_r = auto_sw.clone();
            let s = s_base.clone();
            let on_save = on_save.clone();
            Rc::new(move || {
                let mut updated = s.clone();
                updated.quick_search_enabled = st_r.is_active();
                updated.quick_search_shortcut = match sc_r.selected() {
                    1 => "Ctrl+F".into(),
                    2 => "F3".into(),
                    _ => "/".into(),
                };
                updated.search_shortcut = match ssc_r.selected() {
                    1 => "F2".into(),
                    2 => "/".into(),
                    _ => "Ctrl+S".into(),
                };
                updated.assistant_enabled = asst_sw_r.is_active();
                updated.assistant_api_key = asst_key_r.text().trim().to_string();
                updated.assistant_shortcut = match asst_sc_r.selected() {
                    1 => "Ctrl+Shift+K".into(),
                    2 => "F4".into(),
                    _ => "Ctrl+K".into(),
                };
                updated.ui_scale = (scale_spin_c.value() / 100.0).clamp(1.0, 1.25) as f32;
                updated.news_font_size = crate::api::NEWS_FONT_OPTIONS
                    .get(nf_r.selected() as usize)
                    .map(|(id, _)| id.to_string())
                    .unwrap_or_else(|| "normal".to_string());
                updated.theme = crate::theme::THEMES
                    .get(theme_r.selected() as usize)
                    .map(|(id, _)| id.to_string())
                    .unwrap_or_else(|| crate::theme::DEFAULT_THEME.to_string());
                updated.theme_animation = theme_anim_r.is_active();
                updated.show_home_hero = hero_r.is_active();
                if auto_fs_cleared_c.get() {
                    updated.default_fansub_template = None;
                    updated.default_fansub_name = String::new();
                }
                updated.keyboard_focus_ring = focus_r.is_active();
                updated.auto_fullscreen = fs_r.is_active();
                updated.embedded_player = emb_r.is_active();
                updated.embedded_skip_button = esb_r.is_active();
                updated.embedded_song_card = esc_r.is_active();
                updated.embedded_music_hint = emh_r.is_active();
                updated.show_intro_hint = ih_r.is_active();
                updated.show_music_hint = mh_r.is_active();
                updated.discord_rpc_enabled = dr.is_active();
                let discord_socket = ds.text().trim().to_string();
                updated.discord_rpc_socket = if discord_socket.is_empty() {
                    None
                } else {
                    Some(discord_socket)
                };
                updated.play_ask_quality = pq_r.is_active();
                updated.veilzonsubs_vvc = vvc_r.is_active();
                updated.auto_next = an_r.is_active();
                updated.auto_skip_outro = os_r.is_active();
                updated.auto_update = au_r.is_active();
                updated.notify_uptodate = notify_r.is_active();
                updated.upscale = match up_r.selected() {
                    1 => "sharp".into(),
                    2 => "hafif".into(),
                    3 => "ultra".into(),
                    4 => "hafif_keskin".into(),
                    _ => "off".into(),
                };
                updated.hwdec = if hw_r.selected() == 1 {
                    "auto".into()
                } else {
                    "off".into()
                };
                updated.cover_quality = crate::api::COVER_QUALITIES
                    .get(cq_r.selected() as usize)
                    .map(|(id, _)| id.to_string())
                    .unwrap_or_else(|| crate::api::DEFAULT_COVER_QUALITY.to_string());
                updated.light_mode = light_r.is_active();
                updated.source_patience_secs = patience_spin_c.value() as u64;
                updated.max_parallel_downloads =
                    (maxpar_spin_c.value().round() as u64).clamp(1, 32);
                updated.mpv_cache_forward_mb = (cache_fwd_spin_c.value().round() as u64).clamp(
                    crate::api::MPV_CACHE_FORWARD_MIN_MB,
                    crate::api::MPV_CACHE_FORWARD_MAX_MB,
                );
                updated.mpv_cache_back_mb = (cache_back_spin_c.value().round() as u64).clamp(
                    crate::api::MPV_CACHE_BACK_MIN_MB,
                    crate::api::MPV_CACHE_BACK_MAX_MB,
                );
                updated.fansub_ask_each_time = ask_r.is_active();
                updated.calendar_watch = watch_r.is_active();
                updated.calendar_watch_autostart = auto_r.is_active();
                updated.calendar_watch_interval = match wint_r.selected() {
                    1 => 30,
                    2 => 60,
                    _ => 15,
                };
                on_save(updated);
            })
        };

        let sa_ask = save_all.clone();
        ask_sw.connect_active_notify(move |_| sa_ask());

        let sa1 = save_all.clone();
        search_toggle.connect_active_notify(move |_| sa1());
        let sa2 = save_all.clone();
        shortcut_row.connect_selected_notify(move |_| sa2());
        let sa3 = save_all.clone();
        search_sc_row.connect_selected_notify(move |_| sa3());
        let sa_asst_sw = save_all.clone();
        assistant_sw.connect_active_notify(move |_| sa_asst_sw());
        let sa_asst_key = save_all.clone();
        assistant_key_entry.connect_changed(move |_| sa_asst_key());
        let sa_asst_sc = save_all.clone();
        assistant_sc_row.connect_selected_notify(move |_| sa_asst_sc());
        let sa_scale = save_all.clone();
        scale_spin.connect_value_changed(move |_| sa_scale());
        let sa_nf = save_all.clone();
        news_font_row.connect_selected_notify(move |_| sa_nf());
        let sa_theme = save_all.clone();
        theme_row.connect_selected_notify(move |_| sa_theme());
        let sa_theme_anim = save_all.clone();
        theme_anim_sw.connect_active_notify(move |_| sa_theme_anim());
        let sa_hero = save_all.clone();
        hero_sw.connect_active_notify(move |_| sa_hero());
        {
            let cleared_c = auto_fs_cleared.clone();
            let row_c = auto_fs_row.clone();
            let btn_c = auto_fs_clear_btn.clone();
            let sa_clear = save_all.clone();
            auto_fs_clear_btn.connect_clicked(move |_| {
                cleared_c.set(true);
                row_c.set_subtitle("Kaldırıldı — çeviri seçiminde yeniden sorulacak");
                btn_c.set_sensitive(false);
                sa_clear();
            });
        }
        let sa_focus = save_all.clone();
        focus_sw.connect_active_notify(move |_| sa_focus());
        let sa4 = save_all.clone();
        fs_sw.connect_active_notify(move |_| sa4());
        let sa_emb = save_all.clone();
        embed_sw.connect_active_notify(move |_| sa_emb());
        let sa_esb = save_all.clone();
        embed_skip_sw.connect_active_notify(move |_| sa_esb());
        let sa_esc = save_all.clone();
        embed_song_sw.connect_active_notify(move |_| sa_esc());
        let sa_emh = save_all.clone();
        embed_music_sw.connect_active_notify(move |_| sa_emh());
        let sa_watch = save_all.clone();
        let wint_sensitive = interval_row.clone();
        let auto_row_c = auto_row.clone();
        watch_sw.connect_active_notify(move |sw| {
            wint_sensitive.set_sensitive(sw.is_active());
            auto_row_c.set_sensitive(sw.is_active() && worker_ok);
            sa_watch();
        });
        let sa_wint = save_all.clone();
        interval_row.connect_selected_notify(move |_| sa_wint());
        let sa_auto = save_all.clone();
        auto_sw.connect_active_notify(move |_| sa_auto());
        let sa5a = save_all.clone();
        intro_hint_sw.connect_active_notify(move |_| sa5a());
        let sa5b = save_all.clone();
        music_hint_sw.connect_active_notify(move |_| sa5b());
        let sa_discord = save_all.clone();
        discord_sw.connect_active_notify(move |_| sa_discord());

        let combo_entry = discord_socket_entry.clone();
        let combo_candidates = socket_candidates.clone();
        let combo_guard = socket_combo_guard.clone();
        let combo_status = discord_status_row.clone();
        let combo_save = save_all.clone();
        discord_combo_row.connect_selected_notify(move |row| {
            if combo_guard.get() {
                return;
            }
            let selected = row.selected() as usize;
            if selected == 0 {
                combo_entry.set_text("");
                combo_status.set_subtitle(&socket_status_text("", &combo_candidates.borrow()));
                combo_save();
            } else if selected >= 2 {
                let path = combo_candidates
                    .borrow()
                    .get(selected - 2)
                    .map(|c| c.path.to_string_lossy().into_owned());
                if let Some(path) = path {
                    combo_entry.set_text(&path);
                    combo_status
                        .set_subtitle(&socket_status_text(&path, &combo_candidates.borrow()));
                    combo_save();
                }
            } else if selected == 1 {
                combo_entry.grab_focus();
            }
        });

        let entry_combo = discord_combo_row.clone();
        let entry_candidates = socket_candidates.clone();
        let entry_guard = socket_combo_guard.clone();
        let entry_status = discord_status_row.clone();
        let sa_discord_socket = save_all.clone();
        discord_socket_entry.connect_activate(move |entry| {
            let text = entry.text().trim().to_string();
            entry_guard.set(true);
            entry_combo.set_selected(socket_combo_index(&text, &entry_candidates.borrow()));
            entry_guard.set(false);
            entry_status.set_subtitle(&socket_status_text(&text, &entry_candidates.borrow()));
            sa_discord_socket();
        });

        let refresh_candidates = socket_candidates.clone();
        let refresh_combo = discord_combo_row.clone();
        let refresh_entry = discord_socket_entry.clone();
        let refresh_status = discord_status_row.clone();
        let refresh_guard = socket_combo_guard.clone();
        discord_refresh_btn.connect_clicked(move |_| {
            let found = crate::discord_rpc::discover_sockets();
            *refresh_candidates.borrow_mut() = found;
            let text = refresh_entry.text().trim().to_string();
            refresh_guard.set(true);
            refresh_socket_combo(&refresh_combo, &refresh_candidates.borrow());
            refresh_combo.set_selected(socket_combo_index(&text, &refresh_candidates.borrow()));
            refresh_guard.set(false);
            refresh_status.set_subtitle(&socket_status_text(&text, &refresh_candidates.borrow()));
        });

        let test_entry = discord_socket_entry.clone();
        let test_candidates = socket_candidates.clone();
        let test_status = discord_status_row.clone();
        discord_test_btn.connect_clicked(move |_| {
            let text = test_entry.text().trim().to_string();
            let path = if text.is_empty() {
                test_candidates
                    .borrow()
                    .iter()
                    .find(|c| c.live)
                    .map(|c| c.path.clone())
            } else {
                Some(std::path::PathBuf::from(&text))
            };
            let Some(path) = path else {
                test_status.set_subtitle(
                    "Test edilecek canlı soket yok. Önce istemciyi aç veya yolu gir.",
                );
                return;
            };
            let shown = path.to_string_lossy().into_owned();
            test_status.set_subtitle(&format!("Test ediliyor: {shown}"));
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(crate::discord_rpc::test_socket(&path));
            });
            let row = test_status.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                match rx.try_recv() {
                    Ok(Ok(user)) => {
                        let message = if user.is_empty() {
                            "Bağlantı başarılı (READY alındı)".to_string()
                        } else {
                            format!("Bağlantı başarılı — kullanıcı: {user}")
                        };
                        row.set_subtitle(&message);
                        glib::ControlFlow::Break
                    }
                    Ok(Err(err)) => {
                        row.set_subtitle(&format!("Bağlantı hatası: {err}"));
                        glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        row.set_subtitle("Bağlantı testi yanıt vermedi");
                        glib::ControlFlow::Break
                    }
                }
            });
        });

        let discord_socket_entry_c = discord_socket_entry.clone();
        let discord_combo_c = discord_combo_row.clone();
        let discord_refresh_row_c = discord_refresh_row.clone();
        let discord_refresh_btn_c = discord_refresh_btn.clone();
        let discord_test_btn_c = discord_test_btn.clone();
        discord_sw.connect_active_notify(move |sw| {
            let on = sw.is_active();
            discord_socket_entry_c.set_sensitive(on);
            discord_combo_c.set_sensitive(on);
            discord_refresh_row_c.set_sensitive(on);
            discord_refresh_btn_c.set_sensitive(on);
            discord_test_btn_c.set_sensitive(on);
        });
        let sa5c = save_all.clone();
        let sa5c_vvc = sa5c.clone();
        play_q_sw.connect_active_notify(move |_| sa5c());
        vvc_sw.connect_active_notify(move |_| sa5c_vvc());
        let sa5d = save_all.clone();
        auto_next_sw.connect_active_notify(move |_| sa5d());
        let sa5e = save_all.clone();
        outro_skip_sw.connect_active_notify(move |_| sa5e());
        let sa6 = save_all.clone();
        auto_update_sw.connect_active_notify(move |_| sa6());
        let sa7 = save_all.clone();
        notify_sw.connect_active_notify(move |_| sa7());
        let sa8 = save_all.clone();
        upscale_row.connect_selected_notify(move |_| sa8());
        let sa_hw = save_all.clone();
        hwdec_row.connect_selected_notify(move |_| sa_hw());
        let sa_cq = save_all.clone();
        cover_q_row.connect_selected_notify(move |_| sa_cq());
        let sa_mp = save_all.clone();
        maxpar_spin.connect_value_changed(move |_| sa_mp());
        let sa9 = save_all.clone();
        light_sw.connect_active_notify(move |_| sa9());
        let sa10 = save_all.clone();
        patience_spin.connect_value_changed(move |_| sa10());
        let sa_cache_fwd = save_all.clone();
        cache_fwd_spin.connect_value_changed(move |_| sa_cache_fwd());
        let sa_cache_back = save_all.clone();
        cache_back_spin.connect_value_changed(move |_| sa_cache_back());

        let dl_group = adw::PreferencesGroup::new();
        dl_group.set_title("İndirilenler");
        let dl_dir_row = adw::ActionRow::new();
        dl_dir_row.set_title("İndirme Klasörü");
        let initial_dl = s_base.download_dir.clone().unwrap_or_else(|| {
            crate::download::default_download_dir()
                .to_string_lossy()
                .into_owned()
        });
        dl_dir_row.set_subtitle(&initial_dl);
        let dl_pick = gtk::Button::with_label("Değiştir");
        dl_pick.add_css_class("flat");
        dl_pick.add_css_class("pill");
        dl_pick.set_valign(gtk::Align::Center);
        dl_dir_row.add_suffix(&dl_pick);
        dl_group.add(&dl_dir_row);
        dl_group.add(&maxpar_row);
        root.insert_child_after(&dl_group, Some(&cache_group));
        {
            let s_o = s_base.clone();
            let on_o = on_save.clone();
            let row_o = dl_dir_row.clone();
            dl_pick.connect_clicked(move |_| {
                let s_base_c = s_o.clone();
                let on_save_c = on_o.clone();
                let row_c = row_o.clone();
                let dlg = gtk::FileChooserNative::new(
                    Some("İndirme Klasörü Seç"),
                    None::<&gtk::Window>,
                    gtk::FileChooserAction::SelectFolder,
                    Some("_Seç"),
                    Some("_Vazgeç"),
                );
                dlg.set_modal(true);
                dlg.connect_response(move |d, r| {
                    if r == gtk::ResponseType::Accept {
                        if let Some(f) = d.file() {
                            if let Some(path) = f.path() {
                                let dir = path.to_string_lossy().into_owned();
                                let mut s = s_base_c.clone();
                                s.download_dir = Some(dir.clone());
                                row_c.set_subtitle(&dir);
                                on_save_c(s);
                            }
                        }
                    } else {
                        eprintln!("[DL] klasör seçilemedi: vazgeçildi");
                    }
                });
                dlg.show();
            });
        }

        root.append(&watch_group);
        root.append(&build_sync_group());

        let data_group = adw::PreferencesGroup::new();
        data_group.set_title("Veri Yönetimi");
        let system_managed = crate::native_package::system_package_managed();
        let on_export = Rc::new(on_export);
        let on_import = Rc::new(on_import);
        let on_restore_backup = Rc::new(on_restore_backup);
        let on_delete_backups = Rc::new(on_delete_backups);
        let on_wipe = Rc::new(on_wipe);
        let on_uninstall = Rc::new(on_uninstall);

        let export_row = adw::ActionRow::new();
        export_row.set_title("Verileri Dışa Aktar");
        export_row.set_subtitle(
            "Ayarlar, izleme verileri ve yayın takibi tek JSON dosyasına yedeklenir.",
        );
        let export_btn = gtk::Button::with_label("Dışa Aktar");
        export_btn.add_css_class("flat");
        export_btn.add_css_class("pill");
        export_btn.set_valign(gtk::Align::Center);
        export_row.add_suffix(&export_btn);
        data_group.add(&export_row);
        {
            let cb = on_export.clone();
            export_btn.connect_clicked(move |btn| {
                let parent = btn.root().and_downcast::<gtk::Window>();
                let dlg = gtk::FileChooserNative::new(
                    Some("Yedeği Kaydet"),
                    parent.as_ref(),
                    gtk::FileChooserAction::Save,
                    Some("_Kaydet"),
                    Some("_Vazgeç"),
                );
                dlg.set_modal(true);
                dlg.set_current_name(&crate::data_management::suggested_filename());
                let filter = gtk::FileFilter::new();
                filter.set_name(Some("AnimeciX yedeği (*.json)"));
                filter.add_pattern("*.json");
                dlg.add_filter(&filter);
                let cb = cb.clone();
                dlg.connect_response(move |d, r| {
                    if r == gtk::ResponseType::Accept {
                        if let Some(path) = d.file().and_then(|f| f.path()) {
                            cb(path);
                        }
                    }
                });
                dlg.show();
            });
        }

        let import_row = adw::ActionRow::new();
        import_row.set_title("Verileri İçe Aktar");
        import_row.set_subtitle("Daha önce alınmış bir AnimeciX yedeğini geri yükle.");
        let import_btn = gtk::Button::with_label("İçe Aktar");
        import_btn.add_css_class("flat");
        import_btn.add_css_class("pill");
        import_btn.set_valign(gtk::Align::Center);
        import_row.add_suffix(&import_btn);
        data_group.add(&import_row);
        {
            let cb = on_import.clone();
            import_btn.connect_clicked(move |btn| {
                let parent = btn.root().and_downcast::<gtk::Window>();
                let dlg = gtk::FileChooserNative::new(
                    Some("Yedek Dosyası Seç"),
                    parent.as_ref(),
                    gtk::FileChooserAction::Open,
                    Some("_Aç"),
                    Some("_Vazgeç"),
                );
                dlg.set_modal(true);
                let filter = gtk::FileFilter::new();
                filter.set_name(Some("AnimeciX yedeği (*.json)"));
                filter.add_pattern("*.json");
                dlg.add_filter(&filter);
                let cb = cb.clone();
                dlg.connect_response(move |d, r| {
                    if r == gtk::ResponseType::Accept {
                        if let Some(path) = d.file().and_then(|f| f.path()) {
                            cb(path);
                        }
                    }
                });
                dlg.show();
            });
        }

        let backups_title = adw::ActionRow::new();
        backups_title.set_title("Önceki Yedekler");
        backups_title.set_subtitle("İçe aktarma ve sıfırlama öncesi otomatik yedekler (son 5).");
        data_group.add(&backups_title);

        let backups =
            crate::data_management::list_auto_backups(&crate::data_management::DataPaths::system());
        if backups.is_empty() {
            let empty = adw::ActionRow::new();
            empty.set_title("Henüz otomatik yedek yok.");
            empty.set_subtitle(
                "Bir yedeği içe aktardığınızda veya verileri sıfırladığınızda burada görünür.",
            );
            data_group.add(&empty);
        } else {
            for info in backups {
                let row = adw::ActionRow::new();
                row.set_title(&backup_time_label(info.created_at));
                row.set_subtitle(&format!(
                    "{} • {}",
                    backup_kind_label(&info.kind),
                    crate::download::fmt_bytes(info.size)
                ));
                let restore_btn = gtk::Button::with_label("Geri Yükle");
                restore_btn.add_css_class("flat");
                restore_btn.add_css_class("pill");
                restore_btn.set_valign(gtk::Align::Center);
                let cb = on_restore_backup.clone();
                let path = info.path.clone();
                restore_btn.connect_clicked(move |_| cb(path.clone()));
                row.add_suffix(&restore_btn);
                data_group.add(&row);
            }
            let clear_backups = gtk::Button::with_label("Tüm Yedekleri Sil");
            clear_backups.add_css_class("flat");
            clear_backups.add_css_class("destructive-action");
            clear_backups.set_margin_top(4);
            let cb = on_delete_backups.clone();
            clear_backups.connect_clicked(move |btn| {
                let parent = btn.root().and_downcast::<gtk::Window>();
                let dialog = adw::MessageDialog::builder()
                    .heading("Yedekleri Sil")
                    .body("Tüm otomatik yedekler kalıcı olarak silinecek. Canlı veriler ve dışa aktardığınız dosyalar bundan etkilenmez.")
                    .close_response("cancel")
                    .default_response("cancel")
                    .build();
                if let Some(win) = parent.as_ref() {
                    dialog.set_transient_for(Some(win));
                }
                dialog.add_response("cancel", "İptal");
                dialog.add_response("delete", "Yedekleri Sil");
                dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
                let cb = cb.clone();
                dialog.connect_response(None, move |_, resp| {
                    if resp == "delete" {
                        cb();
                    }
                });
                dialog.present();
            });
            data_group.add(&clear_backups);
        }

        let uninstall_row = adw::ActionRow::new();
        uninstall_row.set_title("Uygulamayı Kaldır (Verileri Koru)");
        uninstall_row.set_subtitle(if flatpak {
            "Verileriniz korunur. Terminalde: flatpak uninstall io.github.veilzon.AnimeciX"
        } else if system_managed {
            "Paket yöneticisiyle kaldırılır; izleme geçmişi, ayarlar ve yedekler korunur."
        } else {
            "Uygulama ve masaüstü kısayolları kaldırılır; izleme geçmişi, ayarlar ve yedekler korunur."
        });
        let uninstall_btn = gtk::Button::with_label("Kaldır");
        uninstall_btn.add_css_class("flat");
        uninstall_btn.add_css_class("pill");
        uninstall_btn.set_valign(gtk::Align::Center);
        uninstall_row.add_suffix(&uninstall_btn);
        data_group.add(&uninstall_row);
        {
            let cb = on_uninstall.clone();
            uninstall_btn.connect_clicked(move |btn| {
                let parent = btn.root().and_downcast::<gtk::Window>();
                let dialog = adw::MessageDialog::builder()
                    .heading("Uygulamayı Kaldır")
                    .body("Paket/uygulama sistemden kaldırılacak. İzleme geçmişi, ayarlar, takip verileri ve yedekler korunacak.")
                    .close_response("cancel")
                    .default_response("cancel")
                    .build();
                if let Some(win) = parent.as_ref() {
                    dialog.set_transient_for(Some(win));
                }
                dialog.add_response("cancel", "İptal");
                dialog.add_response("uninstall", "Kaldır");
                dialog.set_response_appearance("uninstall", adw::ResponseAppearance::Destructive);
                let cb = cb.clone();
                dialog.connect_response(None, move |_, resp| {
                    if resp == "uninstall" {
                        cb();
                    }
                });
                dialog.present();
            });
        }

        let reset_row = adw::ActionRow::new();
        reset_row.set_title("Tüm Verileri Sıfırla");
        reset_row.set_subtitle(
            "Canlı verileri, indirme kuyruğunu ve önbelleği siler; otomatik yedekler korunur.",
        );
        let reset_btn = gtk::Button::with_label("Sıfırla");
        reset_btn.add_css_class("flat");
        reset_btn.add_css_class("destructive-action");
        reset_btn.set_valign(gtk::Align::Center);
        reset_row.add_suffix(&reset_btn);
        data_group.add(&reset_row);
        {
            let cb = on_wipe.clone();
            reset_btn.connect_clicked(move |btn| {
                let parent = btn.root().and_downcast::<gtk::Window>();
                let dialog = adw::MessageDialog::builder()
                    .heading("Verileri Sıfırla")
                    .body("Canlı veriler, indirme kuyruğu ve önbellek silinecek. Uygulama kurulu kalacak; otomatik yedekler korunacak.")
                    .close_response("cancel")
                    .default_response("cancel")
                    .build();
                if let Some(win) = parent.as_ref() {
                    dialog.set_transient_for(Some(win));
                }
                dialog.add_response("cancel", "İptal");
                dialog.add_response("wipe", "Sıfırla");
                dialog.set_response_appearance("wipe", adw::ResponseAppearance::Destructive);
                let cb = cb.clone();
                dialog.connect_response(None, move |_, resp| {
                    if resp == "wipe" {
                        cb();
                    }
                });
                dialog.present();
            });
        }

        root.append(&data_group);

        let info_group = adw::PreferencesGroup::new();
        info_group.set_title("Uygulama Bilgisi");

        let ver_row = adw::ActionRow::new();
        ver_row.set_title("Sürüm Numarası");
        ver_row.set_subtitle(&format!(
            "AnimeciX Masaüstü İstemcisi  •  v{}",
            crate::version::APP_VERSION
        ));

        let ver_badge = gtk::Label::new(Some(if flatpak { "Flatpak" } else { "Güncel ✓" }));
        ver_badge.add_css_class("status-badge-completed");
        ver_badge.set_valign(gtk::Align::Center);
        ver_row.add_suffix(&ver_badge);
        info_group.add(&ver_row);

        if flatpak {
            let status = gtk::Label::new(Some("Masaüstü kısayolunu Flatpak yönetiyor."));
            status.add_css_class("dim-label");
            status.set_xalign(0.0);
            status.set_margin_top(4);
            info_group.add(&status);
            let update_hint = gtk::Label::new(Some("Güncellemeler Flatpak üzerinden denetlenir"));
            update_hint.add_css_class("dim-label");
            update_hint.set_xalign(0.0);
            update_hint.set_margin_bottom(4);
            info_group.add(&update_hint);
        } else if system_managed {
            let status = gtk::Label::new(Some("Masaüstü kısayolunu sistem paketi yönetiyor."));
            status.add_css_class("dim-label");
            status.set_xalign(0.0);
            status.set_margin_top(4);
            info_group.add(&status);
        } else {
            let appimage_blocked = crate::appimage_integration_disabled();
            let reinstall_btn = gtk::Button::with_label(if appimage_blocked {
                "Masaüstü Başlatıcısı Sistem Paketinde"
            } else {
                "Masaüstü Başlatıcısını Sistemime Kur / Güncelle"
            });
            reinstall_btn.add_css_class("flat");
            reinstall_btn.add_css_class("pill");
            reinstall_btn.set_margin_top(4);
            reinstall_btn.set_sensitive(!appimage_blocked);
            if appimage_blocked {
                reinstall_btn.set_tooltip_text(Some("Menü kısayolunu sistem paketi yönetiyor."));
            }
            reinstall_btn.connect_clicked(|_| {
                let _ = crate::install_desktop_entry();
            });
            info_group.add(&reinstall_btn);
        }

        let gh_row = adw::ActionRow::new();
        gh_row.set_title("GitHub");
        gh_row.set_subtitle("https://github.com/veilzon/animecix-linux");
        let gh_icon = crate::ui::brand_icons::github_image(16);
        gh_row.add_prefix(&gh_icon);
        let gh_btn = gtk::Button::with_label("Aç");
        gh_btn.add_css_class("flat");
        gh_btn.add_css_class("pill");
        gh_btn.set_valign(gtk::Align::Center);
        gh_btn.connect_clicked(|_| {
            let url = "https://github.com/veilzon/animecix-linux";
            let ok = std::process::Command::new("xdg-open")
                .arg(url)
                .spawn()
                .is_ok();
            if !ok {
                let _ = std::process::Command::new("gio")
                    .args(["open", url])
                    .spawn();
            }
        });
        gh_row.add_suffix(&gh_btn);
        info_group.add(&gh_row);

        root.append(&info_group);

        // Ayar arama: satır başlık+açar sözcüklerini gezer, uymayanı gizler.
        // Grup başlığı her satırın metnine katılır; satırı kalmayan grup gizlenir.
        // NOT: AdwPreferencesGroup'un ilk çocuğu satırlar değil iç kutudur;
        // satırlar ListBox içinde derinde durur — o yüzden özyinelemeli toplanır.
        let mut search_groups: Vec<(adw::PreferencesGroup, Vec<(gtk::Widget, String)>)> =
            Vec::new();
        let mut gc = root.first_child();
        while let Some(c) = gc {
            let next = c.next_sibling();
            if let Ok(g) = c.clone().downcast::<adw::PreferencesGroup>() {
                let gt = g.title().to_string();
                let mut rows = Vec::new();
                collect_searchable(&g.clone().upcast(), &mut rows);
                let rows = rows
                    .into_iter()
                    .map(|r| {
                        let hay = tr_fold(&format!("{gt} {}", row_search_text(&r)));
                        (r, hay)
                    })
                    .collect();
                search_groups.push((g, rows));
            }
            gc = next;
        }
        settings_search.connect_search_changed(move |e| {
            let q = tr_fold(e.text().trim());
            for (g, rows) in &search_groups {
                let mut any = false;
                for (w, h) in rows {
                    let show = q.is_empty() || h.contains(&q);
                    w.set_visible(show);
                    any = any || show;
                }
                g.set_visible(q.is_empty() || any);
            }
        });

        root
    }
}

fn fmt_epoch(epoch: u64) -> String {
    if epoch == 0 {
        return "—".to_string();
    }
    glib::DateTime::from_unix_local(epoch as i64)
        .ok()
        .and_then(|d| d.format("%d.%m %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "—".to_string())
}

/// Ayarlar > Yayın Takibi durum satırı: daemon canlı mı, son kontrol ne zaman?
fn watch_status_text() -> String {
    let daemon = crate::follow_store::load_daemon_status();
    let ui = crate::follow_store::load_ui_status();
    let running = daemon.running && crate::follow_store::pid_alive(daemon.pid);
    let last = daemon.last_check.max(ui.last_check);
    let err = if ui.last_check >= daemon.last_check {
        ui.last_error.as_str()
    } else {
        daemon.last_error.as_str()
    };
    if running {
        let t = if daemon.last_check > 0 {
            fmt_epoch(daemon.last_check)
        } else {
            "—".to_string()
        };
        format!("Çalışıyor (pid {}) · son kontrol {t}", daemon.pid)
    } else if last > 0 {
        let mut s = format!("Son kontrol: {}", fmt_epoch(last));
        let err = err.trim();
        if !err.is_empty() && err != "takip kapalı" {
            s.push_str(" · ");
            s.push_str(&err.chars().take(80).collect::<String>());
        }
        s
    } else if !crate::desktop::follow_worker_available() {
        "Arka plan bileşeni bu kurulumda yok".to_string()
    } else {
        "Kapalı".to_string()
    }
}

/// Türkçe duyarsız arama katlaması: I→ı/İ→i, küçük harf, aksan sadeleştirme.
/// Hem satır metnine (bir kez) hem sorguya (her tuşta) uygulanır.
pub fn tr_fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let mapped = match c {
            'I' => 'ı',
            'İ' => 'i',
            _ => c,
        };
        for lc in mapped.to_lowercase() {
            out.push(match lc {
                'ö' => 'o',
                'ü' => 'u',
                'ğ' => 'g',
                'ş' => 's',
                'ç' => 'c',
                'â' => 'a',
                'î' => 'i',
                'û' => 'u',
                _ => lc,
            });
        }
    }
    out
}

fn backup_time_label(epoch: u64) -> String {
    glib::DateTime::from_unix_local(epoch as i64)
        .ok()
        .and_then(|d| d.format("%d.%m.%Y %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "Bilinmeyen tarih".to_string())
}

fn backup_kind_label(kind: &str) -> &'static str {
    match kind {
        "import" => "İçe aktarma öncesi",
        "reset" => "Sıfırlama öncesi",
        "restore" => "Geri yükleme öncesi",
        _ => "Otomatik yedek",
    }
}

/// Grup içindeki aranabilir satırları toplar (ActionRow + bağımsız butonlar).
/// Satırın içine girilmez (anahtar/suffix ayrıca indekslenmez); başlık
/// etiketleri atlanır (grup başlığı her satırın metnine ayrıca katılır).
fn collect_searchable(w: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
    if w.clone().downcast::<adw::ActionRow>().is_ok() || w.clone().downcast::<gtk::Button>().is_ok()
    {
        out.push(w.clone());
        return;
    }
    let mut c = w.first_child();
    while let Some(ch) = c {
        let n = ch.next_sibling();
        collect_searchable(&ch, out);
        c = n;
    }
}

fn row_search_text(w: &gtk::Widget) -> String {
    if let Ok(r) = w.clone().downcast::<adw::ActionRow>() {
        format!("{} {}", r.title(), r.subtitle().unwrap_or_default())
    } else if let Ok(b) = w.clone().downcast::<gtk::Button>() {
        b.label().unwrap_or_default().to_string()
    } else if let Ok(l) = w.clone().downcast::<gtk::Label>() {
        l.text().to_string()
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        relative_time_label, socket_combo_index, socket_combo_labels, socket_status_text, tr_fold,
    };

    #[test]
    fn relative_time_boundaries() {
        let now = 1_000_000_000u64;
        assert_eq!(relative_time_label(0, now), "");
        assert_eq!(relative_time_label(now + 10, now), "");
        assert_eq!(relative_time_label(now, now), "Az önce");
        assert_eq!(relative_time_label(now - 59, now), "Az önce");
        assert_eq!(relative_time_label(now - 60, now), "1 dk önce");
        assert_eq!(relative_time_label(now - 3_599, now), "59 dk önce");
        assert_eq!(relative_time_label(now - 3_600, now), "1 saat önce");
        assert_eq!(relative_time_label(now - 86_399, now), "23 saat önce");
        assert_eq!(relative_time_label(now - 86_400, now), "1 gün önce");
        assert_eq!(
            relative_time_label(now - 86_400 * 30 + 1, now),
            "29 gün önce"
        );
        assert_eq!(relative_time_label(now - 86_400 * 30, now), "1 ay önce");
        assert_eq!(
            relative_time_label(now - 86_400 * 365 + 1, now),
            "12 ay önce"
        );
        assert_eq!(relative_time_label(now - 86_400 * 365, now), "1 yıl önce");
    }

    #[test]
    fn socket_combo_index_maps_auto_manual_and_discovered_paths() {
        let candidates = vec![
            crate::discord_rpc::SocketCandidate {
                path: std::path::PathBuf::from("/run/user/1000/discord-ipc-0"),
                client: "Discord".into(),
                app_id: None,
                process: Some("discord".into()),
                pid: Some(1),
                live: true,
            },
            crate::discord_rpc::SocketCandidate {
                path: std::path::PathBuf::from(
                    "/run/user/1000/.flatpak/org.equicord.equibop/xdg-run/discord-ipc-0",
                ),
                client: "Equibop".into(),
                app_id: Some("org.equicord.equibop".into()),
                process: Some("equibop".into()),
                pid: Some(2),
                live: true,
            },
        ];
        assert_eq!(socket_combo_index("", &candidates), 0);
        assert_eq!(
            socket_combo_index("/tmp/custom/discord-ipc-0", &candidates),
            1
        );
        assert_eq!(
            socket_combo_index(
                "/run/user/1000/.flatpak/org.equicord.equibop/xdg-run/discord-ipc-0",
                &candidates
            ),
            3
        );
        let labels = socket_combo_labels(&candidates);
        assert_eq!(labels[0], "Otomatik (ilk canlı soket)");
        assert_eq!(labels[1], "Elle girilen yol");
        assert!(labels[3].contains("Equibop"));
        assert!(socket_status_text("", &candidates).contains("Otomatik"));
        assert!(
            socket_status_text("/tmp/missing/discord-ipc-0", &candidates)
                .contains("keşif listesinde")
        );
    }

    #[test]
    fn tr_fold_turkish_cases() {
        assert_eq!(tr_fold("Görüntü"), "goruntu");
        assert_eq!(tr_fold("goruntu"), "goruntu");
        assert!(tr_fold("Görüntü İyileştirme").contains("goruntu"));
        assert_eq!(tr_fold("Işık"), "ısık");
        assert_eq!(tr_fold("ISIK"), "ısık");
        assert_eq!(tr_fold("Kişisel"), "kisisel");
        assert_eq!(tr_fold("Şırnak ÇĞ"), "sırnak cg");
        assert_eq!(tr_fold("  Tema  "), "  tema  ");
    }
}
