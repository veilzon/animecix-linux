//! İndirilenler sayfası: kuyruk listesi + durum + aksiyonlar.

use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use crate::download::{DownloadManager, DownloadRecord, DownloadStatus};

pub type FolderKey = (u64, String);

/// Sayfa yeniden kurulsa da korunan indirme UI durumu.
#[derive(Default)]
pub struct DownloadsUiState {
    pub expanded: RefCell<HashSet<FolderKey>>,
    pub query: RefCell<String>,
    pub select_mode: Cell<bool>,
    pub selected: RefCell<HashSet<String>>,
    pub deleting: Cell<bool>,
    pub suppress_expand: Cell<bool>,
}

impl DownloadsUiState {
    fn selected_count(&self, total: usize) -> usize {
        self.selected.borrow().len().min(total)
    }
}

/// Satır tutamacı: yerinde güncelleme (bar/etiket/buton).
#[derive(Clone)]
pub struct DlRow {
    pub title: gtk::Label,
    pub bar: gtk::ProgressBar,
    pub status: gtk::Label,
    /// Kalan süre hapı; duraklat/devam butonunun hemen solunda durur.
    pub eta: gtk::Label,
    pub foot: gtk::Box,
    /// Klasör başlığı; durum değişince toplam ilerleme tazelenir.
    pub folder_header: gtk::Label,
}

pub struct DownloadsView;

impl DownloadsView {
    /// Satır metinleri: (oran, bar yazısı, durum yazısı).
    pub fn row_state(rec: &DownloadRecord) -> (f64, String, String) {
        let frac = |have: u64, total: u64| {
            if total > 0 {
                have as f64 / total as f64
            } else {
                0.0
            }
            .clamp(0.0, 1.0)
        };
        let pct = |have: u64, total: u64| {
            if total > 0 {
                ((have as f64 / total as f64) * 100.0) as u64
            } else {
                0
            }
        };
        match &rec.status {
            DownloadStatus::Done => (
                1.0,
                "Tamamlandı".to_string(),
                format!("Tamamlandı · {}", crate::download::fmt_bytes(rec.total)),
            ),
            DownloadStatus::Error(e) => (0.0, "Hata".to_string(), format!("Hata: {e}")),
            DownloadStatus::Paused => {
                let p = pct(rec.have, rec.total);
                (
                    frac(rec.have, rec.total),
                    "Duraklatıldı".to_string(),
                    format!(
                        "Duraklatıldı — %{p} · {} / {}",
                        crate::download::fmt_bytes(rec.have),
                        crate::download::fmt_bytes(rec.total)
                    ),
                )
            }
            DownloadStatus::Queued if rec.have == 0 => {
                (0.0, "Bekleniyor".to_string(), "Sırada".to_string())
            }
            DownloadStatus::Queued => {
                let p = pct(rec.have, rec.total);
                (
                    frac(rec.have, rec.total),
                    format!("%{p}"),
                    format!(
                        "Sırada — %{p} · {} / {}",
                        crate::download::fmt_bytes(rec.have),
                        crate::download::fmt_bytes(rec.total)
                    ),
                )
            }
            DownloadStatus::Downloading if rec.total == 0 && rec.have == 0 => {
                (0.0, "%0".to_string(), "Bağlanıyor…".to_string())
            }
            DownloadStatus::Downloading if rec.total == 0 => (
                // Uzunluk bilinmiyor ama bayt akıyor: bağlanıldı, iniyor.
                0.0,
                "%?".to_string(),
                format!("İndiriliyor — {} / ?", crate::download::fmt_bytes(rec.have)),
            ),
            _ => {
                let p = pct(rec.have, rec.total);
                (
                    frac(rec.have, rec.total),
                    format!("%{p}"),
                    format!(
                        "İndiriliyor — %{p} · {} / {}",
                        crate::download::fmt_bytes(rec.have),
                        crate::download::fmt_bytes(rec.total)
                    ),
                )
            }
        }
    }

    /// Satır başlığı: `{Anime} — S01E07 · {BölümAdı} [Fansub][1080p]`.
    /// Bölüm adı boşsa `· …` düşer, fansub boşsa `[]` basılmaz,
    /// kalite boş/`en iyi` ise etiket düşer.
    pub fn row_title(rec: &DownloadRecord) -> String {
        let mut t = if rec.is_movie {
            format!("{} — Film", rec.title)
        } else {
            format!("{} — S{:02}E{:02}", rec.title, rec.season, rec.episode)
        };
        if !rec.is_movie && !rec.ep_name.trim().is_empty() {
            t.push_str(&format!(" · {}", rec.ep_name.trim()));
        }
        if !rec.fansub.trim().is_empty() {
            t.push_str(&format!(" [{}]", rec.fansub.trim()));
        }
        let q = rec.quality.trim();
        if !q.is_empty() && q != "en iyi" {
            t.push_str(&format!(" [{q}]"));
        }
        t
    }

    /// Klasör başlığı: `{Seri} · {tamamlanan}/{toplam} tamamlandı · {boyut}`.
    pub fn folder_header_text(folder: &crate::download_folders::DownloadFolder) -> String {
        format!(
            "{} · {}/{} tamamlandı · {}",
            folder.title,
            folder.done_count(),
            folder.episodes.len(),
            crate::download::fmt_bytes(folder.total_bytes())
        )
    }

    /// Filtre havuzu (küçük harf): başlık + bölüm adı + fansub + kalite.
    fn filter_text(rec: &DownloadRecord) -> String {
        format!(
            "{} {} {} {}",
            rec.title, rec.ep_name, rec.fansub, rec.quality
        )
        .to_lowercase()
    }

    fn icon_btn(icon: &str, tooltip: &str) -> gtk::Button {
        let b = gtk::Button::from_icon_name(icon);
        b.add_css_class("flat");
        b.add_css_class("circular");
        b.set_tooltip_text(Some(tooltip));
        b.set_valign(gtk::Align::Center);
        b
    }

    /// Kalan süre metni: `~45 sn kaldı`, `~3 dk kaldı`, `~1 sa 5 dk kaldı`.
    /// Saniye yukarı yuvarlanır; en az 1 saniye gösterilir.
    pub fn format_eta(secs: u64) -> String {
        let s = secs.max(1);
        if s < 60 {
            return format!("~{s} sn kaldı");
        }
        let total_min = s.saturating_add(59) / 60;
        if total_min < 60 {
            return format!("~{total_min} dk kaldı");
        }
        let h = total_min / 60;
        let m = total_min % 60;
        if m == 0 {
            format!("~{h} sa kaldı")
        } else {
            format!("~{h} sa {m} dk kaldı")
        }
    }

    /// Kalan süre yalnızca aktif indirmede gösterilir; diğer durumlarda gizli.
    pub fn eta_text(rec: &DownloadRecord, eta_secs: Option<u64>) -> Option<String> {
        if matches!(rec.status, DownloadStatus::Downloading) {
            eta_secs.map(Self::format_eta)
        } else {
            None
        }
    }

    fn update_eta(label: &gtk::Label, rec: &DownloadRecord, manager: &DownloadManager) {
        let eta = if matches!(rec.status, DownloadStatus::Downloading) {
            manager.eta_secs(&rec.id)
        } else {
            None
        };
        match Self::eta_text(rec, eta) {
            Some(text) => {
                label.set_text(&text);
                label.set_visible(true);
            }
            None => {
                label.set_text("");
                label.set_visible(false);
            }
        }
    }

    /// `foot` aksiyon butonlarını duruma göre kurar (`status` korunur).
    /// `eta` yalnızca aktif indirmede, aksiyon butonlarının hemen soluna eklenir.
    fn fill_foot(
        foot: &gtk::Box,
        status: &gtk::Label,
        eta: &gtk::Label,
        rec: &DownloadRecord,
        manager: &DownloadManager,
        on_remove: &Rc<dyn Fn()>,
        on_play: &Rc<dyn Fn(DownloadRecord)>,
    ) {
        while let Some(c) = foot.first_child() {
            foot.remove(&c);
        }
        foot.append(status);
        if matches!(rec.status, DownloadStatus::Downloading) {
            foot.append(eta);
        }
        match &rec.status {
            DownloadStatus::Downloading | DownloadStatus::Queued => {
                let b = Self::icon_btn("media-playback-pause-symbolic", "Duraklat");
                let m = manager.clone();
                let id = rec.id.clone();
                b.connect_clicked(move |_| m.pause(&id));
                foot.append(&b);
            }
            DownloadStatus::Paused | DownloadStatus::Error(_) => {
                let b = Self::icon_btn("media-playback-start-symbolic", "Devam");
                let m = manager.clone();
                let id = rec.id.clone();
                b.connect_clicked(move |_| m.resume(&id));
                foot.append(&b);
            }
            DownloadStatus::Done => {
                let play = Self::icon_btn("media-playback-start-symbolic", "İzle");
                if !rec.dest.is_file() {
                    play.set_sensitive(false);
                    play.set_tooltip_text(Some("Dosya bulunamadı"));
                }
                let rec_c = rec.clone();
                let on_play_c = on_play.clone();
                play.connect_clicked(move |_| on_play_c(rec_c.clone()));
                foot.append(&play);

                let open = Self::icon_btn("folder-open-symbolic", "Klasörde Göster");
                let dest = rec.dest.clone();
                open.connect_clicked(move |_| {
                    if let Some(parent) = dest.parent() {
                        let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
                    }
                });
                foot.append(&open);
            }
        }
        // Kaldır her satırda bulunur; bitmiş dosya korunur (kullanıcı kararı).
        let rm = Self::icon_btn("user-trash-symbolic", "Kaldır");
        let m = manager.clone();
        let id = rec.id.clone();
        let on_rm = on_remove.clone();
        rm.connect_clicked(move |_| {
            m.remove(&id);
            on_rm();
        });
        foot.append(&rm);
    }

    /// Mevcut satırı yerinde tazeler (bar/etiket/başlık/buton; yeniden kurulum yok).
    pub fn refresh_row(
        row: &DlRow,
        rec: &DownloadRecord,
        manager: &DownloadManager,
        on_remove: &Rc<dyn Fn()>,
        on_play: &Rc<dyn Fn(DownloadRecord)>,
    ) {
        let folders = crate::download_folders::group_downloads(&manager.snapshot());
        if let Some(folder) = folders
            .iter()
            .find(|f| f.title_id == rec.title_id && f.title == rec.title)
        {
            row.folder_header
                .set_text(&Self::folder_header_text(folder));
        }
        row.title.set_text(&Self::row_title(rec));
        let (frac, txt, stxt) = Self::row_state(rec);
        row.bar.set_fraction(frac);
        row.bar.set_text(Some(&txt));
        row.status.set_text(&stxt);
        Self::update_eta(&row.eta, rec, manager);
        Self::fill_foot(
            &row.foot,
            &row.status,
            &row.eta,
            rec,
            manager,
            on_remove,
            on_play,
        );
    }

    /// İlerleme tikinde hafif yerinde güncelleme: çubuk, durum ve kalan süre.
    pub fn refresh_progress(row: &DlRow, rec: &DownloadRecord, manager: &DownloadManager) {
        let (frac, txt, stxt) = Self::row_state(rec);
        row.bar.set_fraction(frac);
        row.bar.set_text(Some(&txt));
        row.status.set_text(&stxt);
        Self::update_eta(&row.eta, rec, manager);
    }

    /// Sayfayı kurar; ilerleme Tick'lerinde + yapısal pompa güncellemelerinde
    /// yerinde güncelleme için satır tutamaçlarını döner.
    pub fn build(
        manager: &DownloadManager,
        open_dir: PathBuf,
        on_remove: Rc<dyn Fn()>,
        on_play: Rc<dyn Fn(DownloadRecord)>,
        state: Rc<DownloadsUiState>,
        on_delete: Rc<dyn Fn(Vec<String>)>,
    ) -> (gtk::ScrolledWindow, HashMap<String, DlRow>) {
        let mut rows: HashMap<String, DlRow> = HashMap::new();
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.add_css_class("clear-scroll");
        scroll.set_hexpand(true);
        scroll.set_vexpand(true);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        let items = manager.snapshot();
        if items.is_empty() {
            state.select_mode.set(false);
            state.selected.borrow_mut().clear();
            state.deleting.set(false);
            let sp = crate::ui::components::create_status_page(
                "İndirme Yok",
                "Bölüm sayfasındaki indir düğmesiyle eklediğin bölümler burada görünür.",
                "folder-download-symbolic",
            );
            // Boşken de klasöre erişim: açıklamanın altında hap buton.
            // (Dolu görünümde sağ üstteki Klasör Aç yeterli.)
            // NOT: with_label + set_icon_name etiketi siler; ikon+yazı için
            // birleşik çocuk gerekir.
            let open_btn = gtk::Button::new();
            open_btn.add_css_class("suggested-action");
            open_btn.add_css_class("pill");
            let open_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            open_box.append(&gtk::Image::from_icon_name("folder-open-symbolic"));
            open_box.append(&gtk::Label::new(Some("İndirilenleri Aç")));
            open_btn.set_child(Some(&open_box));
            open_btn.set_halign(gtk::Align::Center);
            let open_dir_c = open_dir.clone();
            open_btn.connect_clicked(move |_| {
                let _ = std::process::Command::new("xdg-open")
                    .arg(&open_dir_c)
                    .spawn();
            });
            sp.set_child(Some(&open_btn));
            scroll.set_child(Some(&sp));
            return (scroll, rows);
        }

        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.set_margin_top(12);
        root.set_margin_bottom(12);
        root.set_margin_start(12);
        root.set_margin_end(12);

        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let count = gtk::Label::new(Some(&format!("{} indirme", items.len())));
        count.add_css_class("title-4");
        count.set_xalign(0.0);
        count.set_valign(gtk::Align::Center);
        head.append(&count);
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("İndirilenlerde ara…"));
        search.set_hexpand(true);
        search.set_valign(gtk::Align::Center);
        head.append(&search);
        let open_btn = gtk::Button::new();
        open_btn.add_css_class("flat");
        open_btn.add_css_class("pill");
        let open_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        open_box.append(&gtk::Image::from_icon_name("folder-open-symbolic"));
        open_box.append(&gtk::Label::new(Some("Klasör Aç")));
        open_btn.set_child(Some(&open_box));
        open_btn.set_valign(gtk::Align::Center);
        open_btn.connect_clicked(move |_| {
            let _ = std::process::Command::new("xdg-open")
                .arg(&open_dir)
                .spawn();
        });
        let select_btn = gtk::Button::new();
        select_btn.add_css_class("flat");
        select_btn.add_css_class("pill");
        select_btn.set_label("Seç");
        select_btn.set_valign(gtk::Align::Center);
        head.append(&select_btn);
        head.append(&open_btn);
        root.append(&head);

        let action_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        action_bar.add_css_class("dl-float-pill");
        action_bar.set_margin_start(4);
        action_bar.set_margin_end(4);
        let select_all = gtk::Button::with_label("Tümünü Seç");
        select_all.add_css_class("flat");
        select_all.add_css_class("pill");
        let sel_count = gtk::Label::new(Some("0 seçili"));
        sel_count.add_css_class("dim-label");
        sel_count.set_hexpand(true);
        sel_count.set_xalign(0.5);
        let spinner = gtk::Spinner::new();
        spinner.add_css_class("dl-delete-spinner");
        spinner.set_visible(false);
        let del_btn = gtk::Button::with_label("Seçilenleri Sil (0)");
        del_btn.add_css_class("destructive-action");
        del_btn.add_css_class("pill");
        let cancel_btn = gtk::Button::with_label("Vazgeç");
        cancel_btn.add_css_class("flat");
        cancel_btn.add_css_class("pill");
        action_bar.append(&select_all);
        action_bar.append(&sel_count);
        action_bar.append(&spinner);
        action_bar.append(&del_btn);
        action_bar.append(&cancel_btn);
        action_bar.set_visible(state.select_mode.get());
        root.append(&action_bar);

        let checks: Rc<RefCell<Vec<(String, gtk::CheckButton, String)>>> =
            Rc::new(RefCell::new(Vec::new()));

        let refresh_action_bar = {
            let state = state.clone();
            let checks = checks.clone();
            let sel_count = sel_count.clone();
            let del_btn = del_btn.clone();
            let spinner = spinner.clone();
            let select_all_btn = select_all.clone();
            Rc::new(move || {
                let total = checks.borrow().len();
                let n = state.selected_count(total);
                sel_count.set_text(&format!("{n} seçili"));
                del_btn.set_label(&format!("Seçilenleri Sil ({n})"));
                del_btn.set_sensitive(n > 0 && !state.deleting.get());
                select_all_btn.set_sensitive(!state.deleting.get());
                spinner.set_visible(state.deleting.get());
                if state.deleting.get() {
                    spinner.start();
                } else {
                    spinner.stop();
                }
            })
        };

        let sync_checks = {
            let state = state.clone();
            let checks = checks.clone();
            Rc::new(move || {
                let on = state.select_mode.get();
                for (_, check, _) in checks.borrow().iter() {
                    check.set_visible(on);
                }
            })
        };

        {
            let state = state.clone();
            let checks = checks.clone();
            let action_bar = action_bar.clone();
            let sync_checks = sync_checks.clone();
            let refresh = refresh_action_bar.clone();
            select_btn.connect_clicked(move |_| {
                let on = !state.select_mode.get();
                state.select_mode.set(on);
                if !on {
                    state.selected.borrow_mut().clear();
                    for (_, check, _) in checks.borrow().iter() {
                        check.set_active(false);
                    }
                }
                action_bar.set_visible(on);
                sync_checks();
                refresh();
            });
        }
        {
            let state = state.clone();
            let checks = checks.clone();
            let refresh = refresh_action_bar.clone();
            select_all.connect_clicked(move |_| {
                let active = state.selected.borrow().len()
                    < checks
                        .borrow()
                        .iter()
                        .filter(|(_, c, _)| c.is_visible())
                        .count();
                for (id, check, _) in checks.borrow().iter() {
                    if check.is_visible() {
                        check.set_active(active);
                        if active {
                            state.selected.borrow_mut().insert(id.clone());
                        } else {
                            state.selected.borrow_mut().remove(id);
                        }
                    }
                }
                refresh();
            });
        }
        {
            let state = state.clone();
            let checks = checks.clone();
            let on_delete = on_delete.clone();
            del_btn.connect_clicked(move |_| {
                if state.deleting.get() {
                    return;
                }
                let visible: HashSet<String> = checks
                    .borrow()
                    .iter()
                    .filter(|(_, c, _)| c.is_visible())
                    .map(|(id, _, _)| id.clone())
                    .collect();
                let ids: Vec<String> = state
                    .selected
                    .borrow()
                    .iter()
                    .filter(|id| visible.contains(*id))
                    .cloned()
                    .collect();
                if !ids.is_empty() {
                    on_delete(ids);
                }
            });
        }
        {
            let state = state.clone();
            let checks = checks.clone();
            let action_bar = action_bar.clone();
            let sync_checks = sync_checks.clone();
            let refresh = refresh_action_bar.clone();
            cancel_btn.connect_clicked(move |_| {
                state.select_mode.set(false);
                state.selected.borrow_mut().clear();
                for (_, check, _) in checks.borrow().iter() {
                    check.set_active(false);
                }
                action_bar.set_visible(false);
                sync_checks();
                refresh();
            });
        }

        let folders = crate::download_folders::group_downloads(&items);
        let mut cards: Vec<(gtk::Widget, String, usize)> = Vec::new();
        let mut folder_views: Vec<(gtk::Expander, FolderKey)> = Vec::new();
        for (folder_idx, folder) in folders.iter().enumerate() {
            let folder_key = folder.key();
            let expander = gtk::Expander::new(None);
            let folder_header = gtk::Label::new(Some(&Self::folder_header_text(folder)));
            folder_header.set_xalign(0.0);
            folder_header.set_hexpand(true);
            folder_header.set_ellipsize(gtk::pango::EllipsizeMode::End);
            folder_header.set_single_line_mode(true);
            expander.set_label_widget(Some(&folder_header));
            expander.set_expanded(state.expanded.borrow().contains(&folder_key));
            {
                let state = state.clone();
                let key = folder_key.clone();
                expander.connect_notify_local(Some("expanded"), move |e, _| {
                    if state.suppress_expand.get() {
                        return;
                    }
                    if e.is_expanded() {
                        state.expanded.borrow_mut().insert(key.clone());
                    } else {
                        state.expanded.borrow_mut().remove(&key);
                    }
                });
            }
            expander.add_css_class("download-folder");
            let folder_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
            folder_box.set_margin_top(4);
            folder_box.set_margin_bottom(4);

            for rec in &folder.episodes {
                let card = gtk::Box::new(gtk::Orientation::Vertical, 2);
                card.add_css_class("card");
                card.set_margin_top(4);
                card.set_margin_bottom(4);
                card.set_margin_start(8);
                card.set_margin_end(8);

                let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                title_row.set_margin_start(8);
                title_row.set_margin_end(8);
                title_row.set_margin_top(6);
                let check = gtk::CheckButton::new();
                check.add_css_class("dl-select-check");
                check.set_visible(state.select_mode.get());
                check.set_active(state.selected.borrow().contains(&rec.id));
                {
                    let state = state.clone();
                    let id = rec.id.clone();
                    let refresh = refresh_action_bar.clone();
                    check.connect_toggled(move |c| {
                        if c.is_active() {
                            state.selected.borrow_mut().insert(id.clone());
                        } else {
                            state.selected.borrow_mut().remove(&id);
                        }
                        refresh();
                    });
                }
                title_row.append(&check);
                let title = gtk::Label::new(Some(&Self::row_title(rec)));
                title.add_css_class("title-4");
                title.set_xalign(0.0);
                title.set_hexpand(true);
                title.set_max_width_chars(48);
                title.set_lines(1);
                title.set_ellipsize(gtk::pango::EllipsizeMode::End);
                title_row.append(&title);
                card.append(&title_row);
                checks
                    .borrow_mut()
                    .push((rec.id.clone(), check, Self::filter_text(rec)));

                let bar = gtk::ProgressBar::new();
                bar.set_show_text(true);
                let (frac, txt, stxt) = Self::row_state(rec);
                bar.set_fraction(frac);
                bar.set_text(Some(&txt));
                bar.set_margin_start(8);
                bar.set_margin_end(8);
                card.append(&bar);

                let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                foot.set_margin_start(8);
                foot.set_margin_end(8);
                foot.set_margin_bottom(6);
                let status = gtk::Label::new(Some(&stxt));
                status.add_css_class("dim-label");
                status.set_xalign(0.0);
                status.set_hexpand(true);
                status.set_ellipsize(gtk::pango::EllipsizeMode::End);
                let eta = gtk::Label::new(None);
                eta.add_css_class("dl-eta");
                eta.set_valign(gtk::Align::Center);
                eta.set_tooltip_text(Some("Tahmini kalan süre"));
                eta.set_visible(false);
                Self::update_eta(&eta, rec, manager);
                Self::fill_foot(&foot, &status, &eta, rec, manager, &on_remove, &on_play);
                card.append(&foot);

                cards.push((card.clone().upcast(), Self::filter_text(rec), folder_idx));
                rows.insert(
                    rec.id.clone(),
                    DlRow {
                        title: title.clone(),
                        bar: bar.clone(),
                        status: status.clone(),
                        eta: eta.clone(),
                        foot: foot.clone(),
                        folder_header: folder_header.clone(),
                    },
                );
                folder_box.append(&card);
            }
            expander.set_child(Some(&folder_box));
            folder_views.push((expander.clone(), folder_key));
            root.append(&expander);
        }

        let total = rows.len();
        let cards_rc = std::rc::Rc::new(std::cell::RefCell::new(cards));
        let folders_rc = std::rc::Rc::new(folder_views);
        let count_c = count.clone();
        {
            let state = state.clone();
            search.connect_search_changed(move |e| {
                let query = e.text().trim().to_lowercase();
                *state.query.borrow_mut() = query.clone();
                let mut vis = 0;
                let mut folder_show = vec![false; folders_rc.len()];
                for (card, hay, folder_idx) in cards_rc.borrow().iter() {
                    let show = query.is_empty() || hay.contains(&query);
                    card.set_visible(show);
                    if show {
                        vis += 1;
                        folder_show[*folder_idx] = true;
                    }
                }
                for (i, (expander, key)) in folders_rc.iter().enumerate() {
                    let show = query.is_empty() || folder_show[i];
                    expander.set_visible(show);
                    if show {
                        let want = if query.is_empty() {
                            state.expanded.borrow().contains(key)
                        } else {
                            true
                        };
                        if expander.is_expanded() != want {
                            state.suppress_expand.set(true);
                            expander.set_expanded(want);
                            state.suppress_expand.set(false);
                        }
                    }
                }
                if query.is_empty() {
                    count_c.set_text(&format!("{total} indirme"));
                } else {
                    count_c.set_text(&format!("{vis}/{total} indirme"));
                }
            });
        }
        search.set_text(&state.query.borrow().clone());
        state
            .selected
            .borrow_mut()
            .retain(|id| rows.contains_key(id));
        sync_checks();
        refresh_action_bar();

        scroll.set_child(Some(&root));
        (scroll, rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn rec(
        status: DownloadStatus,
        have: u64,
        total: u64,
        ep_name: &str,
        fansub: &str,
        quality: &str,
    ) -> DownloadRecord {
        DownloadRecord {
            id: "t".into(),
            title_id: 0,
            title: "Frieren".into(),
            season: 1,
            episode: 7,
            is_movie: false,
            ep_name: ep_name.into(),
            fansub: fansub.into(),
            quality: quality.into(),
            url: "https://ornek/v.mp4".into(),
            referer: None,
            dest: PathBuf::from("/tmp/v.mp4"),
            total,
            have,
            status,
            skip: None,
        }
    }

    #[gtk::test]
    fn folder_expansion_survives_rebuild() {
        fn find_expander(w: &gtk::Widget) -> Option<gtk::Expander> {
            if let Ok(e) = w.clone().downcast::<gtk::Expander>() {
                return Some(e);
            }
            let mut cur = w.first_child();
            while let Some(child) = cur {
                if let Some(e) = find_expander(&child) {
                    return Some(e);
                }
                cur = child.next_sibling();
            }
            None
        }
        fn first_expander(scroll: &gtk::ScrolledWindow) -> Option<gtk::Expander> {
            find_expander(scroll.upcast_ref())
        }
        let dir = std::env::temp_dir().join("animecix-dl-expander");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("downloads.json");
        let r = rec(DownloadStatus::Done, 100, 100, "Bölüm", "F", "1080p");
        crate::download::save_queue(&path, &[r]).unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let manager = DownloadManager::new(path, tx);
        assert_eq!(manager.snapshot().len(), 1, "test kaydı yüklenmeli");
        let state = Rc::new(DownloadsUiState::default());
        let build = || {
            DownloadsView::build(
                &manager,
                dir.clone(),
                Rc::new(|| {}),
                Rc::new(|_| {}),
                state.clone(),
                Rc::new(|_| {}),
            )
        };
        let (scroll, _) = build();
        let expander = first_expander(&scroll).expect("expander");
        expander.set_expanded(true);
        assert_eq!(state.expanded.borrow().len(), 1);
        drop(scroll);
        let (scroll2, _) = build();
        assert!(
            first_expander(&scroll2).expect("expander2").is_expanded(),
            "silme/rebuild sonrası klasör açık kalmalı"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn title_format_full() {
        let r = rec(DownloadStatus::Queued, 0, 0, "Gün Batımı", "Raion", "1080p");
        assert_eq!(r.ep_name, "Gün Batımı");
        assert_eq!(
            DownloadsView::row_title(&r),
            "Frieren — S01E07 · Gün Batımı [Raion] [1080p]"
        );
    }

    #[test]
    fn movie_title_hides_season_code() {
        let mut r = rec(DownloadStatus::Queued, 0, 0, "Film Adı", "Raion", "1080p");
        r.is_movie = true;
        assert_eq!(
            DownloadsView::row_title(&r),
            "Frieren — Film [Raion] [1080p]"
        );
    }

    #[test]
    fn title_format_drops_empty_parts() {
        // Bölüm adı boşsa `· …` düşer.
        let r = rec(DownloadStatus::Queued, 0, 0, "", "Raion", "1080p");
        assert_eq!(
            DownloadsView::row_title(&r),
            "Frieren — S01E07 [Raion] [1080p]"
        );
        // Fansub boşsa `[]` basılmaz.
        let r = rec(DownloadStatus::Queued, 0, 0, "Gün Batımı", "", "1080p");
        assert_eq!(
            DownloadsView::row_title(&r),
            "Frieren — S01E07 · Gün Batımı [1080p]"
        );
        // Kalite boş/`en iyi` ise etiket düşer.
        let r = rec(
            DownloadStatus::Queued,
            0,
            0,
            "Gün Batımı",
            "Raion",
            "en iyi",
        );
        assert_eq!(
            DownloadsView::row_title(&r),
            "Frieren — S01E07 · Gün Batımı [Raion]"
        );
        let r = rec(DownloadStatus::Queued, 0, 0, "", "", "");
        assert_eq!(DownloadsView::row_title(&r), "Frieren — S01E07");
    }

    #[test]
    fn eta_formatting_and_visibility() {
        for (secs, want) in [
            (0, "~1 sn kaldı"),
            (45, "~45 sn kaldı"),
            (60, "~1 dk kaldı"),
            (125, "~3 dk kaldı"),
            (3599, "~1 sa kaldı"),
            (3660, "~1 sa 1 dk kaldı"),
            (7200, "~2 sa kaldı"),
        ] {
            assert_eq!(DownloadsView::format_eta(secs), want);
        }
        let downloading = rec(DownloadStatus::Downloading, 0, 0, "", "", "");
        assert_eq!(
            DownloadsView::eta_text(&downloading, Some(125)).as_deref(),
            Some("~3 dk kaldı")
        );
        assert_eq!(DownloadsView::eta_text(&downloading, None), None);
        for status in [
            DownloadStatus::Queued,
            DownloadStatus::Paused,
            DownloadStatus::Done,
            DownloadStatus::Error("hata".into()),
        ] {
            let r = rec(status, 0, 0, "", "", "");
            assert_eq!(
                DownloadsView::eta_text(&r, Some(125)),
                None,
                "pasif durumda ETA gizli olmalı"
            );
        }
    }

    #[test]
    fn row_state_strings() {
        let (f, bar, st) =
            DownloadsView::row_state(&rec(DownloadStatus::Done, 100, 100, "", "", ""));
        assert_eq!(
            (bar.as_str(), st.as_str()),
            ("Tamamlandı", "Tamamlandı · 100 B")
        );
        assert_eq!(f, 1.0);

        let (_, bar, st) = DownloadsView::row_state(&rec(
            DownloadStatus::Error("ağ koptu".into()),
            0,
            0,
            "",
            "",
            "",
        ));
        assert_eq!((bar.as_str(), st.as_str()), ("Hata", "Hata: ağ koptu"));

        let (f, bar, st) =
            DownloadsView::row_state(&rec(DownloadStatus::Paused, 50, 100, "", "", ""));
        assert_eq!(f, 0.5);
        assert_eq!(bar, "Duraklatıldı");
        assert_eq!(st, "Duraklatıldı — %50 · 50 B / 100 B");

        let (f, bar, st) = DownloadsView::row_state(&rec(DownloadStatus::Queued, 0, 0, "", "", ""));
        assert_eq!(f, 0.0);
        assert_eq!(bar, "Bekleniyor");
        assert_eq!(st, "Sırada");

        let (_, bar, st) =
            DownloadsView::row_state(&rec(DownloadStatus::Queued, 30, 100, "", "", ""));
        assert_eq!(bar, "%30");
        assert_eq!(st, "Sırada — %30 · 30 B / 100 B");

        let (_, bar, st) =
            DownloadsView::row_state(&rec(DownloadStatus::Downloading, 0, 0, "", "", ""));
        assert_eq!((bar.as_str(), st.as_str()), ("%0", "Bağlanıyor…"));

        let (_, bar, st) =
            DownloadsView::row_state(&rec(DownloadStatus::Downloading, 1536, 0, "", "", ""));
        assert_eq!(
            (bar.as_str(), st.as_str()),
            ("%?", "İndiriliyor — 1.5 KB / ?")
        );

        let (f, bar, st) =
            DownloadsView::row_state(&rec(DownloadStatus::Downloading, 1536, 3072, "", "", ""));
        assert_eq!(f, 0.5);
        assert_eq!(bar, "%50");
        assert_eq!(st, "İndiriliyor — %50 · 1.5 KB / 3.0 KB");
    }

    #[test]
    fn row_state_has_no_emoji() {
        for (status, have, total) in [
            (DownloadStatus::Done, 100, 100),
            (DownloadStatus::Error("x".into()), 0, 0),
            (DownloadStatus::Paused, 10, 100),
            (DownloadStatus::Queued, 0, 0),
            (DownloadStatus::Queued, 10, 100),
            (DownloadStatus::Downloading, 0, 0),
            (DownloadStatus::Downloading, 10, 100),
        ] {
            let (_, bar, st) = DownloadsView::row_state(&rec(status, have, total, "", "", ""));
            for s in [&bar, &st] {
                assert!(
                    !s.chars()
                        .any(|c| c as u32 > 0x2500 && !matches!(c, '—' | '·' | '…')),
                    "emoji/simge olmamalı: {s}"
                );
            }
        }
    }
}
