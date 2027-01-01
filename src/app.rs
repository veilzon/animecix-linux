use adw::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use crate::api::{self, Client, Episode, Title};
use crate::covers::CoverManager;

use crate::ui::components;
use crate::ui::episodes_view;
use crate::ui::operation_stack::{OperationStack, OperationState};
use crate::ui::views;
use crate::watch_party::types::{ContentKind, RoomContent};

mod assistant;
mod pages;
mod playback;
pub(crate) mod player;
pub(crate) mod room;

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Welcome,
    Home,
    Favs,
    Marathon,
    History,
    Stats,
    Settings,
    Search,
    Downloads,
    Kesfet,
    Calendar,
    News,
    Episodes {
        title: Title,
        eps: Vec<Episode>,
    },
    Movie {
        title: Title,
        eps: Vec<Episode>,
    },
    /// Uygulama içi gömülü oynatıcı sayfası.
    Player {
        title: Title,
        ep: Episode,
    },
    /// Hesap sayfası (giriş formu / profil).
    Account,
    /// Gerçek sayfa değil: sidebar satırı direkt kısayol penceresini açar.
    Shortcuts,
}

/// Gezinme geçmişi üst sınırı: uzun oturumlarda bölüm listelerinin
/// sınırsız klonlanmasını önler.
const MAX_PAGE_HISTORY: usize = 30;
fn push_page_history(st: &mut Vec<Page>, page: Page) {
    if st.last() == Some(&page) {
        return;
    }
    st.push(page);
    if st.len() > MAX_PAGE_HISTORY {
        st.remove(0);
    }
}

/// Çözüm paketi: oynatma adayları + video öncesi çözülmüş atlama planı.
pub struct PlaySources {
    pub candidates: Vec<String>,
    pub fast_embeds: Vec<String>,
    pub fallback_embeds: Vec<String>,
    /// Her `candidates` URL'sinin ait olduğu fansub/çeviri adı (varsa).
    pub labels: Vec<String>,
    /// Her `fallback_embeds` URL'sinin ait olduğu fansub/çeviri adı.
    pub fallback_labels: Vec<String>,
    /// Seçilebilir tüm çeviriler (seçili + diğerleri).
    pub fansubs: Vec<api::FansubInfo>,
    /// Şu an oynayan çevirinin template id'si.
    pub fansub_id: i64,
    pub plan: Option<crate::skip::SkipPlan>,
}

/// Oynatma açılış satırına gönderilen olaylar (yalnızca ana iş parçacığı işler).
pub(crate) enum PlayEvent {
    DismissOpening(u64),
    Info(u64, String),
    Failed(u64, String),
    Closed(u64),
}

/// Oynatma sonunda açılış satırının terminal durumu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlayTerminal {
    Done,
    Failed,
}

pub(crate) fn play_terminal(ever_media: bool) -> PlayTerminal {
    if ever_media {
        PlayTerminal::Done
    } else {
        PlayTerminal::Failed
    }
}

/// 10 saniyelik açılış minimumu için kalan süre; süre dolduysa `None`.
pub(crate) fn opening_finish_delay(elapsed: std::time::Duration) -> Option<std::time::Duration> {
    let minimum = std::time::Duration::from_secs(10);
    if elapsed < minimum {
        Some(minimum - elapsed)
    } else {
        None
    }
}

pub enum Msg {
    Cats(Result<Vec<api::Category>, String>),
    Clips(Result<Vec<api::Clip>, String>),
    Search(Result<Vec<Title>, String>),
    News(u32, Result<(Vec<api::NewsItem>, usize, u32), String>),
    Calendar(Result<Vec<api::CalendarDay>, String>),
    FollowEpisodes(Result<Vec<crate::follow_store::CalendarRow>, String>),
    Discover(Result<(Vec<Title>, usize, u32), String>),
    Eps(u64, Title, Result<Vec<Episode>, String>, bool),
    Play(Title, Episode, Result<PlaySources, String>),
    NextEp(Title, Result<Episode, String>),
    FansubsLoaded {
        title: Title,
        ep: Episode,
        fansubs: Result<Vec<api::FansubInfo>, String>,
        default_template: Option<i64>,
    },
    DlLists {
        title: Title,
        quality: String,
        items: Vec<(Episode, Vec<api::FansubInfo>)>,
        is_single: bool,
    },
    DlBatchResolved(Vec<crate::download::DownloadRecord>, Vec<String>, bool),
    PlayQualities {
        title: Title,
        ep: Episode,
        fs: api::FansubInfo,
        rest: Vec<api::FansubInfo>,
        quals: Result<Vec<crate::play_quality::PlayQuality>, String>,
    },
}

#[derive(Clone)]
pub(crate) struct EpisodeBar {
    pub bar: gtk::ProgressBar,
    pub label: gtk::Label,
    pub watched: Rc<RefCell<bool>>,
}

pub(crate) fn fmt_ep_time(s: f64) -> String {
    let s = s as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub(crate) fn episode_bar_display(watched: bool, pos: f64, dur: f64) -> (f64, Option<String>) {
    if watched {
        return (1.0, Some("İzlendi".to_string()));
    }
    if dur > 0.0 && pos > 1.0 {
        (
            (pos / dur).clamp(0.0, 1.0),
            Some(format!("{} / {}", fmt_ep_time(pos), fmt_ep_time(dur))),
        )
    } else {
        (0.0, None)
    }
}

#[derive(Clone)]
pub struct RoomSidebar {
    pub btn: gtk::Button,
    pub lbl: gtk::Label,
    pub badge: gtk::Label,
}

pub struct App {
    pub window: adw::ApplicationWindow,
    /// Animasyonlu temaların arka plan katmanı (statik temalarda şeffaf).
    pub animated_bg: crate::ui::animated_bg::AnimatedBackground,
    pub stack: gtk::Stack,
    pub back_btn: gtk::Button,
    pub title_label: gtk::Label,
    pub ops: OperationStack,
    /// Tek film tonu provider'ı; her sayfada yeni provider eklemeyi önler.
    pub movie_tint_css: gtk::CssProvider,
    pub client: Arc<Client>,
    pub covers: CoverManager,
    pub page_history: Rc<RefCell<Vec<Page>>>,
    pub cats: Rc<RefCell<Vec<api::Category>>>,
    pub clips: Rc<RefCell<Vec<api::Clip>>>,
    pub search_results: Rc<RefCell<Vec<Title>>>,
    pub settings: Rc<RefCell<api::Settings>>,
    pub progress: Rc<RefCell<HashMap<String, (f64, f64)>>>,
    pub progress_bars: Rc<RefCell<HashMap<String, EpisodeBar>>>,
    pub dl_rows: Rc<RefCell<HashMap<String, crate::ui::downloads_view::DlRow>>>,
    pub dl_ui: Rc<crate::ui::downloads_view::DownloadsUiState>,
    pub opening_op_id: Rc<RefCell<Option<String>>>,
    pub opening_op_shown_at: Rc<RefCell<Option<std::time::Instant>>>,
    pub play_gen: Arc<std::sync::atomic::AtomicU64>,
    /// Bölüm listesi açma nesli: geç gelen yanıt yeni sayfayı ezmesin.
    pub ep_open_gen: Rc<Cell<u64>>,
    /// Son başlatılan mpv sürecinin PID'i (0 = yok). Yeni oynatmada eskisi
    /// sonlandırılır; süreçler üst üste birikmez.
    pub current_mpv_pid: Arc<std::sync::atomic::AtomicU64>,
    /// Aktif gömülü oynatıcı (varsa).
    pub player: Rc<RefCell<Option<crate::app::player::EmbeddedPlayer>>>,
    /// Uygulama seviyesindeki birlikte izleme odası.
    pub room: Rc<RefCell<room::RoomService>>,
    pub room_panel: crate::ui::room_panel::RoomPanel,
    pub room_side: Rc<RefCell<Option<RoomSidebar>>>,
    pub room_leaving: Rc<Cell<bool>>,
    /// Gömülü oynatıcı kullanılamıyorsa kullanıcıyı bir kez uyar.
    pub embed_warned: Rc<Cell<bool>>,
    /// Kanonik App Rc'sine zayıf referans; callback döngüsünü kırar.
    pub self_weak: Rc<RefCell<Option<Weak<App>>>>,
    pub header_bar: adw::HeaderBar,
    pub sidebar_sep: gtk::Separator,
    pub home_acts: Rc<RefCell<Vec<Option<usize>>>>,
    pub dl_manager: crate::download::DownloadManager,
    /// Discord Rich Presence arka plan bağlantısı.
    pub discord_rpc: crate::discord_rpc::DiscordRpc,
    /// Discord'dan gelen, onay bekleyen katılma istekleri.
    pub discord_join_queue: Rc<RefCell<Vec<(String, String)>>>,
    /// Aynı anda tek onay penceresi açık kalsın.
    pub discord_join_open: Rc<Cell<bool>>,
    /// Bölüm hızlı-arama tuşu: sayfa başına tek controller (birikmeyi önler).
    pub ep_search_controller: Rc<RefCell<Option<gtk::EventControllerKey>>>,
    /// Yan ray: (sayfa, satır, etiket, tam ad) + daraltma durumu
    /// (Lowell137/animecix-linux SideItem birebir).
    pub sidebar_rows: Rc<RefCell<Vec<(Page, gtk::Button, gtk::Label, String)>>>,
    pub sidebar_collapsed: Rc<Cell<bool>>,
    pub sidebar_box: gtk::Box,
    /// Sidebar seçim vurgusunu satırların arkasında yüzen katman.
    pub sidebar_indicator: crate::ui::sidebar_indicator::SidebarIndicator,
    pub sidebar_layer: gtk::Overlay,
    /// Spotlight yüksekliği (pencereye göre; Lowell hero_h_for_window).
    pub hero_h: Rc<Cell<i32>>,
    /// Ev görünümü kirlendi mi? (view-cache geçersizleme bayrağı)
    pub home_dirty: Rc<Cell<bool>>,
    /// Layout değişiminde sayfa rebuild'ini debounce eden nesil sayacı.
    pub layout_rebuild_gen: Rc<Cell<u64>>,
    /// Raf kart boyu + sütun sayısı (kuantum responsive).
    pub card_w: Rc<Cell<i32>>,
    pub grid_cols: Rc<Cell<u32>>,
    /// Haberler önbelleği: (öğeler, toplam, son_sayfa) + istenen sayfa.
    pub news: Rc<RefCell<Option<(Vec<api::NewsItem>, usize, u32)>>>,
    pub news_page: Rc<Cell<u32>>,
    /// Takvim önbelleği.
    pub calendar: Rc<RefCell<Option<Vec<api::CalendarDay>>>>,
    /// Takvim arama sorgusu (sayfa yeniden kurulunca korunur).
    pub calendar_query: Rc<RefCell<String>>,
    /// GUI penceresi aktifken tutulan flock (daemon çift bildirim yapmasın).
    pub gui_active_lock: Rc<RefCell<Option<crate::follow_store::FileLock>>>,
    /// Takip için bölüm listesinin son denetim zamanı.
    pub follow_last_fetch: Rc<Cell<u64>>,
    /// "Şimdi Kontrol Et" sonucu bekleniyor mu?
    pub follow_refresh_pending: Rc<Cell<bool>>,
    /// Bozuk takip dosyası uyarısı bu oturumda gösterildi mi?
    pub follow_warned: Rc<Cell<bool>>,
    /// Keşfet filtresi + sonuç önbelleği: (öğeler, toplam, son_sayfa).
    pub discover_filter: Rc<RefCell<api::DiscoverFilter>>,
    pub discover: Rc<RefCell<Option<(Vec<Title>, usize, u32)>>>,
    /// Sunucu geçmişi (sessiz senkronla dolar; devam/geçmiş birleşir).
    pub server_history: Rc<RefCell<Vec<crate::api::ServerEntry>>>,
    /// Arayüz ölçeği CSS sağlayıcısı (sürekli 100-125 değeri; kalıcı).
    pub scale_css: gtk::CssProvider,
    /// AI komut paleti ve istek nesli.
    pub assistant_palette: Rc<RefCell<Option<Rc<crate::ui::assistant::Palette>>>>,
    pub assistant_gen: Rc<Cell<u64>>,
    pub assistant_cancel: Rc<RefCell<Option<Arc<std::sync::atomic::AtomicBool>>>>,
    pub assistant_history: Rc<RefCell<Vec<serde_json::Value>>>,
    pub assistant_btn: gtk::Button,
}

/// Spotlight seçimi (saf): havuzdan slot_count başlık. Şimdilik karıştır +
/// ilk N; algoritma değişince sadece bu fonksiyonun içi değişir.
fn pick_spotlight(pool: &[Title], slot_count: usize, seed: u64) -> Vec<Title> {
    let mut idx: Vec<usize> = (0..pool.len()).collect();
    // Basit LCG shuffle (harici crate yok).
    let mut s = seed | 1;
    for i in (1..idx.len()).rev() {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let j = (s >> 33) as usize % (i + 1);
        idx.swap(i, j);
    }
    idx.into_iter()
        .take(slot_count)
        .map(|i| pool[i].clone())
        .collect()
}

/// Oturum tohumu bir kez: her açılışta farklı sıra, oturum boyu sabit
/// (yeniden kurulumlarda hero zıplamaz).
fn spot_seed() -> u64 {
    static SPOT_SEED: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *SPOT_SEED.get_or_init(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e3779b9)
    })
}
/// Hero havuzu: tüm kategorilerden birleşik + id-dedup + görselli.
/// Sıralama: rating ≥7 bonus, son 15 yıl öne (eskiler elenmez, arkaya).
/// Bölüm filtresi (yumuşak): kesin-boş anime (`episode_count == Some(0)`)
/// elenir; bilinmeyen (None) arkaya itilir, filmler muaf tutulur.
/// Karıştırma `pick_spotlight`'ta; havuz darsa bile boş dönmez.
/// Gerçek oynatılabilirlik arka-plan `episodes()` ön-kontrolüyle netleşir
/// (`build_spotlight_async`); burası yalnız ucuz eleme yapar.
fn hero_pool(cats: &[api::Category]) -> Vec<Title> {
    use std::collections::HashSet;
    let mut seen = HashSet::new();
    let mut scored: Vec<(i64, Title)> = Vec::new();
    for cat in cats {
        for t in &cat.items {
            if !seen.insert(t.id) {
                continue;
            }
            if t.backdrop.is_none() && t.poster.is_none() {
                continue;
            }
            let is_movie = t.is_movie();
            if !is_movie && t.episode_count == Some(0) {
                continue;
            }
            let mut score = 0i64;
            if t.rating.unwrap_or(0.0) >= 7.0 {
                score += 100;
            }
            match t.year {
                Some(y) if y >= 2011 => score += 50,
                None => score -= 10,
                _ => {}
            }
            if !is_movie && t.episode_count.is_none() {
                score -= 30;
            }
            scored.push((score, t.clone()));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|(_, t)| t).collect()
}

/// Geri-dönüş geçiş bayrağı (switch içinde tüketilir).
static BACK_ANIM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// İnternet durumu önbelleği (60sn TTL). İlk boyama asla bloklamaz:
/// soğukken iyimser (çevrimiçi) çizilir, gerçek kontrol `App::new`
/// sonundaki warmer thread ile yapılıp rozet tazelenir.
fn internet_cache() -> &'static std::sync::Mutex<(
    Option<std::time::Instant>,
    Option<crate::api::InternetStatus>,
)> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<
        Mutex<(
            Option<std::time::Instant>,
            Option<crate::api::InternetStatus>,
        )>,
    > = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new((None, None)))
}

/// Taze önbellek varsa klonu (yoksa None; ağa dokunmaz).
fn internet_cached() -> Option<crate::api::InternetStatus> {
    let guard = internet_cache().lock().ok()?;
    let (at, st) = (&guard.0, &guard.1);
    match (at, st) {
        (Some(at), Some(st)) if at.elapsed() < std::time::Duration::from_secs(60) => {
            Some(st.clone())
        }
        _ => None,
    }
}

fn store_internet_status(st: crate::api::InternetStatus) {
    if let Ok(mut guard) = internet_cache().lock() {
        *guard = (Some(std::time::Instant::now()), Some(st));
    }
}

/// Önbellek taze mi? (ilk boyama kararı; ağa dokunmaz).
fn internet_cache_fresh() -> bool {
    internet_cached().is_some()
}

pub(crate) fn resolve_upscale_shader(name: &str) -> Option<String> {
    use std::sync::Mutex;
    use std::sync::OnceLock;

    // Embedded shader içeriği (binary'ye gömülü, AppImage extract'ten bağımsız).
    fn embedded(name: &str) -> Option<&'static str> {
        match name {
            "Anime4K_Upscale_CNN_x2_M.glsl" => Some(include_str!(
                "../assets/upscale/Anime4K_Upscale_CNN_x2_M.glsl"
            )),
            "Anime4K_Upscale_CNN_x2_UL.glsl" => Some(include_str!(
                "../assets/upscale/Anime4K_Upscale_CNN_x2_UL.glsl"
            )),
            "Anime4K_Upscale_DTD_x2.glsl" => Some(include_str!(
                "../assets/upscale/Anime4K_Upscale_DTD_x2.glsl"
            )),
            "Anime4K_Upscale_Original_x2.glsl" => Some(include_str!(
                "../assets/upscale/Anime4K_Upscale_Original_x2.glsl"
            )),
            _ => None,
        }
    }

    // Her isim için sadece bir kez temp'e yaz.
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(p) = cache.lock().unwrap().get(name).cloned() {
        if std::path::Path::new(&p).exists() {
            return Some(p);
        }
    }

    // Gömülü içeriği temp'e yaz.
    if let Some(src) = embedded(name) {
        let dir = std::env::temp_dir().join("animecix-upscale");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(name);
        if std::fs::write(&path, src).is_ok() {
            let p = path.to_string_lossy().into_owned();
            cache.lock().unwrap().insert(name.to_string(), p.clone());
            return Some(p);
        }
    }

    // Fallback: disk üzerinde ara (dev/Flatpak/sistem kurulumları için).
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(ad) = std::env::var("APPDIR") {
        if !ad.is_empty() {
            candidates.push(
                std::path::Path::new(&ad)
                    .join("usr/share/animecix/assets/upscale")
                    .join(name),
            );
        }
    }
    if std::path::Path::new("/app").exists() {
        candidates.push(std::path::PathBuf::from("/app/share/animecix/assets/upscale").join(name));
    }
    candidates.push(std::path::PathBuf::from("/usr/share/animecix/assets/upscale").join(name));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("usr/share/animecix/assets/upscale").join(name));
            candidates.push(parent.join("assets/upscale").join(name));
            candidates.push(parent.join("../../assets/upscale").join(name));
        }
    }
    candidates
        .into_iter()
        .find(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned())
}

/// İndirilenler kaydırma konumunu geri yükler. Yerleşim (allocate) henüz
/// bitmemişse (üst-sınır 0) en fazla 3 idle denemesi yapar.
fn restore_downloads_scroll(stack: gtk::Stack, value: f64, attempt: u8) {
    glib::idle_add_local_once(move || {
        let mut retry = false;
        if let Some(w) = stack.child_by_name("downloads") {
            if let Ok(s) = w.downcast::<gtk::ScrolledWindow>() {
                let adj = s.vadjustment();
                if adj.upper() <= 0.0 && attempt < 3 {
                    retry = true;
                } else {
                    let max = (adj.upper() - adj.page_size()).max(0.0);
                    adj.set_value(value.min(max));
                }
            }
        }
        if retry {
            restore_downloads_scroll(stack.clone(), value, attempt + 1);
        }
    });
}

/// Raf başlığı + pager (ev/devam ortak; Lowell pager_head uyarlaması).
/// Dönen `wire` FlowBox'a bağlanır: görünürlük penceresi + sayaç + oklar.
fn build_shelf_pager(
    title: &str,
    total: usize,
    per: usize,
    render: Rc<dyn Fn(&gtk::FlowBox, usize)>,
) -> (gtk::Box, Rc<dyn Fn(&gtk::FlowBox)>) {
    let per = per.max(1);
    let pages = total.div_ceil(per).max(1);
    let page = Rc::new(Cell::new(0usize));
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let shelf_title = gtk::Label::new(Some(title));
    shelf_title.add_css_class("shelf-title");
    shelf_title.set_xalign(0.0);
    shelf_title.set_hexpand(true);
    shelf_title.set_margin_start(4);
    head.append(&shelf_title);
    let counter = gtk::Label::new(None);
    counter.add_css_class("dim-label");
    counter.set_valign(gtk::Align::Center);
    head.append(&counter);
    let prev_btn = gtk::Button::from_icon_name("go-previous-symbolic");
    prev_btn.add_css_class("flat");
    prev_btn.add_css_class("circular");
    let next_btn = gtk::Button::from_icon_name("go-next-symbolic");
    next_btn.add_css_class("flat");
    next_btn.add_css_class("circular");
    head.append(&prev_btn);
    head.append(&next_btn);
    let slot: Rc<RefCell<Option<gtk::FlowBox>>> = Rc::new(RefCell::new(None));
    let apply = {
        let counter = counter.clone();
        let prev_btn = prev_btn.clone();
        let next_btn = next_btn.clone();
        let page = page.clone();
        let slot = slot.clone();
        let render = render.clone();
        Rc::new(move || {
            let Some(flow) = slot.borrow().clone() else {
                return;
            };
            let p = page.get().min(pages.saturating_sub(1));
            page.set(p);
            // Yalnızca görünen sayfanın kartlarını tut: gizli sayfa
            // widget'ları ve dokuları bellekte kalmasın.
            while let Some(ch) = flow.first_child() {
                flow.remove(&ch);
            }
            let start = p * per;
            let end = (start + per).min(total);
            for i in start..end {
                render(&flow, i);
            }
            let a = if total == 0 { 0 } else { p * per + 1 };
            let b = ((p + 1) * per).min(total);
            counter.set_text(&format!("{a}–{b} / {total}"));
            prev_btn.set_sensitive(p > 0);
            next_btn.set_sensitive(p + 1 < pages);
        })
    };
    {
        let apply_p = apply.clone();
        let page_p = page.clone();
        prev_btn.connect_clicked(move |_| {
            page_p.set(page_p.get().saturating_sub(1));
            apply_p();
        });
    }
    {
        let apply_n = apply.clone();
        let page_p = page.clone();
        next_btn.connect_clicked(move |_| {
            page_p.set(page_p.get() + 1);
            apply_n();
        });
    }
    // Tek sayfada oklar gizlenir.
    if pages <= 1 {
        prev_btn.set_visible(false);
        next_btn.set_visible(false);
        counter.set_visible(false);
    }
    let wire = {
        let slot = slot.clone();
        let apply = apply.clone();
        Rc::new(move |flow: &gtk::FlowBox| {
            *slot.borrow_mut() = Some(flow.clone());
            apply();
        })
    };
    (head, wire)
}

impl App {
    pub fn new(app: &adw::Application) -> Rc<Self> {
        let client = Arc::new(Client::new());

        // Açılışta state TEK kez okunur (hydrate pahalı olabilir; iki ayrı
        // load_state çağrısı maliyeti ikiye katlardı).
        let init_state = client.load_state();
        let _welcome_seen = init_state.welcome_seen;
        let init_progress = init_state.progress;

        {
            // Yalnızca TLS/CF ısıtması: ana sayfa verisini `fetch_home`
            // çekiyor; burada ikinci kez istemek soğuk açılışı yavaşlatıyordu.
            let cl = client.clone();
            std::thread::spawn(move || cl.warmup());
        }
        let welcome_seen = init_state.welcome_seen;

        let header = adw::HeaderBar::new();
        let title_label = gtk::Label::new(Some("AnimeciX"));
        title_label.add_css_class("title-2");
        title_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title_label.set_max_width_chars(28);
        header.set_title_widget(Some(&title_label));

        let back_btn = gtk::Button::with_label("‹ Geri");
        back_btn.add_css_class("flat");
        back_btn.set_tooltip_text(Some("Geri"));
        back_btn.set_visible(false);
        header.pack_start(&back_btn);

        let assistant_btn = gtk::Button::with_label("Komut");
        assistant_btn.add_css_class("flat");
        assistant_btn.add_css_class("pill");
        assistant_btn.set_tooltip_text(Some("Komut (Ctrl+K)"));
        header.pack_end(&assistant_btn);

        // Sayfalar butonu App::new sonunda (goto kablosu Rc gerektirir) eklenir.

        let main_stack = gtk::Stack::new();
        main_stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
        main_stack.set_transition_duration(220);
        main_stack.set_vexpand(true);
        main_stack.set_hexpand(true);

        // Yan ray kabuğu (satırlar App::new sonunda dolar; Lowell uyarlaması).
        let sidebar_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        sidebar_box.add_css_class("side-rail");
        sidebar_box.set_margin_top(8);
        sidebar_box.set_margin_bottom(8);
        sidebar_box.set_margin_start(8);
        sidebar_box.set_margin_end(10);
        sidebar_box.set_valign(gtk::Align::Fill);
        sidebar_box.set_vexpand(true);
        sidebar_box.set_halign(gtk::Align::Start);
        sidebar_box.set_hexpand(false);
        sidebar_box.set_width_request(164);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.set_hexpand(true);
        content.append(&header);
        content.append(&main_stack);
        let sidebar_indicator = crate::ui::sidebar_indicator::SidebarIndicator::new();
        let sidebar_layer = gtk::Overlay::new();
        sidebar_layer.set_vexpand(true);
        sidebar_layer.set_valign(gtk::Align::Fill);
        sidebar_layer.set_halign(gtk::Align::Start);
        sidebar_layer.set_hexpand(false);
        sidebar_layer.set_child(Some(sidebar_indicator.widget()));
        sidebar_layer.add_overlay(&sidebar_box);
        sidebar_layer.set_measure_overlay(&sidebar_box, true);
        let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        body.append(&sidebar_layer);
        let sidebar_sep = gtk::Separator::new(gtk::Orientation::Vertical);
        body.append(&sidebar_sep);
        body.append(&content);

        let ops = OperationStack::new();

        let animated_bg = crate::ui::animated_bg::AnimatedBackground::new();
        let body_layer = gtk::Overlay::new();
        body_layer.set_child(Some(animated_bg.widget()));
        body_layer.add_overlay(&body);
        body_layer.set_measure_overlay(&body, true);

        let root_overlay = gtk::Overlay::new();
        root_overlay.set_child(Some(&body_layer));
        root_overlay.add_overlay(ops.widget());
        let room_panel = crate::ui::room_panel::RoomPanel::build(&root_overlay);

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("AnimeciX")
            .default_width(1280)
            .default_height(800)
            .content(&root_overlay)
            .build();
        crate::ui::room_panel::install(&window);
        let initial_page = if welcome_seen {
            Page::Home
        } else {
            Page::Welcome
        };

        let covers = CoverManager::new(client.clone());

        let movie_tint_css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &gtk::prelude::WidgetExt::display(&window),
            &movie_tint_css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        let initial_settings = client.load_settings();
        let (dl_tx, dl_rx) = std::sync::mpsc::channel::<crate::download::UiEvent>();
        let dl_manager =
            crate::download::DownloadManager::new(crate::download::queue_file_path(), dl_tx);
        // Kayıtlı paralellik açılışta motora işlenir (eski dosya → 1).
        dl_manager.set_max_parallel(initial_settings.max_parallel_downloads as usize);
        let discord_rpc =
            crate::discord_rpc::DiscordRpc::start(crate::discord_rpc::DiscordConfig {
                enabled: initial_settings.discord_rpc_enabled,
                socket: initial_settings.discord_rpc_socket.clone(),
            });

        let initial_metrics = crate::layout::initial_metrics();
        let app_inst = Rc::new(Self {
            window,
            animated_bg,
            stack: main_stack,
            back_btn,
            title_label,
            ops,
            movie_tint_css,
            client: client.clone(),
            covers,
            page_history: Rc::new(RefCell::new(vec![initial_page.clone()])),
            cats: Rc::new(RefCell::new(Vec::new())),
            clips: Rc::new(RefCell::new(Vec::new())),
            search_results: Rc::new(RefCell::new(Vec::new())),
            settings: Rc::new(RefCell::new(initial_settings)),
            progress: Rc::new(RefCell::new(init_progress)),
            progress_bars: Rc::new(RefCell::new(HashMap::new())),
            dl_rows: Rc::new(RefCell::new(HashMap::new())),
            dl_ui: Rc::new(crate::ui::downloads_view::DownloadsUiState::default()),
            opening_op_id: Rc::new(RefCell::new(None)),
            opening_op_shown_at: Rc::new(RefCell::new(None)),
            play_gen: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            ep_open_gen: Rc::new(Cell::new(0)),
            current_mpv_pid: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            player: Rc::new(RefCell::new(None)),
            room: Rc::new(RefCell::new(room::RoomService::default())),
            room_panel,
            room_side: Rc::new(RefCell::new(None)),
            room_leaving: Rc::new(Cell::new(false)),
            embed_warned: Rc::new(Cell::new(false)),
            self_weak: Rc::new(RefCell::new(None)),
            header_bar: header.clone(),
            sidebar_sep: sidebar_sep.clone(),
            home_acts: Rc::new(RefCell::new(Vec::new())),
            dl_manager,
            discord_rpc,
            discord_join_queue: Rc::new(RefCell::new(Vec::new())),
            discord_join_open: Rc::new(Cell::new(false)),
            ep_search_controller: Rc::new(RefCell::new(None)),
            sidebar_rows: Rc::new(RefCell::new(Vec::new())),
            sidebar_collapsed: Rc::new(Cell::new(false)),
            sidebar_box,
            sidebar_indicator,
            sidebar_layer,
            hero_h: Rc::new(Cell::new(initial_metrics.hero_h)),
            home_dirty: Rc::new(Cell::new(true)),
            layout_rebuild_gen: Rc::new(Cell::new(0)),
            card_w: Rc::new(Cell::new(initial_metrics.card_w)),
            grid_cols: Rc::new(Cell::new(initial_metrics.grid_cols)),
            news: Rc::new(RefCell::new(None)),
            news_page: Rc::new(Cell::new(1)),
            calendar: Rc::new(RefCell::new(None)),
            calendar_query: Rc::new(RefCell::new(String::new())),
            gui_active_lock: Rc::new(RefCell::new(None)),
            follow_last_fetch: Rc::new(Cell::new(0)),
            follow_refresh_pending: Rc::new(Cell::new(false)),
            follow_warned: Rc::new(Cell::new(false)),
            discover_filter: Rc::new(RefCell::new(api::DiscoverFilter {
                page: 1,
                ..Default::default()
            })),
            discover: Rc::new(RefCell::new(None)),
            server_history: Rc::new(RefCell::new(Vec::new())),
            scale_css: Self::make_scale_css(),
            assistant_palette: Rc::new(RefCell::new(None)),
            assistant_gen: Rc::new(Cell::new(0)),
            assistant_cancel: Rc::new(RefCell::new(None)),
            assistant_history: Rc::new(RefCell::new(vec![crate::assistant::system_message()])),
            assistant_btn,
        });
        *app_inst.self_weak.borrow_mut() = Some(Rc::downgrade(&app_inst));
        {
            // Yan ray satırları (Lowell sidebar uyarlaması).
            let pages: [(Page, &str, &str); 11] = [
                (Page::Home, "go-home-symbolic", "Ana Sayfa"),
                (Page::Kesfet, "view-grid-symbolic", "Keşfet"),
                (Page::Favs, "starred-symbolic", "Favoriler"),
                (
                    Page::Marathon,
                    "media-playlist-consecutive-symbolic",
                    "Maraton",
                ),
                (Page::History, "document-open-recent-symbolic", "Geçmiş"),
                (Page::Stats, "office-chart-bar-symbolic", "İstatistikler"),
                (Page::Calendar, "x-office-calendar-symbolic", "Takvim"),
                (Page::News, "view-list-symbolic", "Haberler"),
                (Page::Downloads, "folder-download-symbolic", "İndirilenler"),
                (Page::Settings, "emblem-system-symbolic", "Ayarlar"),
                (Page::Shortcuts, "input-keyboard-symbolic", "Kısayollar"),
            ];
            // Satır kurucu: Hesap satırı da buradan geçer (Daralt üstü).
            let add_row = |p: Page, icon: &str, name: &str| {
                // Satır yapısı Lowell side_row birebir (marjlar iç kutuda).
                let btn = gtk::Button::new();
                btn.add_css_class("flat");
                btn.add_css_class("side-row");
                btn.set_tooltip_text(Some(name));
                btn.set_halign(gtk::Align::Fill);
                let inner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                inner.set_margin_top(6);
                inner.set_margin_bottom(6);
                inner.set_margin_start(10);
                inner.set_margin_end(10);
                let img = gtk::Image::from_icon_name(icon);
                img.set_valign(gtk::Align::Center);
                inner.append(&img);
                let lbl = gtk::Label::new(Some(name));
                lbl.set_xalign(0.0);
                lbl.set_hexpand(true);
                inner.append(&lbl);
                btn.set_child(Some(&inner));
                let inst = app_inst.clone_ref();
                let pp = p.clone();
                if pp == Page::Shortcuts {
                    // Sayfa değil: direkt kısayol penceresi (tarihçeye yazılmaz).
                    btn.connect_clicked(move |_| {
                        let s = inst.settings.borrow();
                        crate::ui::shortcuts::present(
                            &inst.window,
                            &s.search_shortcut,
                            &s.quick_search_shortcut,
                            s.quick_search_enabled,
                            &s.assistant_shortcut,
                        );
                    });
                } else {
                    btn.connect_clicked(move |_| {
                        inst.open_data_page(&pp);
                    });
                }
                app_inst.sidebar_box.append(&btn);
                app_inst
                    .sidebar_rows
                    .borrow_mut()
                    .push((p, btn, lbl, name.to_string()));
            };
            for (p, icon, name) in pages {
                add_row(p, icon, name);
            }
            // Birlikte İzle: sayfa değil; sağdaki oda panelini açar.
            let room_btn = gtk::Button::new();
            room_btn.add_css_class("flat");
            room_btn.add_css_class("side-row");
            room_btn.set_tooltip_text(Some("Birlikte İzle"));
            room_btn.set_halign(gtk::Align::Fill);
            let room_inner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            room_inner.set_margin_top(6);
            room_inner.set_margin_bottom(6);
            room_inner.set_margin_start(10);
            room_inner.set_margin_end(10);
            let room_img = gtk::Image::from_icon_name("system-users-symbolic");
            room_img.set_valign(gtk::Align::Center);
            room_inner.append(&room_img);
            let room_lbl = gtk::Label::new(Some("Birlikte İzle"));
            room_lbl.set_xalign(0.0);
            room_lbl.set_hexpand(true);
            room_inner.append(&room_lbl);
            let room_badge = gtk::Label::new(Some("●"));
            room_badge.add_css_class("room-badge");
            room_badge.set_visible(false);
            room_badge.set_can_target(false);
            room_inner.append(&room_badge);
            room_btn.set_child(Some(&room_inner));
            {
                let inst = app_inst.clone_ref();
                room_btn.connect_clicked(move |_| inst.toggle_room_panel());
            }
            app_inst.sidebar_box.append(&room_btn);
            *app_inst.room_side.borrow_mut() = Some(RoomSidebar {
                btn: room_btn,
                lbl: room_lbl,
                badge: room_badge,
            });
            let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            spacer.set_hexpand(false);
            app_inst.sidebar_box.append(&spacer);
            // Hesap satırı bu derlemede yok (yerel mod).
            // Daraltma satırı: diğer satırlarla aynı yapıda (hizalama otomatik).
            let collapse_btn = gtk::Button::new();
            collapse_btn.add_css_class("flat");
            collapse_btn.add_css_class("side-row");
            collapse_btn.set_tooltip_text(Some("Yan menüyü daralt/genişlet"));
            collapse_btn.set_halign(gtk::Align::Fill);
            let collapse_inner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            collapse_inner.set_margin_top(6);
            collapse_inner.set_margin_bottom(6);
            collapse_inner.set_margin_start(10);
            collapse_inner.set_margin_end(10);
            let collapse_img = gtk::Image::from_icon_name("go-previous-symbolic");
            collapse_img.set_valign(gtk::Align::Center);
            collapse_inner.append(&collapse_img);
            let collapse_lbl = gtk::Label::new(Some("Daralt"));
            collapse_lbl.set_xalign(0.0);
            collapse_lbl.set_hexpand(true);
            collapse_inner.append(&collapse_lbl);
            collapse_btn.set_child(Some(&collapse_inner));
            {
                let inst = app_inst.clone_ref();
                let collapse_lbl_c = collapse_lbl.clone();
                let collapse_img_c = collapse_img.clone();
                let collapse_btn_c = collapse_btn.clone();
                let collapse_inner_c = collapse_inner.clone();
                collapse_btn.connect_clicked(move |_| {
                    let now = !inst.sidebar_collapsed.get();
                    inst.sidebar_collapsed.set(now);
                    inst.apply_sidebar_collapsed();
                    // Daralt satırı da aynı dock disiplinine girer.
                    if now {
                        collapse_btn_c.add_css_class("side-dock");
                    } else {
                        collapse_btn_c.remove_css_class("side-dock");
                    }
                    collapse_lbl_c.set_visible(!now);
                    collapse_inner_c.set_spacing(if now { 0 } else { 10 });
                    // Geniş modda Fill'e dönülür (koşulsuz Center, Daralt
                    // satırını ortada takılı bırakıyordu).
                    collapse_inner_c.set_halign(if now {
                        gtk::Align::Center
                    } else {
                        gtk::Align::Fill
                    });
                    collapse_inner_c.set_margin_start(if now { 0 } else { 10 });
                    collapse_inner_c.set_margin_end(if now { 0 } else { 10 });
                    collapse_inner_c.set_margin_top(6);
                    collapse_inner_c.set_margin_bottom(6);
                    collapse_img_c.set_pixel_size(if now { 18 } else { -1 });
                    collapse_img_c.set_halign(if now {
                        gtk::Align::Center
                    } else {
                        gtk::Align::Fill
                    });
                    if !now {
                        collapse_btn_c.set_tooltip_text(Some("Yan menüyü daralt/genişlet"));
                    }
                    collapse_lbl_c.set_text(if now { "Genişlet" } else { "Daralt" });
                    collapse_img_c.set_icon_name(if now {
                        Some("go-next-symbolic")
                    } else {
                        Some("go-previous-symbolic")
                    });
                });
            }
            app_inst.sidebar_box.append(&collapse_btn);
            app_inst.apply_sidebar_collapsed();
            app_inst.update_sidebar_account();
        }
        {
            // Aicix init deferred to Aşama 2
        }

        app_inst.chain_signals();
        app_inst.apply_ui_scale();
        crate::theme::set_keyboard_focus_ring(app_inst.settings.borrow().keyboard_focus_ring);
        app_inst.apply_theme_now(&app_inst.settings.borrow().theme);
        app_inst.wire_room_ui();
        {
            // İndirme pompası: kuyruk olaylarını arayüze taşır.
            let pump = app_inst.clone_ref();
            let pump_rm = pump.remove_hint_cb();
            let pump_play: Rc<dyn Fn(crate::download::DownloadRecord)> = {
                let pump = pump.clone_ref();
                Rc::new(move |rec| pump.play_local(&rec))
            };
            let rx = std::sync::Arc::new(std::sync::Mutex::new(dl_rx));
            glib::timeout_add_local(std::time::Duration::from_millis(1500), move || {
                pump.ops.tick();
                let mut progress_dirty = false;
                let mut struct_dirty = false;
                loop {
                    let ev = rx.lock().unwrap().try_recv();
                    match ev {
                        Ok(crate::download::UiEvent::Tick) => progress_dirty = true,
                        Ok(crate::download::UiEvent::Changed) => struct_dirty = true,
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                    }
                }
                if pump.stack.visible_child_name().as_deref() == Some("downloads") {
                    if struct_dirty {
                        // Kayıt ID seti değişmediyse (duraklat/devam/hata/bitiş)
                        // tam rebuild yok: satırlar yerinde tazelenir, kaydırma yaşar.
                        let items = pump.dl_manager.snapshot();
                        let same_ids = {
                            let rows = pump.dl_rows.borrow();
                            rows.len() == items.len()
                                && items.iter().all(|r| rows.contains_key(&r.id))
                        };
                        if same_ids {
                            let rows = pump.dl_rows.borrow();
                            for rec in &items {
                                if let Some(row) = rows.get(&rec.id) {
                                    crate::ui::downloads_view::DownloadsView::refresh_row(
                                        row,
                                        rec,
                                        &pump.dl_manager,
                                        &pump_rm,
                                        &pump_play,
                                    );
                                }
                            }
                        } else {
                            // Ekle/kaldır var: kaydırma konumunu koruyarak yeniden kur.
                            let saved = pump
                                .stack
                                .child_by_name("downloads")
                                .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                                .map(|s| s.vadjustment().value());
                            pump.show_page(&Page::Downloads);
                            if let Some(v) = saved {
                                restore_downloads_scroll(pump.stack.clone(), v, 0);
                            }
                        }
                    } else if progress_dirty {
                        // Yerinde güncelle: yeniden kurulum yok, kaydırma oynamaz.
                        let items = pump.dl_manager.snapshot();
                        let rows = pump.dl_rows.borrow();
                        for rec in &items {
                            if let Some(row) = rows.get(&rec.id) {
                                crate::ui::downloads_view::DownloadsView::refresh_progress(
                                    row,
                                    rec,
                                    &pump.dl_manager,
                                );
                            }
                        }
                    }
                }
                glib::ControlFlow::Continue
            });
        }
        crate::layout::install(&app_inst);
        app_inst.show_page(&initial_page);
        if welcome_seen {
            app_inst.fetch_home();
        }
        // Sessiz hesap senkronu (toast/busy yok): favori + sunucu geçmişi.
        // 401'de oturum sessizce düşer, sidebar tazelenir.
        app_inst.silent_sync();
        // İnternet rozeti ilk boyamada bekletmesin: cache soğuksa iyimser
        // çiz (çevrimiçi varsay); gerçek kontrol arka planda yapılıp
        // bitince ana sayfa tazelenir.
        if !internet_cache_fresh() {
            app_inst.refresh_internet_status();
        }
        {
            let rpc_close = app_inst.discord_rpc.clone();
            let player_close = app_inst.player.clone();
            let room_close = app_inst.room.clone();
            app_inst.window.connect_close_request(move |_| {
                {
                    let mut room = room_close.borrow_mut();
                    if room.is_host() && room.content.kind == ContentKind::Watching {
                        room.publish_content(RoomContent::stopped());
                    }
                }
                if let Some(p) = player_close.borrow_mut().take() {
                    p.shutdown();
                }
                rpc_close.shutdown();
                glib::Propagation::Proceed
            });
        }
        app_inst.apply_goto_arg();
        app_inst.start_follow_watch();
        app_inst
    }

    /// Temayı uygular ve animasyonlu arka plan katmanını günceller.
    fn apply_theme_now(&self, theme_id: &str) {
        crate::theme::apply_theme(&self.window, theme_id);
        self.sidebar_indicator
            .set_accent(crate::theme::accent_rgb(theme_id));
        let animation = self.settings.borrow().theme_animation;
        self.animated_bg.set_enabled(animation);
        self.animated_bg.apply_theme(theme_id);
    }

    pub fn clone_ref(&self) -> Rc<Self> {
        Rc::new(Self {
            window: self.window.clone(),
            animated_bg: self.animated_bg.clone(),
            stack: self.stack.clone(),
            back_btn: self.back_btn.clone(),
            title_label: self.title_label.clone(),
            ops: self.ops.clone(),
            movie_tint_css: self.movie_tint_css.clone(),
            client: self.client.clone(),
            covers: self.covers.clone_ref(),
            page_history: self.page_history.clone(),
            cats: self.cats.clone(),
            clips: self.clips.clone(),
            search_results: self.search_results.clone(),
            settings: self.settings.clone(),
            progress: self.progress.clone(),
            progress_bars: self.progress_bars.clone(),
            dl_rows: self.dl_rows.clone(),
            dl_ui: self.dl_ui.clone(),
            opening_op_id: self.opening_op_id.clone(),
            opening_op_shown_at: self.opening_op_shown_at.clone(),
            play_gen: self.play_gen.clone(),
            ep_open_gen: self.ep_open_gen.clone(),
            current_mpv_pid: self.current_mpv_pid.clone(),
            player: self.player.clone(),
            room: self.room.clone(),
            room_panel: self.room_panel.clone(),
            room_side: self.room_side.clone(),
            room_leaving: self.room_leaving.clone(),
            embed_warned: self.embed_warned.clone(),
            self_weak: self.self_weak.clone(),
            header_bar: self.header_bar.clone(),
            sidebar_sep: self.sidebar_sep.clone(),
            home_acts: self.home_acts.clone(),
            dl_manager: self.dl_manager.clone(),
            discord_rpc: self.discord_rpc.clone(),
            discord_join_queue: self.discord_join_queue.clone(),
            discord_join_open: self.discord_join_open.clone(),
            ep_search_controller: self.ep_search_controller.clone(),
            sidebar_rows: self.sidebar_rows.clone(),
            sidebar_collapsed: self.sidebar_collapsed.clone(),
            sidebar_box: self.sidebar_box.clone(),
            sidebar_indicator: self.sidebar_indicator.clone(),
            sidebar_layer: self.sidebar_layer.clone(),
            hero_h: self.hero_h.clone(),
            home_dirty: self.home_dirty.clone(),
            layout_rebuild_gen: self.layout_rebuild_gen.clone(),
            card_w: self.card_w.clone(),
            grid_cols: self.grid_cols.clone(),
            news: self.news.clone(),
            news_page: self.news_page.clone(),
            calendar: self.calendar.clone(),
            calendar_query: self.calendar_query.clone(),
            gui_active_lock: self.gui_active_lock.clone(),
            follow_last_fetch: self.follow_last_fetch.clone(),
            follow_refresh_pending: self.follow_refresh_pending.clone(),
            follow_warned: self.follow_warned.clone(),
            discover_filter: self.discover_filter.clone(),
            discover: self.discover.clone(),
            server_history: self.server_history.clone(),
            scale_css: self.scale_css.clone(),
            assistant_palette: self.assistant_palette.clone(),
            assistant_gen: self.assistant_gen.clone(),
            assistant_cancel: self.assistant_cancel.clone(),
            assistant_history: self.assistant_history.clone(),
            assistant_btn: self.assistant_btn.clone(),
        })
    }

    /// Ölçek sağlayıcısı: display'e bir kez takılır, değeri değişir.
    fn make_scale_css() -> gtk::CssProvider {
        let p = gtk::CssProvider::new();
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &p,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        p
    }

    fn chain_signals(&self) {
        let this = self.clone_ref();
        self.back_btn.connect_clicked(move |_| {
            this.go_back();
        });

        {
            let this_ab = self.clone_ref();
            self.assistant_btn.connect_clicked(move |_| {
                this_ab.open_assistant_palette();
            });
        }

        {
            let this = self.clone_ref();
            let settings = self.settings.clone();
            let window_c = self.window.clone();
            let key_ctrl = gtk::EventControllerKey::new();
            key_ctrl.connect_key_pressed(move |_, keyval, _, state| {
                let key_name = keyval.name().map(|s| s.to_string()).unwrap_or_default();
                let is_ctrl = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
                // F1: kısayol yardım penceresi (ayar değerlerini yansıtır).
                if key_name == "F1" {
                    let s = settings.borrow();
                    crate::ui::shortcuts::present(
                        &window_c,
                        &s.search_shortcut,
                        &s.quick_search_shortcut,
                        s.quick_search_enabled,
                        &s.assistant_shortcut,
                    );
                    return glib::Propagation::Stop;
                }
                let assistant_sc = settings.borrow().assistant_shortcut.clone();
                let is_shift = state.contains(gtk::gdk::ModifierType::SHIFT_MASK);
                if crate::assistant::shortcut_matches(&assistant_sc, &key_name, is_ctrl, is_shift) {
                    this.open_assistant_palette();
                    return glib::Propagation::Stop;
                }
                let sc = settings.borrow().search_shortcut.clone();
                let triggered = match sc.as_str() {
                    "F2" => key_name == "F2",
                    "/" => key_name == "slash" || key_name == "kp_divide",
                    _ => is_ctrl && (key_name == "s" || key_name == "S"), // Ctrl+S
                };
                if triggered {
                    this.open_search_popup();
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            });
            self.window.add_controller(key_ctrl);
        }

        {
            // Capture phase: SearchEntry/Welcome Esc'i yutamaz.
            let window_c = self.window.clone();
            let this_fs = self.clone_ref();
            let last_toggle = Rc::new(Cell::new(None::<std::time::Instant>));
            let fs_ctrl = gtk::EventControllerKey::new();
            fs_ctrl.set_propagation_phase(gtk::PropagationPhase::Capture);
            fs_ctrl.connect_key_pressed(move |_, keyval, _, _| {
                let key_name = keyval.name().map(|s| s.to_string()).unwrap_or_default();
                match key_name.as_str() {
                    "F11" => {
                        let now = std::time::Instant::now();
                        if let Some(last) = last_toggle.get() {
                            if now.duration_since(last) < std::time::Duration::from_millis(250) {
                                return glib::Propagation::Stop;
                            }
                        }
                        last_toggle.set(Some(now));
                        if window_c.is_fullscreen() {
                            window_c.unfullscreen();
                        } else {
                            window_c.fullscreen();
                        }
                        crate::layout::settle(&this_fs);
                        glib::Propagation::Stop
                    }
                    "Escape" if window_c.is_fullscreen() => {
                        window_c.unfullscreen();
                        crate::layout::settle(&this_fs);
                        glib::Propagation::Stop
                    }
                    "Escape" if window_c.is_maximized() => {
                        window_c.unmaximize();
                        crate::layout::settle(&this_fs);
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            });
            self.window.add_controller(fs_ctrl);
        }
    }

    /// Yan ray gezinmesi: farklı sayfaysa history'e ekle + göster.
    /// (Lowell sidebar uyarlaması.)
    pub fn navigate_to(&self, p: &Page) {
        {
            let mut st = self.page_history.borrow_mut();
            push_page_history(&mut st, p.clone());
        }
        self.show_page(p);
        if matches!(p, Page::Home) {
            self.fetch_home();
        }
    }

    /// Sidebar hesap satırı: girişliyken kullanıcı adı, değilse "Giriş Yap".
    pub fn update_sidebar_account(&self) {
        let logged = self.client.is_logged_in();
        let expired = self.client.auth_expired();
        let label = if expired {
            "Tekrar Giriş".to_string()
        } else {
            self.client
                .session_user()
                .map(|u| u.name)
                .unwrap_or_else(|| "Giriş Yap".to_string())
        };
        for (p, btn, lbl, full) in self.sidebar_rows.borrow_mut().iter_mut() {
            if *p == Page::Account {
                *full = label.clone();
                btn.set_tooltip_text(Some(if expired {
                    "Oturum süresi doldu — tekrar giriş yap"
                } else if logged {
                    "Hesap"
                } else {
                    "Hesaba giriş yap"
                }));
                if expired {
                    btn.add_css_class("side-expired");
                } else {
                    btn.remove_css_class("side-expired");
                }
                if lbl.is_visible() {
                    lbl.set_text(&label);
                }
            }
        }
    }

    /// Yan ray seçim vurgusu (Lowell birebir: detay → Ana Sayfa vurgusu).
    pub fn update_sidebar_selection(&self, page: &Page) {
        let sel: Option<Page> = match page {
            Page::Home | Page::Episodes { .. } | Page::Movie { .. } => Some(Page::Home),
            Page::Favs => Some(Page::Favs),
            Page::Marathon => Some(Page::Marathon),
            Page::History => Some(Page::History),
            Page::Stats => Some(Page::Stats),
            Page::Downloads => Some(Page::Downloads),
            Page::Settings => Some(Page::Settings),
            Page::Kesfet => Some(Page::Kesfet),
            Page::Calendar => Some(Page::Calendar),
            Page::News => Some(Page::News),
            Page::Account => Some(Page::Account),
            Page::Player { .. } => None,
            _ => None,
        };
        for (p, btn, _, _) in self.sidebar_rows.borrow().iter() {
            if Some(p) == sel.as_ref() {
                btn.add_css_class("side-selected");
            } else {
                btn.remove_css_class("side-selected");
            }
        }
        let btn = self.selected_sidebar_button();
        self.sync_sidebar_indicator(btn.as_ref(), true);
    }

    fn selected_sidebar_button(&self) -> Option<gtk::Button> {
        self.sidebar_rows
            .borrow()
            .iter()
            .find(|(_, btn, _, _)| btn.has_css_class("side-selected"))
            .map(|(_, btn, _, _)| btn.clone())
    }

    /// Seçili sidebar satırının göreli konumunu göstergenin hedefi yapar.
    fn sync_sidebar_indicator(&self, btn: Option<&gtk::Button>, animate: bool) {
        let rect = btn.and_then(|b| {
            let bounds = b.compute_bounds(self.sidebar_indicator.widget())?;
            if bounds.width() < 1.0 || bounds.height() < 1.0 {
                return None;
            }
            Some(crate::ui::sidebar_indicator::IndicatorRect {
                x: bounds.x() as f64,
                y: bounds.y() as f64,
                w: bounds.width() as f64,
                h: bounds.height() as f64,
            })
        });
        if rect.is_none() && btn.is_some() {
            // İlk yerleşim henüz tamamlanmadıysa kısa süre sonra tekrar dene.
            let weak = self.self_weak.borrow().clone();
            if let Some(weak) = weak {
                glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || {
                    if let Some(app) = weak.upgrade() {
                        let btn = app.selected_sidebar_button();
                        app.sync_sidebar_indicator(btn.as_ref(), false);
                    }
                });
            }
            return;
        }
        self.sidebar_indicator.select(rect, animate);
    }

    /// Daralt/genişlet (Lowell apply_sidebar birebir: kutu genişliği +
    /// marjlar + satır içi hizalama; iconsuz/login yok bizde).
    pub fn apply_sidebar_collapsed(&self) {
        let collapsed = self.sidebar_collapsed.get();
        self.sidebar_box
            .set_size_request(if collapsed { 58 } else { 164 }, -1);
        self.sidebar_box
            .set_margin_start(if collapsed { 3 } else { 8 });
        self.sidebar_box
            .set_margin_end(if collapsed { 3 } else { 4 });
        for (_, btn, lbl, full) in self.sidebar_rows.borrow().iter() {
            let inner = btn.child().and_downcast::<gtk::Box>();
            if collapsed {
                if !btn.has_css_class("side-dock") {
                    btn.add_css_class("side-dock");
                }
                // Dock modunda yalnızca ikon göster; metin tooltip'te kalır.
                lbl.set_visible(false);
                lbl.set_text("");
                if let Some(img) = inner
                    .as_ref()
                    .and_then(|b| b.first_child())
                    .and_then(|w| w.downcast::<gtk::Image>().ok())
                {
                    // Dock disiplini (Lowell137/animecix-linux birebir): 18px.
                    img.set_pixel_size(18);
                    img.set_halign(gtk::Align::Center);
                }
                if let Some(ref inner) = inner {
                    inner.set_spacing(0);
                    inner.set_halign(gtk::Align::Center);
                    inner.set_margin_start(0);
                    inner.set_margin_end(0);
                    inner.set_margin_top(6);
                    inner.set_margin_bottom(6);
                }
            } else {
                btn.remove_css_class("side-dock");
                if let Some(img) = inner
                    .as_ref()
                    .and_then(|b| b.first_child())
                    .and_then(|w| w.downcast::<gtk::Image>().ok())
                {
                    // Normal mod: tema varsayılanı (Lowell `-1` birebir, ~16px).
                    img.set_pixel_size(-1);
                    img.set_halign(gtk::Align::Fill);
                }
                lbl.set_visible(true);
                lbl.set_xalign(0.0);
                lbl.set_text(full);
                if let Some(inner) = inner {
                    inner.set_spacing(10);
                    inner.set_halign(gtk::Align::Fill);
                    inner.set_margin_start(10);
                    inner.set_margin_end(10);
                    inner.set_margin_top(6);
                    inner.set_margin_bottom(6);
                }
            }
        }
        if let Some(side) = self.room_side.borrow().as_ref() {
            side.lbl.set_visible(!collapsed);
            let inner = side.btn.child().and_downcast::<gtk::Box>();
            if let Some(img) = inner
                .as_ref()
                .and_then(|b| b.first_child())
                .and_then(|w| w.downcast::<gtk::Image>().ok())
            {
                img.set_pixel_size(if collapsed { 18 } else { -1 });
                img.set_halign(if collapsed {
                    gtk::Align::Center
                } else {
                    gtk::Align::Fill
                });
            }
            if let Some(inner) = inner {
                if collapsed {
                    side.btn.add_css_class("side-dock");
                    inner.set_spacing(0);
                    inner.set_halign(gtk::Align::Center);
                    inner.set_margin_start(0);
                    inner.set_margin_end(0);
                } else {
                    side.btn.remove_css_class("side-dock");
                    inner.set_spacing(10);
                    inner.set_halign(gtk::Align::Fill);
                    inner.set_margin_start(10);
                    inner.set_margin_end(10);
                }
                inner.set_margin_top(6);
                inner.set_margin_bottom(6);
            }
        }
        crate::layout::refresh(self);
        // Daralt/genişlet sonrası satır konumları değişir; göstergeyi tazele.
        let weak = self.self_weak.borrow().clone();
        if let Some(weak) = weak {
            glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
                if let Some(app) = weak.upgrade() {
                    let btn = app.selected_sidebar_button();
                    app.sync_sidebar_indicator(btn.as_ref(), false);
                }
            });
        }
    }

    pub fn go_back(&self) {
        BACK_ANIM.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut st = self.page_history.borrow_mut();
        if st.len() > 1 {
            st.pop();
            while st.len() > 1 && matches!(st.last(), Some(Page::Player { .. })) {
                st.pop();
            }
            while st.len() > 1 && st.last() == st.get(st.len() - 2) {
                st.pop();
            }
        }
        let top = st.last().cloned().unwrap_or(Page::Home);
        drop(st);
        self.show_page(&top);
    }

    /// Layout değişimlerinde/veri yenilemelerinde görünür sayfayı hemen
    /// yeniden kurmak yerine kısa süre debounce et. Böylece pencere
    /// boyutlandırma ve fullscreen geçişleri sırasında ard arda gelen
    /// metrik güncellemeleri tek bir kuruluma iner.
    pub(crate) fn schedule_layout_rebuild(&self) {
        let gen = self.layout_rebuild_gen.get().wrapping_add(1);
        self.layout_rebuild_gen.set(gen);
        let Some(weak) = self.self_weak.borrow().clone() else {
            return;
        };
        glib::timeout_add_local_once(std::time::Duration::from_millis(180), move || {
            let Some(app) = weak.upgrade() else { return };
            if app.layout_rebuild_gen.get() != gen {
                return;
            }
            if app.stack.is_transition_running() {
                app.schedule_layout_rebuild();
                return;
            }
            match app.stack.visible_child_name().as_deref() {
                Some("home") if app.home_dirty.get() => app.show_page(&Page::Home),
                Some("kesfet") => app.show_page(&Page::Kesfet),
                _ => {}
            }
        });
    }

    pub fn busy(&self, on: bool) {
        if on {
            self.ops.begin("loading", "Yükleniyor…", "");
        } else {
            self.ops.finish(
                "loading",
                OperationState::Done,
                std::time::Duration::from_millis(400),
            );
        }
    }

    pub fn refresh_internet_status(&self) {
        // Taze kontrol arka planda yapılır; bitince ana sayfa yeniden
        // inşa edilir (iş bitmeden UI bloklanmaz).
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            let st = crate::api::check_internet();
            store_internet_status(st);
            let _ = tx.send(());
        });
        let this = self.clone_ref();
        glib::idle_add_local(move || match rx.try_recv() {
            Ok(()) => {
                // Kullanıcı başka sayfadaysa Home'u burada kurma; sadece
                // kirli işaretle. Home'a dönüldüğünde kurulur.
                this.home_dirty.set(true);
                this.schedule_layout_rebuild();
                glib::ControlFlow::Break
            }
            Err(_) => glib::ControlFlow::Continue,
        });
    }

    fn apply_ui_scale(&self) {
        let s = self.settings.borrow().ui_scale.clamp(1.0, 1.25);
        self.window.remove_css_class("ui-scale-125");
        self.window.remove_css_class("ui-scale-150");
        // Sürekli değer: kalıcı provider'a pencere taban fontu yazılır
        // (16px taban; eski kademeli sınıflar kalktı, %150 migrate edilir).
        let px = (16.0 * s).round() as i32;
        self.scale_css
            .load_from_data(&format!("window {{ font-size: {px}px; }}"));
        crate::layout::refresh(self);
    }

    pub(crate) fn apply_movie_tint(&self, target: &gtk::Box, poster: Option<&str>) {
        let Some(url) = poster.map(|s| s.to_string()) else {
            return;
        };
        let client = self.client.clone();
        let (tx, rx) = std::sync::mpsc::channel::<Option<[(u8, u8, u8); 3]>>();
        std::thread::spawn(move || {
            let _ = tx.send(client.cover_palette(&url));
        });
        let weak = target.downgrade();
        let movie_tint_css = self.movie_tint_css.clone();
        glib::idle_add_local(move || match rx.try_recv() {
            Ok(pal) => {
                let Some(root) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let [c1, c2, c3] = pal.unwrap_or([(122, 162, 247), (55, 70, 110), (140, 110, 190)]);
                let (r1, g1, b1) = c1;
                let (r2, g2, b2) = c2;
                let (r3, g3, b3) = c3;
                let css_a = format!(
                    "#movie-tint-root {{ background-color: rgba({r2},{g2},{b2},0.35); \
                     background: radial-gradient(ellipse at 50% 0%, \
                     rgba({r1},{g1},{b1},0.32), rgba(0,0,0,0) 70%), \
                     linear-gradient(135deg, rgba({r1},{g1},{b1},0.30), \
                     rgba({r2},{g2},{b2},0.20) 55%, rgba({r3},{g3},{b3},0.30)); }}"
                );
                movie_tint_css.load_from_data(&css_a);
                root.set_widget_name("movie-tint-root");
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(_) => glib::ControlFlow::Break,
        });
    }

    pub fn show_page(&self, page: &Page) {
        use gtk::prelude::IsA;
        let is_player = matches!(page, Page::Player { .. });
        let is_welcome = matches!(page, Page::Welcome);
        if !is_player {
            // Host oynatıcıdan çıkıyorsa misafirlere açık bir "dur" sinyali
            // yayınla; sayfa içeriği (Browsing/ChoosingEpisode) tek başına
            // oynatmayı durdurmak için yeterli değil.
            {
                let mut room = self.room.borrow_mut();
                if room.is_host() && room.content.kind == ContentKind::Watching {
                    room.publish_content(RoomContent::stopped());
                }
            }
            self.shutdown_player();
        }
        self.header_bar.set_visible(!is_player && !is_welcome);
        self.sidebar_box.set_visible(!is_player && !is_welcome);
        self.sidebar_layer.set_visible(!is_player && !is_welcome);
        // Ray yüzer; ayraç çizgisi kullanılmaz.
        self.sidebar_sep.set_visible(false);
        self.progress_bars.borrow_mut().clear();
        self.back_btn
            .set_visible(self.page_history.borrow().len() > 1);

        fn switch<T: IsA<gtk::Widget>>(
            stack: &gtk::Stack,
            name: &str,
            transition: gtk::StackTransitionType,
            widget: T,
        ) {
            if let Some(old) = stack.child_by_name(name) {
                stack.remove(&old);
            }
            stack.set_transition_type(transition);
            stack.add_named(&widget, Some(name));
            // Geri-dönüş bayrağı: hafif SlideRight, yoksa ileri varsayılanı.
            // Azaltılmış harekette geçişler anında olur.
            let reduced = !crate::theme::animations_enabled();
            if BACK_ANIM.swap(false, std::sync::atomic::Ordering::SeqCst) {
                stack.set_transition_type(gtk::StackTransitionType::SlideRight);
                stack.set_transition_duration(if reduced { 0 } else { 120 });
            } else {
                stack.set_transition_duration(if reduced { 0 } else { 220 });
            }
            stack.set_visible_child_name(name);

            let stack_c = stack.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                let Some(visible) = stack_c.visible_child() else {
                    return;
                };
                let mut to_rm = vec![];
                let mut cur = stack_c.first_child();
                while let Some(child) = cur {
                    let next = child.next_sibling();
                    // Ev view-cache'lenir: kirlenince zaten yeniden kurulur.
                    let keep =
                        child == visible || stack_c.child_by_name("home").as_ref() == Some(&child);
                    if !keep {
                        to_rm.push(child);
                    }
                    cur = next;
                }
                for c in to_rm {
                    stack_c.remove(&c);
                }
            });
        }

        match page {
            Page::Welcome => {
                self.title_label.set_text("Hoş Geldiniz");
                switch(
                    &self.stack,
                    "welcome",
                    gtk::StackTransitionType::Crossfade,
                    self.build_welcome_view(),
                );
            }
            Page::Home => {
                self.title_label.set_text("AnimeciX");
                // View-cache: ev zaten kurulu ve kirlenmediyse rebuild yok
                // (dönüşlerde kapaklar anında gelir).
                if self.stack.child_by_name("home").is_some() && !self.home_dirty.get() {
                    self.stack.set_visible_child_name("home");
                } else {
                    self.home_dirty.set(false);
                    switch(
                        &self.stack,
                        "home",
                        gtk::StackTransitionType::Crossfade,
                        self.build_home_view(),
                    );
                }
            }
            Page::Favs => {
                self.title_label.set_text("Favorilerim");
                switch(
                    &self.stack,
                    "favs",
                    gtk::StackTransitionType::Crossfade,
                    self.build_favs_view(),
                );
            }
            Page::Marathon => {
                self.title_label.set_text("İzleme Maratonum 🏃‍♂️");
                switch(
                    &self.stack,
                    "marathon",
                    gtk::StackTransitionType::Crossfade,
                    self.build_marathon_view(),
                );
            }
            Page::History => {
                self.title_label.set_text("İzleme Geçmişi");
                switch(
                    &self.stack,
                    "history",
                    gtk::StackTransitionType::Crossfade,
                    self.build_history_view(),
                );
            }
            Page::Stats => {
                self.title_label.set_text("İstatistikler");
                switch(
                    &self.stack,
                    "stats",
                    gtk::StackTransitionType::Crossfade,
                    self.build_stats_view(),
                );
            }
            Page::Downloads => {
                self.title_label.set_text("İndirilenler");
                switch(
                    &self.stack,
                    "downloads",
                    gtk::StackTransitionType::Crossfade,
                    self.build_downloads_view(),
                );
            }
            Page::Kesfet => {
                self.title_label.set_text("Keşfet");
                switch(
                    &self.stack,
                    "kesfet",
                    gtk::StackTransitionType::Crossfade,
                    self.build_kesfet_view(),
                );
            }
            Page::Calendar => {
                self.title_label.set_text("Yayın Takvimi");
                switch(
                    &self.stack,
                    "calendar",
                    gtk::StackTransitionType::Crossfade,
                    self.build_calendar_view(),
                );
            }
            Page::News => {
                self.title_label.set_text("Haberler");
                switch(
                    &self.stack,
                    "news",
                    gtk::StackTransitionType::Crossfade,
                    self.build_news_view(),
                );
            }
            Page::Settings => {
                self.title_label.set_text("Ayarlar");
                switch(
                    &self.stack,
                    "settings",
                    gtk::StackTransitionType::Crossfade,
                    self.build_settings_view(),
                );
            }
            Page::Account => {
                self.title_label.set_text("Hesap");
                switch(
                    &self.stack,
                    "account",
                    gtk::StackTransitionType::Crossfade,
                    self.build_account_view(),
                );
            }
            // Gerçek sayfa değil (sidebar direkt pencere açar); güvenlik dalı.
            Page::Shortcuts => {
                let s = self.settings.borrow();
                crate::ui::shortcuts::present(
                    &self.window,
                    &s.search_shortcut,
                    &s.quick_search_shortcut,
                    s.quick_search_enabled,
                    &s.assistant_shortcut,
                );
            }
            Page::Search => {
                self.title_label.set_text("Arama Sonuçları");
                switch(
                    &self.stack,
                    "search",
                    gtk::StackTransitionType::SlideLeft,
                    self.build_search_view(),
                );
            }
            Page::Episodes { title, eps } | Page::Movie { title, eps } => {
                self.title_label.set_text(&title.name);
                let page_name = format!("eps_{}", title.id);
                switch(
                    &self.stack,
                    &page_name,
                    gtk::StackTransitionType::SlideLeft,
                    self.build_episodes_view(title, eps),
                );
            }
            Page::Player { title, .. } => {
                self.title_label.set_text(&title.name);
                // Tek isim: bölüm değişiminde eski player widget'ı stack'ten
                // çıkarılır; iki player üst üste binmez.
                let page_name = "player";
                let widget = self.player.borrow().as_ref().map(|p| p.widget().clone());
                if let Some(widget) = widget {
                    switch(
                        &self.stack,
                        page_name,
                        gtk::StackTransitionType::Crossfade,
                        widget,
                    );
                    self.window.present();
                    if let Some(p) = self.player.borrow().as_ref() {
                        p.focus();
                    }
                } else {
                    switch(
                        &self.stack,
                        page_name,
                        gtk::StackTransitionType::Crossfade,
                        components::create_status_page(
                            "Oynatıcı kapalı",
                            "Geri dönüp bölümü yeniden seçin.",
                            "media-playback-stop-symbolic",
                        ),
                    );
                }
            }
        }

        // Odak iadesi: PgUp/PgDn/ok tuşları odak ister, hover yetmez.
        // Yan ray vurgusunu da tazele.
        self.update_sidebar_selection(page);
        // Geçiş sonrası odak ölü widget/header'da kalırsa tuşlar boşa düşer.
        let stack_c = self.stack.clone();
        glib::idle_add_local_once(move || {
            if let Some(visible) = stack_c.visible_child() {
                Self::focus_visible_scroll(&visible);
            }
        });
        self.publish_room_content(page);
        self.sync_discord_presence();
        crate::memory::trim_after_navigation(&self.covers);
    }

    /// Görünür sayfadaki ilk kaydırma alanına odak verir.
    /// Overlay sarmalayan sayfalarda (karşılama/bölüm/film) içe yürünür.
    fn focus_visible_scroll(widget: &gtk::Widget) -> bool {
        if let Some(sw) = widget.downcast_ref::<gtk::ScrolledWindow>() {
            sw.set_can_focus(true);
            sw.set_focusable(true);
            sw.grab_focus();
            return true;
        }
        let mut cur = widget.first_child();
        while let Some(child) = cur {
            if Self::focus_visible_scroll(&child) {
                return true;
            }
            cur = child.next_sibling();
        }
        false
    }

    fn apply_goto_arg(&self) {
        let args: Vec<String> = std::env::args().collect();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if a == "--goto" {
                if let Some(val) = it.next() {
                    self.goto_page(val);
                }
            } else if let Some(val) = a.strip_prefix("--goto=") {
                // main.rs her iki formu da GTK'dan gizler; burada ikisi de anlaşılır.
                self.goto_page(val);
            }
        }
    }

    fn goto_page(&self, val: &str) {
        self.page_history.borrow_mut().clear();
        match val {
            "welcome" => {
                self.page_history.borrow_mut().push(Page::Welcome);
                self.show_page(&Page::Welcome);
            }
            "home" => {
                self.page_history.borrow_mut().push(Page::Home);
                self.show_page(&Page::Home);
                self.fetch_home();
            }
            "favorites" => {
                self.page_history.borrow_mut().push(Page::Favs);
                self.show_page(&Page::Favs);
            }
            "marathon" => {
                self.page_history.borrow_mut().push(Page::Marathon);
                self.show_page(&Page::Marathon);
            }
            "history" => {
                self.page_history.borrow_mut().push(Page::History);
                self.show_page(&Page::History);
            }
            "stats" => {
                self.page_history.borrow_mut().push(Page::Stats);
                self.show_page(&Page::Stats);
            }
            "downloads" => {
                self.page_history.borrow_mut().push(Page::Downloads);
                self.show_page(&Page::Downloads);
            }
            "calendar" => {
                self.open_data_page(&Page::Calendar);
            }
            "settings" => {
                self.page_history.borrow_mut().push(Page::Settings);
                self.show_page(&Page::Settings);
            }
            "search" => {
                self.page_history.borrow_mut().push(Page::Home);
                self.show_page(&Page::Home);
                self.fetch_home();
                self.do_search("Tokyo".to_string());
            }
            "episodes" => {
                self.page_history.borrow_mut().push(Page::Home);
                self.show_page(&Page::Home);
                self.fetch_home();
                let this = self.clone_ref();
                glib::timeout_add_local_once(std::time::Duration::from_millis(1800), move || {
                    let cats = this.cats.borrow();
                    let first = cats.iter().flat_map(|c| c.items.iter()).next().cloned();
                    drop(cats);
                    if let Some(t) = first {
                        this.open_episodes(t);
                    }
                });
            }
            _ => {}
        }
    }

    fn build_welcome_view(&self) -> gtk::Overlay {
        let settings = self.settings.borrow().clone();
        let this = self.clone_ref();
        let this_t = self.clone_ref();
        let this_p = self.clone_ref();
        let view = crate::ui::welcome::WelcomeView::build(
            &settings,
            move |new_s| {
                this.client.save_settings(&new_s);
                *this.settings.borrow_mut() = new_s.clone();
                crate::theme::set_keyboard_focus_ring(new_s.keyboard_focus_ring);
                this.apply_theme_now(&new_s.theme);
                this.client.set_welcome_seen(true);
                this.page_history.borrow_mut().clear();
                this.page_history.borrow_mut().push(Page::Home);
                this.show_page(&Page::Home);
                this.fetch_home();
            },
            move |msg| {
                this_t.ops.info(&msg, "", std::time::Duration::from_secs(4));
            },
            move |theme_id| {
                this_p.apply_theme_now(&theme_id);
            },
        );
        // Döngü kırıcı: görünüm kurulduysa bir daha zorla gösterme.
        // (Buton/Atla/Esc sadece Home'a geçirir.)
        self.client.set_welcome_seen(true);
        view
    }

    /// Başlık kartı (kapak hemen yüklenir).
    fn create_title_card(&self, t: &Title) -> gtk::Box {
        self.create_title_card_sized(t, 140)
    }

    /// Boyut parametreli kart (ev/devam kuantumu; arama/keşfet 140 sabit).
    /// Kart disiplini (Lowell poster_card birebir): sabit boy, başlık tek
    /// satır, alt yazı boşsa hayalet " ".
    fn create_title_card_sized(&self, t: &Title, w: i32) -> gtk::Box {
        self.create_title_card_sub(t, w, None, None)
    }

    /// Kapak yalnızca kart görünür olduğunda istenir; sayfa gizlenince
    /// doku referansı bırakılır ve geri dönünce L1 önbelleğinden bağlanır.
    fn lazy_cover_picture(&self, url: Option<&str>, w: i32, h: i32) -> gtk::Picture {
        self.covers.cover_picture(url, w, h)
    }

    /// Alt yazısı ezilebilir kart: devam rafı SxxExx rozetini buradan verir,
    /// geometri normal kartla birebir aynı kalır (hiza kayması olmaz).
    fn create_title_card_sub(
        &self,
        t: &Title,
        w: i32,
        sub_override: Option<String>,
        progress: Option<f64>,
    ) -> gtk::Box {
        let h = w * 3 / 2;
        let mwc = (w * 16 / 140).max(16);
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 4);
        box_.add_css_class("title-btn");
        box_.set_size_request(w, h + 60);
        box_.set_hexpand(false);
        box_.set_vexpand(false);
        box_.set_halign(gtk::Align::Start);
        box_.set_valign(gtk::Align::Start);

        let pic = self.lazy_cover_picture(t.poster.as_deref(), w, h);
        pic.set_size_request(w, h);
        pic.set_can_shrink(false);
        pic.set_hexpand(false);
        pic.set_vexpand(false);
        pic.set_halign(gtk::Align::Center);
        // Poster-lift (Lowell137/animecix-linux uyarlaması): hoverda kart
        // yerinden oynamaz, yalnız poster 3px kalkar.
        pic.add_css_class("poster-lift");
        let motion = gtk::EventControllerMotion::new();
        let pic_enter = pic.clone();
        motion.connect_enter(move |_, _, _| {
            pic_enter.add_css_class("lifted");
        });
        let pic_leave = pic.clone();
        motion.connect_leave(move |_| {
            pic_leave.remove_css_class("lifted");
        });
        pic.add_controller(motion);

        // Devam kartında posterin altında ince ilerleme çubuğu (overlay;
        // kart yüksekliği değişmez).
        let pic_or_overlay: gtk::Widget = match progress {
            Some(frac) if frac > 0.01 && frac < 0.995 => {
                let overlay = gtk::Overlay::new();
                overlay.set_child(Some(&pic));
                let bar = gtk::ProgressBar::new();
                bar.add_css_class("card-progress");
                bar.set_fraction(frac);
                bar.set_show_text(false);
                bar.set_halign(gtk::Align::Fill);
                bar.set_valign(gtk::Align::Center);
                bar.set_can_target(false);
                let wrap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                wrap.add_css_class("card-progress-wrap");
                wrap.append(&bar);
                wrap.set_halign(gtk::Align::Fill);
                wrap.set_valign(gtk::Align::End);
                wrap.set_margin_start(10);
                wrap.set_margin_end(10);
                wrap.set_margin_bottom(10);
                wrap.set_can_target(false);
                overlay.add_overlay(&wrap);
                overlay.upcast()
            }
            _ => pic.clone().upcast(),
        };

        let lbl = gtk::Label::new(Some(&t.name));
        lbl.add_css_class("card-title");
        lbl.set_wrap(false);
        lbl.set_single_line_mode(true);
        lbl.set_lines(1);
        lbl.set_max_width_chars(mwc);
        lbl.set_xalign(0.5);
        lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);

        box_.append(&pic_or_overlay);
        box_.append(&lbl);
        // Alt yazı: ezme varsa o (devam rafı SxxExx), yoksa anlamlı
        // tür/yıl/tip (yükseklik sabit kalır).
        let sub = gtk::Label::new(Some(&sub_override.unwrap_or_else(|| t.card_subtitle())));
        sub.add_css_class("dim-label");
        sub.set_wrap(false);
        sub.set_single_line_mode(true);
        sub.set_lines(1);
        sub.set_max_width_chars(mwc + 2);
        sub.set_xalign(0.5);
        sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
        box_.append(&sub);

        let gesture = gtk::GestureClick::new();
        let this = self.clone_ref();
        let title_clone = t.clone();
        gesture.connect_pressed(move |_, _, _, _| {
            this.open_episodes(title_clone.clone());
        });
        box_.add_controller(gesture);

        box_
    }

    /// Seçilmiş listeden hero kurar (skeleton takası da bu gövdeyi kullanır).
    fn build_spotlight_picks(&self, picks: &[Title]) -> Option<gtk::Box> {
        let h = self.hero_h.get();
        let carousel = adw::Carousel::new();
        carousel.set_allow_mouse_drag(true);
        carousel.set_allow_scroll_wheel(false);
        carousel.set_hexpand(true);
        let mut count = 0u32;
        for t in picks.iter().take(5) {
            let Some(url) = t.backdrop.clone().or_else(|| t.poster.clone()) else {
                continue;
            };
            let pic = gtk::Picture::new();
            pic.set_can_shrink(true);
            pic.set_content_fit(gtk::ContentFit::Cover);
            pic.set_hexpand(true);
            pic.set_width_request(-1);
            pic.set_height_request(h);
            self.covers.load_cover(Some(&url), &pic, 1280, h);

            let shade = gtk::Box::new(gtk::Orientation::Vertical, 0);
            shade.add_css_class("hero-shade");
            shade.set_hexpand(true);
            shade.set_vexpand(true);

            let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
            content.set_valign(gtk::Align::End);
            content.set_margin_start(20);
            content.set_margin_end(20);
            content.set_margin_bottom(18);
            // Meta çipleri: tür / yıl / puan / sezon (cam haplar).
            let chips = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let chip = |text: String| {
                let l = gtk::Label::new(Some(&text));
                l.add_css_class("detail-badge");
                chips.append(&l);
            };
            if let Some(g0) = t.display_genre() {
                let g0 = g0.to_string();
                chip(g0);
            }
            if let Some(y) = t.year {
                chip(y.to_string());
            }
            if let Some(r) = t.rating {
                if r > 0.0 {
                    chip(format!("★ {r:.1}"));
                }
            }
            if let Some(n) = t.season_count {
                if n > 1 {
                    chip(format!("{n} Sezon"));
                }
            }
            if chips.first_child().is_some() {
                content.append(&chips);
            }
            let title = gtk::Label::new(Some(&t.display_name()));
            title.add_css_class("hero-title");
            title.add_css_class("hero-text");
            title.set_xalign(0.0);
            title.set_ellipsize(gtk::pango::EllipsizeMode::End);
            content.append(&title);
            if let Some(d) = t
                .description
                .as_ref()
                .map(|d| d.trim())
                .filter(|d| !d.is_empty())
            {
                let cut: String = d.chars().take(90).collect();
                let dl = gtk::Label::new(Some(&cut));
                dl.add_css_class("hero-text");
                dl.add_css_class("dim-label");
                dl.set_xalign(0.0);
                dl.set_wrap(true);
                dl.set_lines(2);
                dl.set_ellipsize(gtk::pango::EllipsizeMode::End);
                content.append(&dl);
            }
            let watch = gtk::Button::with_label("▶ İzle");
            watch.add_css_class("pill");
            watch.add_css_class("suggested-action");
            watch.add_css_class("hero-watch");
            watch.set_halign(gtk::Align::Start);
            let this = self.clone_ref();
            let tt = t.clone();
            watch.connect_clicked(move |_| {
                this.open_episodes(tt.clone());
            });
            content.append(&watch);

            let overlay = gtk::Overlay::new();
            overlay.add_css_class("hero-clip");
            // Sayfa viewportu doldurur (komşu kart taşması kapanır;
            // tam ekranda otomatik genişler).
            overlay.set_hexpand(true);
            overlay.set_halign(gtk::Align::Fill);
            overlay.set_size_request(-1, h);
            overlay.set_child(Some(&pic));
            overlay.add_overlay(&shade);
            overlay.add_overlay(&content);
            carousel.append(&overlay);
            count += 1;
        }
        if count == 0 {
            return None;
        }
        // 6sn oto-dönüş; sayfa değişince (ebeveyn yok) timer ölür.
        let car_c = carousel.clone();
        glib::timeout_add_local(std::time::Duration::from_secs(6), move || {
            if car_c.parent().is_none() {
                return glib::ControlFlow::Break;
            }
            let n = car_c.n_pages();
            if n > 1 {
                let next = car_c.position() as u32 + 1;
                let page = car_c.nth_page(if next >= n { 0 } else { next });
                car_c.scroll_to(&page, true);
            }
            glib::ControlFlow::Continue
        });
        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        root.set_hexpand(true);
        root.set_halign(gtk::Align::Fill);
        root.append(&carousel);
        let dots = adw::CarouselIndicatorDots::new();
        dots.set_carousel(Some(&carousel));
        dots.set_halign(gtk::Align::Center);
        root.append(&dots);
        Some(root)
    }

    /// Devam rafı: son izlenenler (yerel + sunucu birleşik, en yeni önce;
    /// tıklama detaya gider, alt yazı SxxExx rozetidir).
    /// (Lowell137/animecix-linux `continue_card` uyarlaması.)
    fn build_continue_section(&self) -> Option<gtk::Box> {
        let st = self.client.load_state();
        let merged = crate::auth::merged_history(&st.history, &self.server_history.borrow());
        let mut seen = std::collections::HashSet::new();
        let mut items: Vec<(Title, crate::api::Episode)> = Vec::new();
        for h in merged.iter() {
            if seen.insert(h.title.id) {
                items.push((h.title.clone(), h.episode.clone()));
            }
            if items.len() >= 6 {
                break;
            }
        }
        if items.is_empty() {
            return None;
        }
        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let cw = self.card_w.get();
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let shelf_title = gtk::Label::new(Some("▶ Devam Et"));
        shelf_title.add_css_class("shelf-title");
        shelf_title.set_xalign(0.0);
        shelf_title.set_margin_start(4);
        head.append(&shelf_title);
        root.append(&head);

        let flow = gtk::FlowBox::new();
        flow.set_halign(gtk::Align::Center);
        flow.set_valign(gtk::Align::Start);
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_activate_on_single_click(false);
        flow.set_column_spacing(12);
        flow.set_row_spacing(20);
        flow.set_max_children_per_line(self.grid_cols.get());
        flow.set_min_children_per_line(1);
        // Devam rafı sayfalanmaz: kartlar ortalanır, arada küçük boşluk kalır.
        for (t, ep) in items {
            let sub = components::episode_label_compact_for(
                t.title_type.as_deref(),
                ep.season,
                ep.episode,
                &ep.name,
            );
            let progress = self
                .client
                .get_progress(t.id, ep.season, ep.episode)
                .and_then(|(pos, dur)| (dur > 0.0).then_some((pos / dur).clamp(0.0, 1.0)));
            flow.append(&self.create_title_card_sub(&t, cw, Some(sub), progress));
        }
        root.append(&flow);
        Some(root)
    }

    fn build_clips_rail(&self, clips: &[api::Clip]) -> Option<gtk::Box> {
        if clips.is_empty() {
            return None;
        }
        let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        section.set_valign(gtk::Align::Start);
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        header.set_valign(gtk::Align::Center);
        let title = gtk::Label::new(Some("Klipler"));
        title.add_css_class("title-2");
        title.set_xalign(0.0);
        let sub = gtk::Label::new(Some("Topluluğun paylaştığı kısa anlar"));
        sub.add_css_class("dim-label");
        sub.set_xalign(0.0);
        header.append(&title);
        header.append(&sub);
        section.append(&header);

        let scroller = gtk::ScrolledWindow::new();
        scroller.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
        scroller.add_css_class("clip-scroller");
        scroller.set_hexpand(true);
        scroller.set_vexpand(false);
        scroller.set_valign(gtk::Align::Start);
        scroller.set_kinetic_scrolling(true);
        scroller.set_propagate_natural_height(true);
        scroller.set_max_content_height(362);
        scroller.set_min_content_height(0);
        // Mouse ile tutup sürükleme (dokunmatik olmayan masaüstü).
        let drag = gtk::GestureDrag::new();
        drag.set_propagation_phase(gtk::PropagationPhase::Capture);
        let adj = scroller.hadjustment();
        let drag_start = Rc::new(Cell::new(0.0));
        let drag_start_b = drag_start.clone();
        let adj_b = adj.clone();
        drag.connect_drag_begin(move |_, _, _| {
            drag_start_b.set(adj_b.value());
        });
        let adj_u = adj.clone();
        drag.connect_drag_update(move |_, dx, _| {
            adj_u.set_value(drag_start.get() - dx);
        });
        scroller.add_controller(drag);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.set_valign(gtk::Align::Start);
        row.set_margin_bottom(2);
        for clip in clips.iter().take(20) {
            row.append(&self.create_clip_card(clip));
        }
        scroller.set_child(Some(&row));
        section.append(&scroller);
        Some(section)
    }

    fn create_clip_card(&self, clip: &api::Clip) -> gtk::Box {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 5);
        card.add_css_class("clip-card");
        card.set_size_request(160, -1);
        card.set_hexpand(false);
        card.set_halign(gtk::Align::Start);
        card.set_valign(gtk::Align::Start);
        card.set_overflow(gtk::Overflow::Hidden);

        let overlay = gtk::Overlay::new();
        overlay.set_size_request(160, 284);
        overlay.set_overflow(gtk::Overflow::Hidden);
        let image = clip
            .title
            .backdrop
            .as_deref()
            .or(clip.title.poster.as_deref());
        let pic = self.lazy_cover_picture(image, 160, 284);
        pic.add_css_class("clip-thumb");
        overlay.set_child(Some(&pic));

        let shield = gtk::CenterBox::new();
        shield.add_css_class("clip-shield");
        shield.set_hexpand(true);
        shield.set_vexpand(true);
        shield.set_halign(gtk::Align::Fill);
        shield.set_valign(gtk::Align::Fill);
        shield.set_size_request(160, 284);
        let shield_inner = gtk::Box::new(gtk::Orientation::Vertical, 6);
        shield_inner.set_halign(gtk::Align::Center);
        shield_inner.set_valign(gtk::Align::Center);
        shield_inner.set_size_request(150, -1);
        let spoiler = gtk::Label::new(Some("⚠  Spoiler olabilir"));
        spoiler.add_css_class("clip-spoiler-label");
        spoiler.set_wrap(true);
        spoiler.set_justify(gtk::Justification::Center);
        spoiler.set_max_width_chars(16);
        shield_inner.append(&spoiler);
        let hint = gtk::Label::new(Some("Göstermek için dokun"));
        hint.add_css_class("dim-label");
        hint.set_wrap(true);
        hint.set_justify(gtk::Justification::Center);
        hint.set_max_width_chars(16);
        shield_inner.append(&hint);
        shield.set_center_widget(Some(&shield_inner));
        if clip.spoiler {
            pic.set_opacity(0.22);
            overlay.add_overlay(&shield);
        } else {
            shield.set_visible(false);
        }

        let name = gtk::Label::new(Some(&clip.title.name));
        name.add_css_class("clip-name");
        name.set_xalign(0.0);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_single_line_mode(true);
        name.set_max_width_chars(22);
        name.set_width_request(160);
        let user = gtk::Label::new(Some(&format!("@{}", clip.user.name)));
        user.add_css_class("dim-label");
        user.set_xalign(0.0);
        user.set_ellipsize(gtk::pango::EllipsizeMode::End);
        user.set_single_line_mode(true);
        user.set_max_width_chars(22);
        user.set_width_request(160);
        let meta = gtk::Label::new(Some(&format!("♥ {}   ▶ {}", clip.likes, clip.views)));
        meta.add_css_class("dim-label");
        meta.set_xalign(0.0);
        meta.set_width_request(160);
        card.append(&overlay);
        card.append(&name);
        card.append(&user);
        card.append(&meta);
        if let Some(caption) = clip.caption.as_deref().filter(|c| !c.trim().is_empty()) {
            card.set_tooltip_text(Some(caption));
        }

        let revealed = Rc::new(Cell::new(false));
        let gesture = gtk::GestureClick::new();
        let this = self.clone_ref();
        let clip_c = clip.clone();
        let pic_c = pic.clone();
        let shield_c = shield.clone();
        gesture.connect_pressed(move |_, _, _, _| {
            if clip_c.spoiler && !revealed.get() {
                revealed.set(true);
                shield_c.set_visible(false);
                pic_c.set_opacity(1.0);
                return;
            }
            this.play_clip(clip_c.clone());
        });
        card.add_controller(gesture);
        card
    }

    fn build_home_view(&self) -> gtk::ScrolledWindow {
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.add_css_class("clear-scroll");
        scroll.set_hexpand(true);
        scroll.set_vexpand(true);

        let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        scroll.set_child(Some(&outer));

        // İnternet bağlantı uyarısı (önbellek soğuksa iyimser geçilir;
        // gerçek durum warmer thread ile gelip görünümü tazeler).
        match internet_cached().unwrap_or(crate::api::InternetStatus::Online) {
            crate::api::InternetStatus::Online => {}
            crate::api::InternetStatus::Offline { reason: _ } => {
                let banner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                banner.add_css_class("tip-banner");
                let icon = gtk::Image::from_icon_name("dialog-warning-symbolic");
                icon.set_icon_size(gtk::IconSize::Normal);
                icon.set_valign(gtk::Align::Center);
                let text = gtk::Label::new(Some("İnternet bağlantısı yok"));
                text.add_css_class("tip-banner-text");
                text.set_xalign(0.0);
                text.set_wrap(true);
                text.set_hexpand(true);
                text.set_valign(gtk::Align::Center);
                let retry_btn = gtk::Button::with_label("Yeniden Kontrol Et");
                retry_btn.add_css_class("flat");
                retry_btn.add_css_class("pill");
                retry_btn.set_valign(gtk::Align::Center);
                let this = self.clone_ref();
                retry_btn.connect_clicked(move |_| {
                    this.refresh_internet_status();
                });
                banner.append(&icon);
                banner.append(&text);
                banner.append(&retry_btn);
                outer.append(&banner);
            }
        }

        let show_home_hero = self.settings.borrow().show_home_hero;
        let cats = self.cats.borrow();

        if cats.is_empty() {
            let spinner_box = gtk::Box::new(gtk::Orientation::Vertical, 16);
            spinner_box.set_valign(gtk::Align::Center);
            spinner_box.set_halign(gtk::Align::Center);
            spinner_box.set_vexpand(true);
            let spinner = gtk::Spinner::new();
            spinner.set_size_request(48, 48);
            spinner.start();
            let lbl = gtk::Label::new(Some("İçerikler yükleniyor…"));
            lbl.add_css_class("dim-label");
            spinner_box.append(&spinner);
            spinner_box.append(&lbl);
            scroll.set_child(Some(&spinner_box));
            return scroll;
        }

        // Spotlight hero: ağ beklemeden mevcut ana sayfa verisinden kurulur.
        // (Bölüm doğrulaması kaldırıldı; tek HTTP işçisi bölüm listesini
        // kilitliyordu.)
        let hero_view = if show_home_hero && !cats.is_empty() {
            let pool = hero_pool(&cats);
            let picks = pick_spotlight(&pool, 8, spot_seed());
            self.build_spotlight_picks(&picks)
        } else {
            None
        };

        let main_box = gtk::Box::new(gtk::Orientation::Vertical, 18);
        // Hero yokken hızlı arama hapı ilk rafın üstüne binmesin.
        main_box.set_margin_top(if hero_view.is_some() { 12 } else { 56 });
        main_box.set_margin_bottom(18);
        main_box.set_margin_start(12);
        main_box.set_margin_end(12);

        if let Some(hero) = hero_view {
            main_box.append(&hero);
        }

        if let Some(cont) = self.build_continue_section() {
            main_box.append(&cont);
        }

        let clips = self.clips.borrow().clone();
        if let Some(rail) = self.build_clips_rail(&clips) {
            main_box.append(&rail);
        }

        // Raflar kuantum boyda: PER = sütun x 2 (her genişlikte 2 satır).
        let per_home = (self.grid_cols.get() * 2).max(2) as usize;
        let card_w = self.card_w.get();
        let card_h = card_w * 3 / 2 + 60;
        for cat in cats.iter() {
            let rows = if cat.items.len() > self.grid_cols.get() as usize {
                2
            } else {
                1
            };
            let render: Rc<dyn Fn(&gtk::FlowBox, usize)> = {
                let this = self.clone_ref();
                let items = cat.items.clone();
                Rc::new(move |flow, idx| {
                    if let Some(t) = items.get(idx) {
                        flow.append(&this.create_title_card_sized(t, card_w));
                    }
                })
            };
            let (head, wire) = build_shelf_pager(&cat.name, cat.items.len(), per_home, render);
            main_box.append(&head);
            let flow = gtk::FlowBox::new();
            flow.set_halign(gtk::Align::Center);
            flow.set_valign(gtk::Align::Start);
            flow.set_selection_mode(gtk::SelectionMode::None);
            flow.set_activate_on_single_click(false);
            flow.set_column_spacing(12);
            flow.set_row_spacing(20);
            flow.set_max_children_per_line(self.grid_cols.get());
            flow.set_min_children_per_line(1);
            // Pager sayfa değiştirince kartları yeniden kurar; 1/2 satırlık
            // sabit yükseklik geçişte zıplamayı önler.
            flow.set_size_request(-1, card_h * rows + 20 * (rows - 1) + 8);
            wire(&flow);
            main_box.append(&flow);
        }

        // Hero üstü yüzen hızlı arama hapı (Lowell düzeni): Clamp'lı içerik
        // + üstte ortalı Entry. Enter metni popup'a taşıyıp hapı boşaltır;
        // açılışta odak alınmaz (kısayollar/carousel bozulmasın).
        let clamp = adw::Clamp::new();
        clamp.set_maximum_size(crate::layout::CONTENT_MAX);
        clamp.set_tightening_threshold(crate::layout::CONTENT_MAX);
        clamp.set_child(Some(&main_box));
        let home_overlay = gtk::Overlay::new();
        home_overlay.set_child(Some(&clamp));
        let quick = gtk::Entry::new();
        quick.set_placeholder_text(Some("Hızlı ara… (Enter)"));
        quick.add_css_class("quick-search");
        quick.set_size_request(560, -1);
        quick.set_halign(gtk::Align::Center);
        quick.set_valign(gtk::Align::Start);
        quick.set_margin_top(10);
        quick.set_tooltip_text(Some("Anime veya dizi ara"));
        {
            let this = self.clone_ref();
            quick.connect_activate(move |e| {
                let q = e.text().to_string();
                e.set_text("");
                this.open_search_popup_with(&q);
            });
        }
        home_overlay.add_overlay(&quick);
        outer.append(&home_overlay);
        scroll
    }

    fn build_marathon_view(&self) -> gtk::ScrolledWindow {
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        let this_click = self.clone_ref();
        let this_toggle = self.clone_ref();
        let this_remove = self.clone_ref();
        let this_clear = self.clone_ref();
        let this_cover = self.clone_ref();
        let this_reorder = self.clone_ref();

        let view = views::MarathonView::build(
            self.client.clone(),
            move |title| {
                this_click.open_episodes(title);
            },
            move |id, checked| {
                let item = this_toggle
                    .client
                    .get_marathon()
                    .into_iter()
                    .find(|m| m.title.id == id);
                let Some(item) = item else {
                    return;
                };
                let is_movie = item.title.is_movie();
                if !checked {
                    this_toggle.client.mark_title_unwatched(id);
                    this_toggle.client.set_marathon_completed(id, false);
                    this_toggle.ops.info(
                        if is_movie {
                            "⏳ Film izlenmedi olarak işaretlendi"
                        } else {
                            "⏳ Tüm bölümler izlenmedi olarak işaretlendi"
                        },
                        "",
                        std::time::Duration::from_secs(2),
                    );
                    this_toggle.show_page(&Page::Marathon);
                    return;
                }
                let title = item.title.clone();
                let client = this_toggle.client.clone();
                let (tx, rx) = std::sync::mpsc::channel::<Result<usize, String>>();
                std::thread::spawn(move || {
                    let _ = tx.send(client.mark_title_watched(&title));
                });
                let this_async = this_toggle.clone();
                glib::idle_add_local(move || match rx.try_recv() {
                    Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    msg => {
                        match msg {
                            Ok(Ok(n)) => {
                                this_async.client.set_marathon_completed(id, true);
                                let msg = if is_movie {
                                    "🏁 Film izlendi olarak işaretlendi!".to_string()
                                } else {
                                    format!("🏁 {n} bölüm izlendi olarak işaretlendi!")
                                };
                                this_async
                                    .ops
                                    .info(&msg, "", std::time::Duration::from_secs(2));
                            }
                            _ => {
                                this_async.ops.info(
                                    "❌ Bölüm listesi alınamadı (internete bağlı mısın?)",
                                    "",
                                    std::time::Duration::from_secs(3),
                                );
                            }
                        }
                        this_async.show_page(&Page::Marathon);
                        glib::ControlFlow::Break
                    }
                });
            },
            move |id| {
                this_remove.client.remove_from_marathon(id);
                this_remove.ops.info(
                    "Maratondan kaldırıldı",
                    "",
                    std::time::Duration::from_secs(2),
                );
                this_remove.show_page(&Page::Marathon);
            },
            move || {
                this_clear.client.clear_marathon();
                this_clear.ops.info(
                    "İzleme maratonu temizlendi",
                    "",
                    std::time::Duration::from_secs(2),
                );
                this_clear.show_page(&Page::Marathon);
            },
            move |id, new_index| {
                this_reorder.client.reorder_marathon(id, new_index);
                this_reorder.show_page(&Page::Marathon);
            },
            move |poster, pic, w, h| {
                this_cover.covers.load_cover(poster, pic, w, h);
            },
        );
        scroll.set_child(Some(&view));

        let motion = gtk::DropControllerMotion::new();
        let drag_pos: Rc<RefCell<Option<(f64, f64)>>> = Rc::new(RefCell::new(None));
        let motion_state = drag_pos.clone();
        let scroll_m = scroll.clone();
        motion.connect_motion(move |_, _x, y| {
            let h = scroll_m.height() as f64;
            *motion_state.borrow_mut() = Some((y, h));
        });
        let leave_state = drag_pos.clone();
        motion.connect_leave(move |_| {
            *leave_state.borrow_mut() = None;
        });
        scroll.add_controller(motion);

        let scroll_w = scroll.downgrade();
        let timer_state = drag_pos.clone();
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
            let Some(scroll_t) = scroll_w.upgrade() else {
                return gtk::glib::ControlFlow::Break;
            };
            if let Some((y, h)) = *timer_state.borrow() {
                let margin = 50.0;
                let adj = scroll_t.vadjustment();
                let max = (adj.upper() - adj.page_size()).max(0.0);
                let cur = adj.value();
                let new = if y < margin {
                    (cur - ((margin - y) * 0.6 + 6.0)).clamp(0.0, max)
                } else if y > h - margin {
                    (cur + ((y - (h - margin)) * 0.6 + 6.0)).clamp(0.0, max)
                } else {
                    cur
                };
                adj.set_value(new);
            }
            gtk::glib::ControlFlow::Continue
        });

        scroll
    }

    fn build_favs_view(&self) -> gtk::ScrolledWindow {
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.add_css_class("clear-scroll");
        scroll.set_hexpand(true);
        scroll.set_vexpand(true);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        let saved = self.client.load_state().saved;
        if saved.is_empty() {
            let sp = components::create_status_page(
                "Henüz Favori Eklenmedi",
                "Beğendiğiniz anime, dizileri ve filmleri yıldız ikonuna tıklayarak favorilerinize ekleyin.",
                "starred-symbolic",
            );
            scroll.set_child(Some(&sp));
            return scroll;
        }

        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 5);
        list_box.set_margin_top(6);
        list_box.set_margin_bottom(6);
        list_box.set_margin_start(10);
        list_box.set_margin_end(10);
        list_box.set_vexpand(false);

        // Nereye kaydedildiği belli olsun: sitedeki İzleme Listesi.
        let where_lbl = gtk::Label::new(Some("(AnimeciX'te İzleme Listesi)"));
        where_lbl.add_css_class("dim-label");
        where_lbl.set_xalign(0.0);
        where_lbl.set_margin_start(4);
        where_lbl.set_margin_bottom(4);
        list_box.append(&where_lbl);

        for t in saved {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            row.add_css_class("fav-item-card");

            let pic = gtk::Picture::new();
            pic.set_width_request(48);
            pic.set_height_request(72);
            pic.set_can_shrink(true);
            pic.set_content_fit(gtk::ContentFit::Cover);
            pic.set_css_classes(&["cover", "cover-thumb"]);
            pic.set_valign(gtk::Align::Center);
            self.covers.load_cover(t.poster.as_deref(), &pic, 48, 72);

            let info_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
            info_box.set_valign(gtk::Align::Center);
            info_box.set_hexpand(true);

            let name = gtk::Label::new(Some(&t.name));
            name.add_css_class("title-3");
            name.set_xalign(0.0);
            name.set_wrap(false);
            name.set_single_line_mode(true);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);

            info_box.append(&name);
            episodes_view::append_title_submeta(&info_box, &t);

            let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            actions.set_valign(gtk::Align::Center);

            let play_btn = gtk::Button::with_label("▶ İzle");
            play_btn.add_css_class("suggested-action");
            play_btn.add_css_class("pill");
            let this_play = self.clone_ref();
            let t_play = t.clone();
            play_btn.connect_clicked(move |_| this_play.open_episodes(t_play.clone()));

            let del_btn = gtk::Button::from_icon_name("user-trash-symbolic");
            del_btn.add_css_class("flat");
            del_btn.add_css_class("circular");
            del_btn.add_css_class("destructive-action");
            del_btn.set_tooltip_text(Some("Favorilerden Çıkar"));
            let this_del = self.clone_ref();
            let t_del = t.clone();
            del_btn.connect_clicked(move |_| {
                this_del.client.toggle_saved(&t_del);
                crate::auth::sync_fav_remote(&this_del.client, t_del.id, false);
                this_del.show_page(&Page::Favs);
            });

            actions.append(&play_btn);
            actions.append(&del_btn);

            row.append(&pic);
            row.append(&info_box);
            row.append(&actions);

            list_box.append(&row);
        }

        scroll.set_child(Some(&list_box));
        scroll
    }

    fn build_history_view(&self) -> gtk::ScrolledWindow {
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.add_css_class("clear-scroll");
        scroll.set_hexpand(true);
        scroll.set_vexpand(true);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        // Yerel + sunucu birleşik (sunucu boşsa yerel aynen).
        let history = crate::auth::merged_history(
            &self.client.load_state().history,
            &self.server_history.borrow(),
        );
        if history.is_empty() {
            let sp = components::create_status_page(
                "İzleme Geçmişi Boş",
                "İzlediğiniz bölümler burada görünecek.",
                "avatar-default-symbolic",
            );
            scroll.set_child(Some(&sp));
            return scroll;
        }

        let this_del = self.clone_ref();
        let this_clr = self.clone_ref();
        let this_open = self.clone_ref();
        let this_cov = self.clone_ref();
        let view = views::HistoryView::build(
            &self.client,
            &history,
            move |ids| {
                this_del.client.remove_history_items(&ids);
                this_del.show_page(&Page::History);
            },
            move || {
                this_clr.client.clear_history();
                this_clr.show_page(&Page::History);
            },
            move |h| {
                this_open.open_episodes(h.title.clone());
            },
            move |url, pic, w, h| {
                this_cov.covers.load_cover(url, pic, w, h);
            },
        );

        scroll.set_child(Some(&view));
        scroll
    }

    fn build_stats_view(&self) -> gtk::ScrolledWindow {
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.add_css_class("clear-scroll");
        scroll.set_hexpand(true);
        scroll.set_vexpand(true);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);

        let st = self.client.load_state();
        let downloads = self.dl_manager.snapshot();
        let mut names: HashMap<u64, String> = HashMap::new();
        for t in st
            .saved
            .iter()
            .chain(st.history.iter().map(|h| &h.title))
            .chain(st.marathon.iter().map(|m| &m.title))
        {
            names.entry(t.id).or_insert_with(|| t.name.clone());
        }
        for rec in &downloads {
            if rec.title_id != 0 {
                names
                    .entry(rec.title_id)
                    .or_insert_with(|| rec.title.clone());
            }
        }
        for cat in self.cats.borrow().iter() {
            for t in &cat.items {
                names.entry(t.id).or_insert_with(|| t.name.clone());
            }
        }
        for list in st.watched.values() {
            for w in list {
                if let Some(name) = &w.title_name {
                    names.entry(w.title_id).or_insert_with(|| name.clone());
                }
            }
        }

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut movie_ids: HashSet<u64> = HashSet::new();
        for t in st
            .saved
            .iter()
            .chain(st.history.iter().map(|h| &h.title))
            .chain(st.marathon.iter().map(|m| &m.title))
        {
            if t.is_movie() {
                movie_ids.insert(t.id);
            }
        }
        for cat in self.cats.borrow().iter() {
            for t in &cat.items {
                if t.is_movie() {
                    movie_ids.insert(t.id);
                }
            }
        }
        for list in st.watched.values() {
            for w in list {
                if crate::api::is_movie_type(w.title_type.as_deref()) {
                    movie_ids.insert(w.title_id);
                }
            }
        }
        let stats = crate::stats::build_summary(&st, &downloads, &names, &movie_ids, now);
        let accent = crate::theme::accent_rgb(&self.settings.borrow().theme);
        let view = crate::ui::stats_view::StatsView::build(&stats, accent);
        let clamp = adw::Clamp::new();
        clamp.set_maximum_size(1120);
        clamp.set_child(Some(&view));
        scroll.set_child(Some(&clamp));
        scroll
    }

    /// Etkin indirme klasörü (ayar boşsa varsayılan; oluşturulur).
    fn effective_download_dir(&self) -> std::path::PathBuf {
        let d = self
            .settings
            .borrow()
            .download_dir
            .clone()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(crate::download::default_download_dir);
        let _ = std::fs::create_dir_all(&d);
        d
    }

    fn build_downloads_view(&self) -> gtk::ScrolledWindow {
        let on_play: Rc<dyn Fn(crate::download::DownloadRecord)> = {
            let this = self.clone_ref();
            Rc::new(move |rec| this.play_local(&rec))
        };
        let on_delete: Rc<dyn Fn(Vec<String>)> = {
            let this = self.clone_ref();
            Rc::new(move |ids| this.request_delete_downloads(ids))
        };
        let (scroll, rows) = crate::ui::downloads_view::DownloadsView::build(
            &self.dl_manager,
            self.effective_download_dir(),
            self.remove_hint_cb(),
            on_play,
            self.dl_ui.clone(),
            on_delete,
        );
        *self.dl_rows.borrow_mut() = rows;
        scroll
    }

    /// Toplu silme onayı. Onaylanınca dosyalar da silinir; UI anında
    /// spinner'lı hale gelir, iş arka planda yapılır.
    fn request_delete_downloads(&self, ids: Vec<String>) {
        if ids.is_empty() || self.dl_ui.deleting.get() {
            return;
        }
        let dlg = adw::MessageDialog::builder()
            .heading(format!("{} indirme silinsin mi?", ids.len()))
            .body("Seçilen kayıtlar ve indirilen video dosyaları diskten silinecek. Bu işlem geri alınamaz.")
            .close_response("cancel")
            .default_response("cancel")
            .build();
        dlg.add_response("cancel", "Vazgeç");
        dlg.add_response("delete", "Sil");
        dlg.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        dlg.set_transient_for(Some(&self.window));
        let this = self.clone_ref();
        dlg.connect_response(None, move |_, resp| {
            if resp == "delete" {
                this.start_delete_downloads(ids.clone());
            }
        });
        dlg.present();
    }

    fn start_delete_downloads(&self, ids: Vec<String>) {
        if self.dl_ui.deleting.replace(true) {
            return;
        }
        let n = ids.len();
        self.ops
            .begin("dldel", "Siliniyor…", &format!("{n} indirme"));
        if self.stack.visible_child_name().as_deref() == Some("downloads") {
            self.show_page(&Page::Downloads);
        }
        let manager = self.dl_manager.clone();
        let ids_c = ids.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(manager.remove_many(&ids_c, true));
        });
        let this = self.clone_ref();
        glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            match rx.try_recv() {
                Ok(out) => {
                    this.dl_ui.deleting.set(false);
                    this.dl_ui.selected.borrow_mut().clear();
                    this.dl_ui.select_mode.set(false);
                    if let Some(e) = out.save_error {
                        this.ops.finish(
                            "dldel",
                            crate::ui::operation_stack::OperationState::Error,
                            std::time::Duration::from_secs(6),
                        );
                        this.ops
                            .error("Silinemedi", &e, std::time::Duration::from_secs(6));
                    } else {
                        this.ops.finish(
                            "dldel",
                            crate::ui::operation_stack::OperationState::Done,
                            std::time::Duration::ZERO,
                        );
                        if out.removed.is_empty() {
                            this.ops.info(
                                "Silinecek kayıt bulunamadı",
                                "",
                                std::time::Duration::from_secs(3),
                            );
                        }
                        if !out.file_errors.is_empty() {
                            this.ops.error(
                                "Bazı dosyalar silinemedi",
                                &out.file_errors[0],
                                std::time::Duration::from_secs(6),
                            );
                        }
                    }
                    if this.stack.visible_child_name().as_deref() == Some("downloads") {
                        this.show_page(&Page::Downloads);
                    }
                    glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    this.dl_ui.deleting.set(false);
                    this.ops.error(
                        "Silinemedi",
                        "Silme işi beklenmedik şekilde kapandı.",
                        std::time::Duration::from_secs(6),
                    );
                    glib::ControlFlow::Break
                }
            }
        });
    }

    /// Listeden silme ipucu (bir kez, 10sn): bitmiş video silinmez.
    fn remove_hint_cb(&self) -> std::rc::Rc<dyn Fn()> {
        let this = self.clone_ref();
        std::rc::Rc::new(move || {
            if this.settings.borrow().seen_remove_hint {
                return;
            }
            this.ops.info(
                "Listeden silindi — tamamlanan video dosyası silinmez.",
                "",
                std::time::Duration::from_secs(10),
            );
            this.settings.borrow_mut().seen_remove_hint = true;
            let s = this.settings.borrow().clone();
            this.client.save_settings(&s);
        })
    }

    fn build_settings_view(&self) -> gtk::ScrolledWindow {
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.set_hexpand(true);
        scroll.set_vexpand(true);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        let settings = self.settings.borrow();
        let this_save = self.clone_ref();
        let this_export = self.clone_ref();
        let this_import = self.clone_ref();
        let this_restore = self.clone_ref();
        let this_delete = self.clone_ref();
        let this_wipe = self.clone_ref();
        let this_uninstall = self.clone_ref();
        let this_check = self.clone_ref();

        let last_save: Rc<RefCell<std::time::Instant>> =
            Rc::new(RefCell::new(std::time::Instant::now()));
        let last_save_c = last_save.clone();
        let view = views::SettingsView::build(
            &settings,
            move |new_s| {
                let old_s = this_save.settings.borrow().clone();
                *this_save.settings.borrow_mut() = new_s.clone();
                this_save.client.save_settings(&new_s);
                this_save.client.set_cf_clearance(&new_s.cf_clearance);
                if new_s.calendar_watch && !old_s.calendar_watch {
                    this_save.follow_tick();
                }
                if !new_s.calendar_watch {
                    crate::follow_store::stop_daemon();
                }
                if new_s.calendar_watch && new_s.calendar_watch_autostart {
                    if let Err(e) = crate::desktop::install_follow_autostart() {
                        eprintln!("[WATCH] autostart kurulamadı: {e}");
                    }
                } else {
                    crate::follow_store::remove_autostart();
                }
                let want_auto = new_s.calendar_watch && new_s.calendar_watch_autostart;
                let had_auto = old_s.calendar_watch && old_s.calendar_watch_autostart;
                if want_auto && !had_auto {
                    if let Err(e) = crate::desktop::spawn_follow_daemon() {
                        eprintln!("[WATCH] {e}");
                        this_save.ops.info(
                            "Arka plan takipçisi",
                            &e,
                            std::time::Duration::from_secs(5),
                        );
                    }
                } else if !want_auto && had_auto {
                    crate::follow_store::stop_daemon();
                    // Yeni başlatılan süreç daemon.json'u henüz yazmamış olabilir.
                    glib::timeout_add_local_once(
                        std::time::Duration::from_millis(1500),
                        crate::follow_store::stop_daemon,
                    );
                }
                this_save
                    .discord_rpc
                    .configure(crate::discord_rpc::DiscordConfig {
                        enabled: new_s.discord_rpc_enabled,
                        socket: new_s.discord_rpc_socket.clone(),
                    });
                if new_s.max_parallel_downloads != old_s.max_parallel_downloads {
                    // Artırım bekleyen işleri hemen başlatır; azaltım
                    // devam edenleri bölmez, yeni alımı kısar.
                    this_save
                        .dl_manager
                        .set_max_parallel(new_s.max_parallel_downloads as usize);
                }
                this_save.apply_ui_scale();
                crate::theme::set_keyboard_focus_ring(new_s.keyboard_focus_ring);
                this_save.apply_theme_now(&new_s.theme);
                if new_s.show_home_hero != old_s.show_home_hero {
                    this_save.home_dirty.set(true);
                }
                if new_s.cover_quality != old_s.cover_quality {
                    // Kalite değişimi restart ister: dialog → bayrak + bellek
                    // temizliği → restart; silme yeni proseste olur (yarış yok).
                    let dlg_app = this_save.clone_ref();
                    let dialog = adw::MessageDialog::builder()
                        .heading("Kapak Kalitesi Değişti")
                        .body("Diskteki kapaklar silinip uygulama yeniden başlatılsın mı? Yeni kalitedeki kapaklar açılışta indirilir. Devam eden indirmeler kaldığı yerden devam eder.")
                        .close_response("cancel")
                        .default_response("cancel")
                        .build();
                    dialog.set_transient_for(Some(&this_save.window));
                    dialog.add_response("cancel", "Vazgeç");
                    dialog.add_response("restart", "Sil ve Yeniden Başlat");
                    dialog.set_response_appearance("restart", adw::ResponseAppearance::Destructive);
                    dialog.connect_response(None, move |_, resp| {
                        if resp == "restart" {
                            dlg_app.client.request_covers_wipe();
                            dlg_app.covers.reset();
                            crate::restart_app();
                        } else {
                            // Vazgeç: eski ayarı geri yaz, sayfayı tazele.
                            *dlg_app.settings.borrow_mut() = old_s.clone();
                            dlg_app.client.save_settings(&old_s);
                            dlg_app.show_page(&Page::Settings);
                        }
                    });
                    dialog.present();
                }
                let now = std::time::Instant::now();
                let elapsed = now.duration_since(*last_save_c.borrow()).as_millis();
                *last_save_c.borrow_mut() = now;
                if elapsed >= 400 {
                    this_save
                        .ops
                        .info("Ayarlar kaydedildi", "", std::time::Duration::from_secs(2));
                }
            },
            move |path: std::path::PathBuf| {
                let paths = crate::data_management::DataPaths::system();
                match crate::data_management::export_bundle(&paths, &path) {
                    Ok(sum) => this_export.ops.info(
                        "Yedek alındı",
                        &format!(
                            "{} • {} favori, {} takip",
                            path.display(),
                            sum.favorites,
                            sum.follows
                        ),
                        std::time::Duration::from_secs(5),
                    ),
                    Err(e) => this_export.ops.error(
                        "Yedek alınamadı",
                        &e,
                        std::time::Duration::from_secs(8),
                    ),
                }
            },
            move |path: std::path::PathBuf| {
                this_import.show_import_dialog(path);
            },
            move |path: std::path::PathBuf| {
                this_restore.show_import_dialog(path);
            },
            move || {
                let paths = crate::data_management::DataPaths::system();
                match crate::data_management::delete_all_backups(&paths) {
                    Ok(n) => {
                        this_delete.ops.info(
                            "Yedekler silindi",
                            &format!("{n} otomatik yedek kaldırıldı"),
                            std::time::Duration::from_secs(3),
                        );
                        this_delete.show_page(&Page::Settings);
                    }
                    Err(e) => this_delete.ops.error(
                        "Yedekler silinemedi",
                        &e,
                        std::time::Duration::from_secs(6),
                    ),
                }
            },
            move || {
                let paths = crate::data_management::DataPaths::system();
                let backup = match crate::data_management::auto_backup(&paths, "reset") {
                    Ok(path) => path,
                    Err(e) => {
                        this_wipe.ops.error(
                            "Sıfırlama yedeği alınamadı",
                            &e,
                            std::time::Duration::from_secs(8),
                        );
                        return;
                    }
                };
                if let Err(e) = this_wipe.client.wipe_all_data() {
                    this_wipe.ops.error(
                        "Sıfırlama başarısız",
                        &e,
                        std::time::Duration::from_secs(8),
                    );
                    return;
                }
                let defaults = crate::api::Settings::default();
                *this_wipe.settings.borrow_mut() = defaults.clone();
                this_wipe.client.set_cf_clearance(&defaults.cf_clearance);
                crate::theme::set_keyboard_focus_ring(defaults.keyboard_focus_ring);
                this_wipe.apply_theme_now(&defaults.theme);
                this_wipe.apply_ui_scale();
                this_wipe
                    .discord_rpc
                    .configure(crate::discord_rpc::DiscordConfig {
                        enabled: defaults.discord_rpc_enabled,
                        socket: None,
                    });
                this_wipe.dl_manager.clear();
                this_wipe.dl_rows.borrow_mut().clear();
                this_wipe.dl_ui.expanded.borrow_mut().clear();
                this_wipe.dl_ui.selected.borrow_mut().clear();
                this_wipe.dl_ui.query.borrow_mut().clear();
                this_wipe.dl_ui.select_mode.set(false);
                this_wipe.dl_ui.deleting.set(false);
                this_wipe.progress.borrow_mut().clear();
                this_wipe.progress_bars.borrow_mut().clear();
                this_wipe.server_history.borrow_mut().clear();
                this_wipe.ops.info(
                    "Tüm veriler sıfırlandı",
                    &format!("Güvenlik yedeği: {}", backup.display()),
                    std::time::Duration::from_secs(5),
                );
                this_wipe.page_history.borrow_mut().clear();
                this_wipe.page_history.borrow_mut().push(Page::Welcome);
                this_wipe.show_page(&Page::Welcome);
            },
            move || {
                if crate::flatpak::is_flatpak() {
                    this_uninstall.ops.info(
                        "Flatpak Uygulaması",
                        "Verileriniz korunacak. Kaldırmak için terminalde: flatpak uninstall io.github.veilzon.AnimeciX",
                        std::time::Duration::from_secs(10),
                    );
                    return;
                }
                match crate::native_package::uninstall() {
                    Ok(()) => std::process::exit(0),
                    Err(e) => this_uninstall.ops.error(
                        "Kaldırma başarısız",
                        &e,
                        std::time::Duration::from_secs(8),
                    ),
                }
            },
            move || {
                this_check.follow_tick_force();
            },
        );

        scroll.set_child(Some(&view));
        scroll
    }

    /// Seçilen yedeğin özetini gösterir; kullanıcı modu seçince uygular.
    fn show_import_dialog(&self, path: std::path::PathBuf) {
        let bundle = match crate::data_management::read_bundle(&path) {
            Ok(b) => b,
            Err(e) => {
                self.ops
                    .error("Yedek okunamadı", &e, std::time::Duration::from_secs(8));
                return;
            }
        };
        let summary = crate::data_management::summary(&bundle);
        let date = glib::DateTime::from_unix_local(summary.exported_at as i64)
            .ok()
            .and_then(|d| d.format("%d.%m.%Y %H:%M").ok())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "bilinmeyen tarih".to_string());
        let body = format!(
            "Yedek: {date}\nSürüm: {}\n\nFavoriler: {}\nİzlenen bölüm: {}\nGeçmiş: {}\nMaraton: {}\nTakip: {}\n\nHer iki modda da önce mevcut durum otomatik yedeklenir.",
            summary.app_version,
            summary.favorites,
            summary.watched_episodes,
            summary.history,
            summary.marathon,
            summary.follows
        );
        let dialog = adw::MessageDialog::builder()
            .heading("Yedeği İçe Aktar")
            .body(body)
            .close_response("cancel")
            .default_response("cancel")
            .build();
        dialog.set_transient_for(Some(&self.window));
        dialog.add_response("cancel", "İptal");
        dialog.add_response("merge", "Birleştir");
        dialog.add_response("replace", "Tam Geri Yükle");
        dialog.set_response_appearance("replace", adw::ResponseAppearance::Suggested);
        let this = self.clone_ref();
        dialog.connect_response(None, move |_, response| {
            let mode = match response {
                "replace" => Some(crate::data_management::ImportMode::Replace),
                "merge" => Some(crate::data_management::ImportMode::Merge),
                _ => None,
            };
            if let Some(mode) = mode {
                this.apply_import(bundle.clone(), mode);
            }
        });
        dialog.present();
    }

    fn apply_import(
        &self,
        bundle: crate::data_management::BackupBundle,
        mode: crate::data_management::ImportMode,
    ) {
        let paths = crate::data_management::DataPaths::system();
        match crate::data_management::import_bundle(&paths, &bundle, mode) {
            Ok(report) => {
                let new_s = self.client.load_settings();
                *self.settings.borrow_mut() = new_s.clone();
                self.client.set_cf_clearance(&new_s.cf_clearance);
                self.reconcile_follow_after_import(&new_s);
                self.home_dirty.set(true);
                self.ops.info(
                    "Yedek geri yüklendi",
                    &format!("Otomatik yedek: {}", report.auto_backup.display()),
                    std::time::Duration::from_secs(4),
                );
                glib::timeout_add_local_once(
                    std::time::Duration::from_millis(700),
                    crate::restart_app,
                );
            }
            Err(e) => self.ops.error(
                "İçe aktarma başarısız",
                &e,
                std::time::Duration::from_secs(8),
            ),
        }
    }

    fn reconcile_follow_after_import(&self, settings: &crate::api::Settings) {
        let stopped = crate::follow_store::stop_daemon_and_wait(std::time::Duration::from_secs(6));
        crate::follow_store::remove_autostart();
        if !follow_daemon_should_run(settings) {
            return;
        }
        if let Err(e) = crate::desktop::install_follow_autostart() {
            self.ops
                .error("Takip autostart", &e, std::time::Duration::from_secs(6));
        }
        if !stopped {
            self.ops.error(
                "Arka plan takipçisi",
                "Eski takipçi kapanmadı; yeni takipçi başlatılamadı.",
                std::time::Duration::from_secs(8),
            );
            return;
        }
        if let Err(e) = crate::desktop::spawn_follow_daemon() {
            self.ops
                .error("Arka plan takipçisi", &e, std::time::Duration::from_secs(8));
        }
    }

    /// Haberler: kart listesi + sayfalayıcı (Lowell uyarlaması).
    fn build_news_view(&self) -> gtk::ScrolledWindow {
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.add_css_class("clear-scroll");
        let cached = self.news.borrow().clone();
        let Some((items, _total, last)) = cached else {
            let sp = components::create_status_page(
                "Yükleniyor…",
                "Haberler getiriliyor.",
                "view-list-symbolic",
            );
            scroll.set_child(Some(&sp));
            return scroll;
        };
        if items.is_empty() {
            let sp = components::create_status_page(
                "Haber Yok",
                "Şu anda gösterilecek haber bulunamadı.",
                "view-list-symbolic",
            );
            scroll.set_child(Some(&sp));
            return scroll;
        }
        let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
        root.set_margin_top(12);
        root.set_margin_bottom(18);
        root.set_margin_start(12);
        root.set_margin_end(12);
        for n in &items {
            let card = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            card.add_css_class("card");
            card.add_css_class("history-item-card");
            card.set_margin_top(3);
            card.set_margin_bottom(3);
            if let Some(img_url) = n.image.clone().or_else(|| n.backdrop.clone()) {
                let pic = self.covers.cover_picture(Some(&img_url), 120, 68);
                pic.set_valign(gtk::Align::Center);
                card.append(&pic);
            }
            let vb = gtk::Box::new(gtk::Orientation::Vertical, 4);
            vb.set_valign(gtk::Align::Center);
            vb.set_hexpand(true);
            let title = gtk::Label::new(Some(&n.title));
            title.add_css_class("title-4");
            title.set_xalign(0.0);
            title.set_wrap(true);
            title.set_lines(2);
            title.set_ellipsize(gtk::pango::EllipsizeMode::End);
            vb.append(&title);
            let date_txt = match crate::api::split_iso(&n.created_at) {
                Some((y, m, d, hh, mm)) => {
                    format!("{d:02}.{m:02}.{y} {hh:02}:{mm:02}")
                }
                None => n.created_at.clone(),
            };
            let date = gtk::Label::new(Some(&date_txt));
            date.add_css_class("dim-label");
            date.set_xalign(0.0);
            vb.append(&date);
            let more = gtk::Label::new(Some("Devamını oku →"));
            more.add_css_class("dim-label");
            more.set_xalign(0.0);
            vb.append(&more);
            card.append(&vb);
            // Dokun → tam metin dialogu (tek tık: çoklu basış hem diyalog
            // açıp hem gövdede select-all tetiklemesin).
            let this = self.clone_ref();
            let nn = n.clone();
            let gesture = gtk::GestureClick::new();
            gesture.connect_pressed(move |_, n_press, _, _| {
                if n_press != 1 {
                    return;
                }
                this.open_news_dialog(&nn);
            });
            card.add_controller(gesture);
            root.append(&card);
        }
        let cur = self.news_page.get();
        if last > 1 {
            let pager = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            pager.set_halign(gtk::Align::Center);
            pager.set_margin_top(8);
            let prev_btn = gtk::Button::from_icon_name("go-previous-symbolic");
            prev_btn.add_css_class("flat");
            prev_btn.add_css_class("circular");
            prev_btn.set_sensitive(cur > 1);
            let next_btn = gtk::Button::from_icon_name("go-next-symbolic");
            next_btn.add_css_class("flat");
            next_btn.add_css_class("circular");
            next_btn.set_sensitive(cur < last);
            let lbl = gtk::Label::new(Some(&format!("{cur} / {last}")));
            lbl.add_css_class("dim-label");
            lbl.set_valign(gtk::Align::Center);
            {
                let this = self.clone_ref();
                prev_btn.connect_clicked(move |_| {
                    this.fetch_news(cur.saturating_sub(1).max(1));
                });
            }
            {
                let this = self.clone_ref();
                next_btn.connect_clicked(move |_| {
                    this.fetch_news(cur + 1);
                });
            }
            pager.append(&prev_btn);
            pager.append(&lbl);
            pager.append(&next_btn);
            root.append(&pager);
        }
        scroll.set_child(Some(&root));
        scroll
    }

    /// Haber tam metin dialogu (satıra dokununca açılır).
    pub fn open_news_dialog(&self, n: &api::NewsItem) {
        let dlg = adw::Window::new();
        dlg.set_title(Some("Haber"));
        dlg.set_modal(true);
        dlg.set_transient_for(Some(&self.window));
        dlg.set_default_size(560, 600);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let titlebar = adw::HeaderBar::new();
        let title = adw::WindowTitle::new("Haber", "");
        titlebar.set_title_widget(Some(&title));
        root.append(&titlebar);

        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.set_hexpand(true);
        scroll.set_vexpand(true);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        let body_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
        body_box.set_margin_top(16);
        body_box.set_margin_bottom(18);
        body_box.set_margin_start(18);
        body_box.set_margin_end(18);
        if let Some(img_url) = n.image.clone().or_else(|| n.backdrop.clone()) {
            let pic = self.covers.cover_picture(Some(&img_url), 480, 270);
            pic.set_halign(gtk::Align::Center);
            body_box.append(&pic);
        }
        let title_lbl = gtk::Label::new(Some(&n.title));
        title_lbl.add_css_class("title-2");
        title_lbl.set_xalign(0.0);
        title_lbl.set_wrap(true);
        body_box.append(&title_lbl);
        let date_txt = match crate::api::split_iso(&n.created_at) {
            Some((y, m, d, hh, mm)) => format!("{d:02}.{m:02}.{y} {hh:02}:{mm:02}"),
            None => n.created_at.clone(),
        };
        let date = gtk::Label::new(Some(&date_txt));
        date.add_css_class("dim-label");
        date.set_xalign(0.0);
        body_box.append(&date);
        let body = gtk::Label::new(Some(n.body.trim()));
        body.add_css_class(&format!(
            "news-font-{}",
            self.settings.borrow().news_font_size
        ));
        body.set_xalign(0.0);
        body.set_wrap(true);
        body.set_selectable(true);
        body_box.append(&body);
        scroll.set_child(Some(&body_box));
        root.append(&scroll);
        dlg.set_content(Some(&root));
        dlg.present();
        // Açılışta seçim sıfırla (kopyalamaya izin ver, select-all gösterme).
        let body_c = body.clone();
        glib::idle_add_local_once(move || {
            body_c.select_region(0, 0);
        });
    }

    /// Profil başlığı: banner + avatar + isim (taze veriyle kurulur).
    /// Hesap sayfası (gecici-yerel): giriş özellikleri derlenmedi.
    fn build_account_view(&self) -> gtk::ScrolledWindow {
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.add_css_class("clear-scroll");
        scroll.set_hexpand(true);
        scroll.set_vexpand(true);
        scroll.set_child(Some(&components::create_status_page(
            "Hesap Devre Dışı",
            "Bu derlemede giriş özellikleri yok (yerel mod).",
            "avatar-default-symbolic",
        )));
        scroll
    }
    fn build_calendar_view(&self) -> gtk::ScrolledWindow {
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.add_css_class("clear-scroll");
        let cached = self.calendar.borrow().clone();
        let Some(days) = cached else {
            let sp = components::create_status_page(
                "Yükleniyor…",
                "Yayın takvimi getiriliyor.",
                "x-office-calendar-symbolic",
            );
            scroll.set_child(Some(&sp));
            return scroll;
        };
        if !days.iter().any(|d| !d.episodes.is_empty()) {
            let sp = components::create_status_page(
                "Takvim Boş",
                "Bu hafta yayınlanan bölüm bulunamadı.",
                "x-office-calendar-symbolic",
            );
            scroll.set_child(Some(&sp));
            return scroll;
        }

        let root = gtk::Box::new(gtk::Orientation::Vertical, 14);
        root.set_margin_top(12);
        root.set_margin_bottom(18);
        root.set_margin_start(12);
        root.set_margin_end(12);

        let followed = crate::follow_store::followed_ids();

        // Arama çubuğu + sonuç sayacı.
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let entry = gtk::SearchEntry::new();
        entry.set_placeholder_text(Some("Takvimde ara…"));
        entry.set_hexpand(true);
        bar.append(&entry);
        let count = gtk::Label::new(None);
        count.add_css_class("dim-label");
        bar.append(&count);
        root.append(&bar);

        let mut total = 0usize;
        let groups: Rc<RefCell<Vec<(gtk::Box, Vec<(gtk::Widget, String)>)>>> =
            Rc::new(RefCell::new(Vec::new()));
        let follow_btns: Rc<RefCell<Vec<(Vec<u64>, glib::WeakRef<gtk::Button>)>>> =
            Rc::new(RefCell::new(Vec::new()));

        for day in &days {
            if day.episodes.is_empty() {
                continue;
            }
            let day_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let head_txt = match crate::api::split_iso(&day.date) {
                Some((y, m, d, _, _)) => format!("{d:02}.{m:02}.{y}"),
                None => day.date.clone(),
            };
            let head = gtk::Label::new(Some(&head_txt));
            head.add_css_class("shelf-title");
            head.set_xalign(0.0);
            head.set_margin_start(4);
            day_box.append(&head);
            let mut rows: Vec<(gtk::Widget, String)> = Vec::new();
            for ce in &day.episodes {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                row.add_css_class("history-item-card");
                row.set_margin_top(3);
                row.set_margin_bottom(3);
                row.set_margin_start(4);
                row.set_margin_end(4);
                let poster = ce.poster.clone().or_else(|| ce.title.poster.clone());
                let pic = self.covers.cover_picture(poster.as_deref(), 96, 54);
                pic.set_valign(gtk::Align::Center);
                let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                content.set_hexpand(true);
                content.append(&pic);
                let vb = gtk::Box::new(gtk::Orientation::Vertical, 2);
                vb.set_valign(gtk::Align::Center);
                vb.set_hexpand(true);
                let name_text = if ce.title.is_movie() {
                    if ce.name.trim().is_empty() {
                        format!("{} · Film", ce.title.name)
                    } else {
                        format!("{} · {}", ce.title.name, ce.name)
                    }
                } else {
                    format!(
                        "{} S{:02}E{:02} · {}",
                        ce.title.name, ce.season, ce.episode, ce.name
                    )
                };
                let name = gtk::Label::new(Some(&name_text));
                name.add_css_class("title-4");
                name.set_xalign(0.0);
                name.set_single_line_mode(true);
                name.set_ellipsize(gtk::pango::EllipsizeMode::End);
                vb.append(&name);
                let time_txt = match crate::api::split_iso(&ce.release_date) {
                    Some((_, _, _, hh, mm)) => format!("{hh:02}:{mm:02}"),
                    None => String::new(),
                };
                if !time_txt.is_empty() {
                    let tm = gtk::Label::new(Some(&time_txt));
                    tm.add_css_class("dim-label");
                    tm.set_xalign(0.0);
                    vb.append(&tm);
                }
                let mut group_ids: Vec<u64> = vec![ce.title.id];
                group_ids.extend(ce.alt_title_ids.iter().copied());
                group_ids.sort_unstable();
                group_ids.dedup();
                let following = group_ids.iter().any(|id| followed.contains(id));
                content.append(&vb);
                row.append(&content);
                if !ce.title.is_movie() {
                    let follow_btn = components::follow_button(following);
                    let fid = ce.title.id;
                    let alt_ids = ce.alt_title_ids.clone();
                    let group = group_ids.clone();
                    let fname = ce.title.name.clone();
                    let fposter = ce.poster.clone().or_else(|| ce.title.poster.clone());
                    let ftype = ce.title.title_type.clone();
                    let fseasons = ce.title.season_count.map(|s| s.max(0) as u64);
                    let this_f = self.clone_ref();
                    let all_btns = follow_btns.clone();
                    follow_btn.connect_clicked(move |b| {
                        let now = crate::follow_store::now_secs();
                        let following = crate::follow_store::toggle_group(
                            fid,
                            &alt_ids,
                            crate::follow_store::FollowedTitle {
                                title_id: fid,
                                name: fname.clone(),
                                poster: fposter.clone(),
                                title_type: ftype.clone(),
                                notify: true,
                                added_at: now,
                                season_count: fseasons,
                            },
                        );
                        components::set_follow_state(b, following);
                        for (ids, weak) in all_btns.borrow().iter() {
                            if ids.iter().any(|id| group.contains(id)) {
                                if let Some(other) = weak.upgrade() {
                                    components::set_follow_state(&other, following);
                                }
                            }
                        }
                        this_f.ops.info(
                            if following {
                                "Yayın takibine eklendi"
                            } else {
                                "Yayın takibinden çıkarıldı"
                            },
                            if following {
                                "Yeni bölüm çıkınca haber vereceğim."
                            } else {
                                ""
                            },
                            std::time::Duration::from_secs(3),
                        );
                        if following {
                            this_f.follow_tick();
                        }
                    });
                    follow_btns
                        .borrow_mut()
                        .push((group_ids.clone(), follow_btn.downgrade()));
                    row.append(&follow_btn);
                }
                let t = ce.title.clone();
                let alt = ce.alt_title_ids.clone();
                let this = self.clone_ref();
                let gesture = gtk::GestureClick::new();
                gesture.connect_pressed(move |_, _, _, _| {
                    this.open_episodes_alt(t.clone(), alt.clone());
                });
                content.add_controller(gesture);

                let hay = crate::calendar_feed::search_haystack(
                    &ce.title.name,
                    &ce.aliases,
                    &ce.name,
                    ce.season,
                    ce.episode,
                );
                let row_w: gtk::Widget = row.clone().upcast();
                rows.push((row_w, hay));
                day_box.append(&row);
                total += 1;
            }
            groups.borrow_mut().push((day_box.clone(), rows));
            root.append(&day_box);
        }

        let no_match = gtk::Label::new(Some("Aramanızla eşleşen bölüm yok."));
        no_match.add_css_class("dim-label");
        no_match.set_margin_top(12);
        no_match.set_visible(false);
        root.append(&no_match);

        let apply: Rc<dyn Fn(&str)> = {
            let groups = groups.clone();
            let count = count.clone();
            let no_match = no_match.clone();
            Rc::new(move |text: &str| {
                let q = views::tr_fold(text);
                let mut visible_total = 0usize;
                for (day_box, rows) in groups.borrow().iter() {
                    let mut day_visible = false;
                    for (widget, hay) in rows {
                        let vis = q.is_empty() || views::tr_fold(hay).contains(&q);
                        widget.set_visible(vis);
                        if vis {
                            day_visible = true;
                            visible_total += 1;
                        }
                    }
                    day_box.set_visible(day_visible);
                }
                if q.is_empty() {
                    count.set_text(&format!("{total} bölüm"));
                } else {
                    count.set_text(&format!("{visible_total} / {total} bölüm"));
                }
                no_match.set_visible(!q.is_empty() && visible_total == 0);
            })
        };

        {
            let apply = apply.clone();
            let query_state = self.calendar_query.clone();
            entry.connect_search_changed(move |e| {
                let text = e.text().to_string();
                *query_state.borrow_mut() = text.clone();
                apply(&text);
            });
        }

        let initial = self.calendar_query.borrow().clone();
        if !initial.is_empty() {
            entry.set_text(&initial);
        }
        apply(&initial);

        scroll.set_child(Some(&root));
        scroll
    }

    /// Keşfet: tip/sıra filtresi + ızgara + sayfalayıcı (Lowell uyarlaması).
    fn build_kesfet_view(&self) -> gtk::ScrolledWindow {
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.add_css_class("clear-scroll");
        let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
        root.set_margin_top(12);
        root.set_margin_bottom(18);
        root.set_margin_start(12);
        root.set_margin_end(12);

        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        bar.set_valign(gtk::Align::Center);
        let type_list = gtk::StringList::new(&["Tümü", "Anime", "Film"]);
        let type_drop = gtk::DropDown::new(Some(type_list), None::<gtk::Expression>);
        type_drop.set_tooltip_text(Some("Tür"));
        type_drop.set_valign(gtk::Align::Center);
        let order_list = gtk::StringList::new(
            &crate::api::DISCOVER_ORDERS
                .iter()
                .map(|(l, _)| *l)
                .collect::<Vec<_>>(),
        );
        let order_drop = gtk::DropDown::new(Some(order_list), None::<gtk::Expression>);
        order_drop.set_tooltip_text(Some("Sıralama"));
        order_drop.set_valign(gtk::Align::Center);
        let stream_check = gtk::CheckButton::with_label("Sadece izlenebilenler");
        stream_check.set_valign(gtk::Align::Center);
        let apply_btn = gtk::Button::with_label("Filtrele");
        apply_btn.add_css_class("suggested-action");
        apply_btn.set_valign(gtk::Align::Center);
        // Mevcut filtreyi kontrollere yansıt.
        {
            let f = self.discover_filter.borrow();
            type_drop.set_selected(match f.title_type.as_deref() {
                Some("anime") => 1,
                Some("movie") => 2,
                _ => 0,
            });
            let oi = crate::api::DISCOVER_ORDERS
                .iter()
                .position(|(_, o)| f.order.as_deref() == *o)
                .unwrap_or(0) as u32;
            order_drop.set_selected(oi);
            stream_check.set_active(f.only_streamable);
        }
        bar.append(&type_drop);
        bar.append(&order_drop);
        bar.append(&stream_check);
        bar.append(&apply_btn);
        root.append(&bar);
        {
            let this = self.clone_ref();
            let type_drop_c = type_drop.clone();
            let order_drop_c = order_drop.clone();
            let stream_check_c = stream_check.clone();
            apply_btn.connect_clicked(move |_| {
                {
                    let mut f = this.discover_filter.borrow_mut();
                    f.title_type = match type_drop_c.selected() {
                        1 => Some("anime".to_string()),
                        2 => Some("movie".to_string()),
                        _ => None,
                    };
                    f.order = crate::api::DISCOVER_ORDERS
                        .get(order_drop_c.selected() as usize)
                        .and_then(|(_, o)| *o)
                        .map(|s| s.to_string());
                    f.only_streamable = stream_check_c.is_active();
                    f.page = 1;
                }
                *this.discover.borrow_mut() = None;
                this.fetch_discover();
            });
        }

        let cached = self.discover.borrow().clone();
        let Some((items, total, last)) = cached else {
            let sp = components::create_status_page(
                "Yükleniyor…",
                "Keşfet sonuçları getiriliyor.",
                "view-grid-symbolic",
            );
            scroll.set_child(Some(&sp));
            return scroll;
        };
        let counter = gtk::Label::new(Some(&format!("{total} başlık")));
        counter.add_css_class("dim-label");
        counter.set_xalign(1.0);
        counter.set_margin_end(4);
        root.append(&counter);

        let flow = gtk::FlowBox::new();
        flow.set_halign(gtk::Align::Center);
        flow.set_valign(gtk::Align::Start);
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_activate_on_single_click(false);
        flow.set_column_spacing(16);
        flow.set_row_spacing(20);
        // Ev kuantumu: büyük kapaklar + sütun disiplini (arama 140 kalır).
        flow.set_max_children_per_line(self.grid_cols.get());
        flow.set_min_children_per_line(1);
        let cw = self.card_w.get();
        for t in &items {
            flow.append(&self.create_title_card_sized(t, cw));
        }
        root.append(&flow);

        let cur = self.discover_filter.borrow().page.max(1);
        if last > 1 {
            let pager = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            pager.set_halign(gtk::Align::Center);
            pager.set_margin_top(8);
            let prev_btn = gtk::Button::from_icon_name("go-previous-symbolic");
            prev_btn.add_css_class("flat");
            prev_btn.add_css_class("circular");
            prev_btn.set_sensitive(cur > 1);
            let next_btn = gtk::Button::from_icon_name("go-next-symbolic");
            next_btn.add_css_class("flat");
            next_btn.add_css_class("circular");
            next_btn.set_sensitive(cur < last);
            let lbl = gtk::Label::new(Some(&format!("{cur} / {last}")));
            lbl.add_css_class("dim-label");
            lbl.set_valign(gtk::Align::Center);
            {
                let this = self.clone_ref();
                prev_btn.connect_clicked(move |_| {
                    {
                        let mut f = this.discover_filter.borrow_mut();
                        f.page = f.page.saturating_sub(1).max(1);
                    }
                    *this.discover.borrow_mut() = None;
                    this.fetch_discover();
                });
            }
            {
                let this = self.clone_ref();
                next_btn.connect_clicked(move |_| {
                    {
                        let mut f = this.discover_filter.borrow_mut();
                        f.page += 1;
                    }
                    *this.discover.borrow_mut() = None;
                    this.fetch_discover();
                });
            }
            pager.append(&prev_btn);
            pager.append(&lbl);
            pager.append(&next_btn);
            root.append(&pager);
        }
        scroll.set_child(Some(&root));
        scroll
    }

    fn build_search_view(&self) -> gtk::ScrolledWindow {
        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.add_css_class("clear-scroll");
        let results = self.search_results.borrow();

        if results.is_empty() {
            let sp = components::create_status_page(
                "Sonuç Bulunamadı",
                "Arama sorgunuza uygun anime, dizi veya film bulunamadı.",
                "system-search-symbolic",
            );
            scroll.set_child(Some(&sp));
            return scroll;
        }

        let flow = gtk::FlowBox::new();
        flow.set_margin_top(12);
        flow.set_margin_bottom(18);
        flow.set_margin_start(12);
        flow.set_margin_end(12);
        flow.set_halign(gtk::Align::Center);
        flow.set_valign(gtk::Align::Start);
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_activate_on_single_click(false);
        flow.set_column_spacing(16);
        flow.set_row_spacing(20);

        for t in results.iter() {
            let btn = self.create_title_card(t);
            flow.append(&btn);
        }

        scroll.set_child(Some(&flow));
        scroll
    }

    pub(crate) fn spawn<F, R>(&self, f: F)
    where
        F: FnOnce(Arc<Client>) -> R + Send + 'static,
        R: FnOnce() -> Msg + Send + 'static,
    {
        self.spawn_inner(f, true);
    }

    /// `busy` göstergesini kendisi kapatmayan sürüm; nesil kontrolü
    /// yapan çağrılar (bölüm listesi) yükleme durumunu kendi yönetir.
    fn spawn_quiet<F, R>(&self, f: F)
    where
        F: FnOnce(Arc<Client>) -> R + Send + 'static,
        R: FnOnce() -> Msg + Send + 'static,
    {
        self.spawn_inner(f, false);
    }

    fn spawn_inner<F, R>(&self, f: F, finish_busy: bool)
    where
        F: FnOnce(Arc<Client>) -> R + Send + 'static,
        R: FnOnce() -> Msg + Send + 'static,
    {
        let c = self.client.clone();
        let (tx, rx) = std::sync::mpsc::channel::<Msg>();
        std::thread::spawn(move || {
            let res_fn = f(c);
            let _ = tx.send(res_fn());
        });
        let this = self.clone_ref();
        glib::idle_add_local(move || match rx.try_recv() {
            Ok(msg) => {
                if finish_busy {
                    this.busy(false);
                }
                this.handle_msg(msg);
                glib::ControlFlow::Break
            }
            Err(_) => glib::ControlFlow::Continue,
        });
    }

    fn handle_msg(&self, msg: Msg) {
        match msg {
            Msg::Cats(res) => match res {
                Ok(cats) => {
                    *self.cats.borrow_mut() = cats;
                    self.home_dirty.set(true);
                    self.schedule_layout_rebuild();
                }
                Err(e) => self.show_error(&e),
            },
            Msg::Clips(res) => match res {
                Ok(clips) => {
                    *self.clips.borrow_mut() = clips;
                    if self.page_history.borrow().last() == Some(&Page::Home) {
                        self.home_dirty.set(true);
                        self.schedule_layout_rebuild();
                    }
                }
                Err(e) => eprintln!("[CLIPS] akış alınamadı: {e}"),
            },
            Msg::Search(res) => match res {
                Ok(results) => self.show_search_results(results),
                Err(e) => self.show_error(&e),
            },
            Msg::News(page, res) => match res {
                Ok((items, total, last)) => {
                    *self.news.borrow_mut() = Some((items, total, last));
                    self.news_page.set(page);
                    if self.page_history.borrow().last() == Some(&Page::News) {
                        self.show_page(&Page::News);
                    }
                }
                Err(e) => self.show_error(&e),
            },
            Msg::Calendar(res) => match res {
                Ok(days) => {
                    *self.calendar.borrow_mut() = Some(days);
                    if self.page_history.borrow().last() == Some(&Page::Calendar) {
                        self.show_page(&Page::Calendar);
                    }
                }
                Err(e) => self.show_error(&e),
            },
            Msg::FollowEpisodes(res) => {
                let manual = self.follow_refresh_pending.replace(false);
                let now = crate::follow_store::now_secs();
                let mut ust = crate::follow_store::load_ui_status();
                ust.last_check = now;
                match &res {
                    Ok(_) => {
                        ust.last_success = now;
                        ust.last_error.clear();
                    }
                    Err(e) => {
                        ust.last_error = e.chars().take(200).collect();
                    }
                }
                crate::follow_store::save_ui_status(&ust);
                match res {
                    Ok(rows) => {
                        self.process_follow_rows(&rows);
                        if manual {
                            self.ops.info(
                                "Takip kontrol edildi",
                                &format!("{} bölüm listesi", rows.len()),
                                std::time::Duration::from_secs(2),
                            );
                        }
                    }
                    Err(e) => {
                        if manual {
                            self.show_error(&e);
                        } else {
                            eprintln!("[WATCH] bölüm listesi alınamadı: {e}");
                        }
                    }
                }
            }
            Msg::Discover(res) => match res {
                Ok((items, total, last)) => {
                    *self.discover.borrow_mut() = Some((items, total, last));
                    if self.page_history.borrow().last() == Some(&Page::Kesfet) {
                        self.show_page(&Page::Kesfet);
                    }
                }
                Err(e) => self.show_error(&e),
            },
            Msg::Eps(gen, title, res, replace) => {
                if gen != self.ep_open_gen.get() {
                    return;
                }
                self.busy(false);
                match res {
                    Ok(eps) => {
                        if replace {
                            self.replace_title_eps(title, eps);
                        } else {
                            self.show_title_eps(title, eps);
                        }
                    }
                    Err(e) => self.show_error(&e),
                }
            }
            Msg::Play(title, ep, res) => match res {
                Ok(src) => self.play_candidates(
                    &title,
                    &ep,
                    &src.candidates,
                    &src.fast_embeds,
                    &src.fallback_embeds,
                    &src.labels,
                    &src.fallback_labels,
                    &src.fansubs,
                    src.fansub_id,
                    src.plan,
                ),
                Err(e) => self.show_error(&e),
            },
            Msg::NextEp(title, res) => match res {
                Ok(ep) => self.play(&title, &ep),
                Err(e) => {
                    self.ops.error(&e, "", std::time::Duration::from_secs(3));
                }
            },
            Msg::FansubsLoaded {
                title,
                ep,
                fansubs,
                default_template,
            } => match fansubs {
                Ok(list) => self.after_fansubs_loaded(title, ep, list, default_template),
                Err(e) => self.show_error(&e),
            },
            Msg::PlayQualities {
                title,
                ep,
                fs,
                rest,
                quals,
            } => {
                self.busy(false);
                match quals {
                    Err(_) => self.play_with_fansub_inner(&title, &ep, &fs, rest, None),
                    Ok(list) => {
                        let labels: Vec<String> = list.iter().map(|q| q.label.clone()).collect();
                        let title_c = title.clone();
                        let ep_c = ep.clone();
                        let this_c = self.clone_ref();
                        crate::ui::play_quality_dialog::show_play_quality_dialog(
                            &self.window,
                            &format!(
                                "{} — {}",
                                title.name,
                                components::episode_label_compact_for(
                                    title.title_type.as_deref(),
                                    ep.season,
                                    ep.episode,
                                    &ep.name
                                )
                            ),
                            &labels,
                            move |choice| match choice {
                                crate::ui::play_quality_dialog::PlayChoice::Cancelled => {}
                                crate::ui::play_quality_dialog::PlayChoice::Best => {
                                    this_c.play_with_fansub_inner(
                                        &title_c,
                                        &ep_c,
                                        &fs,
                                        rest.clone(),
                                        None,
                                    );
                                }
                                crate::ui::play_quality_dialog::PlayChoice::Quality(label) => {
                                    let forced = list.iter().find(|q| q.label == label).cloned();
                                    this_c.play_with_fansub_inner(
                                        &title_c,
                                        &ep_c,
                                        &fs,
                                        rest.clone(),
                                        forced,
                                    );
                                }
                            },
                        );
                    }
                }
            }
            Msg::DlLists {
                title,
                quality,
                items,
                is_single,
            } => {
                let with_subs: Vec<(Episode, Vec<api::FansubInfo>)> =
                    items.into_iter().filter(|(_, l)| !l.is_empty()).collect();
                if with_subs.is_empty() {
                    self.ops.error(
                        "Uyarı",
                        "⚠️ Seçili bölümlerde çeviri bulunamadı",
                        std::time::Duration::from_secs(6),
                    );
                    return;
                }
                // "Her bölümde sor" kapalıysa ilk çevirmenle sessizce devam.
                if !self.settings.borrow().fansub_ask_each_time {
                    let auto: Vec<(Episode, api::FansubInfo)> = with_subs
                        .into_iter()
                        .map(|(ep, mut l)| (ep, l.remove(0)))
                        .collect();
                    let title_c = title.clone();
                    let quality_c = quality.clone();
                    let this_c = self.clone_ref();
                    let dir = this_c.effective_download_dir();
                    let series = crate::download::sanitize_filename(&title_c.name);
                    let is_movie_c = title_c.is_movie();
                    self.spawn(move |c| {
                        let mut recs = Vec::new();
                        let mut skipped = Vec::new();
                        for (ep, fs) in &auto {
                            match crate::download::resolve_for_download(
                                &c, &dir, title_c.id, &series, ep, fs, &quality_c, is_movie_c,
                            ) {
                                Ok(rec) => recs.push(rec),
                                Err(e) => {
                                    eprintln!("[DL] çözümleme atlandı: {e}");
                                    let ep_label = components::episode_label_compact_for(
                                        title_c.title_type.as_deref(),
                                        ep.season,
                                        ep.episode,
                                        &ep.name,
                                    );
                                    skipped.push(format!("{ep_label}: {e}"));
                                }
                            }
                        }
                        move || Msg::DlBatchResolved(recs, skipped, is_single)
                    });
                    return;
                }
                let quality_c = quality.clone();
                let this_c = self.clone_ref();
                let dir = this_c.effective_download_dir();
                let series = crate::download::sanitize_filename(&title.name);
                let title_type_c = title.title_type.clone();
                let is_movie_c = title.is_movie();
                crate::ui::flashcard::show_flashcard_wizard(
                    &self.window,
                    &title,
                    with_subs,
                    move |done| {
                        if done.is_empty() {
                            return;
                        }
                        let dir_c = dir.clone();
                        let series_c = series.clone();
                        let quality_cc = quality_c.clone();
                        let title_id_c = title.id;
                        let title_type_d = title_type_c.clone();
                        this_c.spawn(move |c| {
                            let mut recs = Vec::new();
                            let mut skipped = Vec::new();
                            for (ep, fs) in &done {
                                match crate::download::resolve_for_download(
                                    &c,
                                    &dir_c,
                                    title_id_c,
                                    &series_c,
                                    ep,
                                    fs,
                                    &quality_cc,
                                    is_movie_c,
                                ) {
                                    Ok(rec) => recs.push(rec),
                                    Err(e) => {
                                        eprintln!("[DL] çözümleme atlandı: {e}");
                                        let ep_label = components::episode_label_compact_for(
                                            title_type_d.as_deref(),
                                            ep.season,
                                            ep.episode,
                                            &ep.name,
                                        );
                                        skipped.push(format!("{ep_label}: {e}"));
                                    }
                                }
                            }
                            move || Msg::DlBatchResolved(recs, skipped, is_single)
                        });
                    },
                );
            }
            Msg::DlBatchResolved(recs, skipped, is_single) => {
                let n = recs.len();
                let quiet = !is_single;
                // Chapter'sız kaynaklar için API planını arka planda yakala.
                // VeilzonSubs MKV'sinde chapter'lar dosyada olduğu için gerek yok.
                let backfill: Vec<_> = recs
                    .iter()
                    .filter(|r| r.skip.is_none() && r.title_id != 0)
                    .cloned()
                    .collect();
                for rec in recs {
                    self.dl_manager.enqueue(rec, quiet);
                }
                self.backfill_download_skips(backfill);
                // Sayaç yalnızca topluda; tekil indirmeler İndirilenler sayfasında görünür.
                if !is_single && n > 0 {
                    self.ops.info(
                        &format!("{n} bölüm kuyruğa eklendi"),
                        "",
                        std::time::Duration::from_secs(3),
                    );
                }
                if !skipped.is_empty() {
                    let shown: Vec<&str> = skipped.iter().take(3).map(|s| s.as_str()).collect();
                    let more = if skipped.len() > 3 {
                        format!(" +{}", skipped.len() - 3)
                    } else {
                        String::new()
                    };
                    self.ops.info(
                        &format!("Atlanan: {}{more}", shown.join(", ")),
                        "",
                        std::time::Duration::from_secs(5),
                    );
                }
            }
        }
    }

    pub(crate) fn open_watch_party_dialog(&self) {
        let name_hint = self.settings.borrow().watch_party_name.clone();
        let this = self.clone_ref();
        crate::ui::watch_party::present(&self.window, &name_hint, move |action| {
            let (name, guest) = match action {
                crate::ui::watch_party::WatchPartyAction::Create { name } => {
                    this.room.borrow_mut().create(&name);
                    (name, false)
                }
                crate::ui::watch_party::WatchPartyAction::Join { invite, name } => {
                    this.room.borrow_mut().join(invite, &name);
                    (name, true)
                }
            };
            {
                let mut settings = this.settings.borrow_mut();
                settings.watch_party_name = name;
                let snapshot = settings.clone();
                drop(settings);
                this.client.save_settings(&snapshot);
            }
            this.room_panel.set_active(true, guest);
            this.room_panel.open();
            this.refresh_room_ui();
            let page = this
                .page_history
                .borrow()
                .last()
                .cloned()
                .unwrap_or(Page::Home);
            this.publish_room_content(&page);
            this.sync_room_player();
            this.refresh_room_sidebar();
            this.sync_discord_presence();
        });
    }

    /// Oda panelini açar/kapatır; oda yoksa lobiyi gösterir.
    pub(crate) fn toggle_room_panel(&self) {
        let active = self.room.borrow().is_active();
        if active {
            let opening = !self.room_panel.is_open();
            self.room_panel.toggle();
            if opening {
                self.room.borrow_mut().unread = false;
                self.refresh_room_ui();
            }
            self.refresh_room_sidebar();
            self.sync_room_player();
        } else {
            self.room_panel.set_active(false, false);
            self.room_panel.toggle();
            self.refresh_room_sidebar();
        }
    }

    pub(crate) fn leave_room(&self) {
        eprintln!("[WATCHPARTY] odadan ayrılıyor");
        self.room_leaving.set(true);
        self.room.borrow_mut().leave();
        self.room_panel.set_active(false, false);
        self.room_panel.open();
        self.sync_room_player();
        self.refresh_room_sidebar();
        self.sync_discord_presence();
        self.ops.info(
            "Birlikte İzle",
            "Odadan ayrıldın",
            std::time::Duration::from_secs(3),
        );
    }

    fn room_chat(&self, text: &str) {
        self.room.borrow_mut().chat(text);
        if self.room_panel.is_open() {
            self.room.borrow_mut().unread = false;
            self.refresh_room_sidebar();
        }
    }

    fn start_room_ptt(&self) {
        if self.room.borrow().ptt_active() {
            return;
        }
        eprintln!("[WATCHPARTY] PTT basıldı");
        if !self.room.borrow().mic_ok() {
            self.room_panel.set_ptt(false, false);
            return;
        }
        match self.room.borrow_mut().set_ptt(true) {
            Ok(()) => self.room_panel.set_ptt(true, true),
            Err(e) => {
                self.room_panel.set_ptt(false, false);
                self.ops
                    .error("Birlikte İzle", &e, std::time::Duration::from_secs(4));
            }
        }
    }

    fn stop_room_ptt(&self) {
        if self.room.borrow().ptt_active() {
            eprintln!("[WATCHPARTY] PTT bırakıldı");
        }
        let _ = self.room.borrow_mut().set_ptt(false);
        self.room_panel.set_ptt(false, self.room.borrow().mic_ok());
    }

    fn wire_room_ui(&self) {
        let Some(weak) = self.self_weak.borrow().clone() else {
            return;
        };
        {
            let w = weak.clone();
            self.room_panel.create_btn.connect_clicked(move |_| {
                if let Some(app) = w.upgrade() {
                    app.open_watch_party_dialog();
                }
            });
        }
        {
            let w = weak.clone();
            self.room_panel.leave_btn.connect_clicked(move |_| {
                if let Some(app) = w.upgrade() {
                    app.leave_room();
                }
            });
        }
        {
            let w = weak.clone();
            self.room_panel.invite_btn.connect_clicked(move |_| {
                let Some(app) = w.upgrade() else { return };
                let invite = app.room.borrow().invite.clone();
                if let Some(invite) = invite {
                    crate::ui::watch_party::present_invite(&app.window, &invite);
                }
            });
        }
        {
            let w = weak.clone();
            self.room_panel.join_btn.connect_clicked(move |_| {
                if let Some(app) = w.upgrade() {
                    app.follow_host_content();
                }
            });
        }
        {
            let w = weak.clone();
            self.room_panel.chat_entry.connect_activate(move |entry| {
                let Some(app) = w.upgrade() else { return };
                let text = entry.text().trim().to_string();
                if !text.is_empty() {
                    app.room_chat(&text);
                    entry.set_text("");
                }
            });
        }

        let ctrl = gtk::EventControllerKey::new();
        ctrl.set_propagation_phase(gtk::PropagationPhase::Capture);
        {
            let w = weak.clone();
            ctrl.connect_key_pressed(move |_, key, _, mods| {
                let Some(app) = w.upgrade() else {
                    return glib::Propagation::Proceed;
                };
                if key != gtk::gdk::Key::v {
                    return glib::Propagation::Proceed;
                }
                let blocked = gtk::gdk::ModifierType::CONTROL_MASK
                    | gtk::gdk::ModifierType::ALT_MASK
                    | gtk::gdk::ModifierType::SUPER_MASK
                    | gtk::gdk::ModifierType::HYPER_MASK
                    | gtk::gdk::ModifierType::META_MASK;
                if mods.intersects(blocked) || !app.room.borrow().is_active() {
                    return glib::Propagation::Proceed;
                }
                let player_page =
                    matches!(app.page_history.borrow().last(), Some(Page::Player { .. }));
                if !player_page && !app.room_panel.is_open() {
                    return glib::Propagation::Proceed;
                }
                if let Some(focus) = gtk::prelude::RootExt::focus(&app.window) {
                    if focus.is::<gtk::Text>() || focus.is::<gtk::Entry>() {
                        return glib::Propagation::Proceed;
                    }
                }
                app.start_room_ptt();
                glib::Propagation::Stop
            });
        }
        {
            let w = weak.clone();
            ctrl.connect_key_released(move |_, key, _, _| {
                if let Some(app) = w.upgrade() {
                    if key == gtk::gdk::Key::v {
                        app.stop_room_ptt();
                    }
                }
            });
        }
        self.window.add_controller(ctrl);
        self.start_room_pump();
    }

    fn start_room_pump(&self) {
        let Some(weak) = self.self_weak.borrow().clone() else {
            return;
        };
        glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            if let Some(app) = weak.upgrade() {
                app.pump_room();
            }
            glib::ControlFlow::Continue
        });
        let weak_presence = self.self_weak.borrow().clone();
        if let Some(weak_presence) = weak_presence {
            glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
                if let Some(app) = weak_presence.upgrade() {
                    app.apply_phone_progress();
                    app.sync_discord_presence();
                }
                glib::ControlFlow::Continue
            });
        }
    }

    fn pump_room(&self) {
        let discord_changed = self.poll_discord_events();
        let events = { self.room.borrow_mut().poll() };
        let had_room_events = !events.is_empty();
        let mut refresh_panel = false;
        let mut stop_guest = false;
        for event in events {
            match event {
                crate::watch_party::Event::Me(_)
                | crate::watch_party::Event::Joined { .. }
                | crate::watch_party::Event::Peers(_) => {
                    refresh_panel = true;
                }
                crate::watch_party::Event::Invite(invite) => {
                    let show = {
                        let mut room = self.room.borrow_mut();
                        if room.invite_shown {
                            false
                        } else {
                            room.invite_shown = true;
                            true
                        }
                    };
                    if show {
                        crate::ui::watch_party::present_invite(&self.window, &invite);
                    }
                    refresh_panel = true;
                }
                crate::watch_party::Event::Chat(msg) => {
                    self.room_panel.append_chat(&msg);
                    if self.room_panel.is_open() {
                        self.room.borrow_mut().unread = false;
                    }
                    self.refresh_room_sidebar();
                }
                crate::watch_party::Event::Content(content) => {
                    if self.room.borrow().is_guest()
                        && content.kind == ContentKind::Watching
                        && !self.content_is_current(&content)
                    {
                        let same_title = matches!(
                            self.page_history.borrow().last(),
                            Some(Page::Player { title, .. })
                                if content.title_id == Some(title.id)
                        );
                        if same_title {
                            self.follow_host_content();
                        } else {
                            self.ops.info(
                                "Birlikte İzle",
                                &format!("Host {} izliyor · oda panelinden katıl", content.label()),
                                std::time::Duration::from_secs(5),
                            );
                        }
                    }
                    refresh_panel = true;
                }
                crate::watch_party::Event::Error(e) => {
                    self.room_leaving.set(false);
                    self.ops
                        .error("Birlikte İzle", &e, std::time::Duration::from_secs(6));
                    refresh_panel = true;
                }
                crate::watch_party::Event::Closed => {
                    let was_leaving = self.room_leaving.replace(false);
                    if !was_leaving {
                        self.ops.info(
                            "Birlikte İzle",
                            "Oda kapandı",
                            std::time::Duration::from_secs(3),
                        );
                    }
                    if self.room.borrow().is_guest() {
                        stop_guest = true;
                    }
                    refresh_panel = true;
                }
                _ => {}
            }
        }
        // Host oynatmayı durdurdu ya da oda kapandı: misafirde kalan
        // oynatıcıyı kapat. Sinyal, yeni bir bölüm açılmadan önce
        // tüketildiği için eski stop yeni oynatmayı öldürmez.
        let stop_requested = self.room.borrow_mut().take_stop_request();
        if stop_guest || stop_requested {
            self.stop_guest_player();
        }
        if refresh_panel {
            self.refresh_room_ui();
        }
        self.sync_room_player();
        self.refresh_room_sidebar();
        if let Some(e) = self.room.borrow_mut().mic_error.take() {
            self.ops.error(
                "Birlikte İzle",
                &format!("Mikrofon/ses açılamadı: {e}"),
                std::time::Duration::from_secs(6),
            );
        }
        if had_room_events || discord_changed {
            self.sync_discord_presence();
        }
    }

    /// Misafirde kalan oynatıcıyı kapatır (host durdurdu ya da oda kapandı).
    fn stop_guest_player(&self) {
        if !self.room.borrow().is_guest() {
            return;
        }
        let on_player = matches!(self.page_history.borrow().last(), Some(Page::Player { .. }));
        self.shutdown_player();
        if on_player {
            self.go_back();
        }
    }

    fn refresh_room_ui(&self) {
        let (active, guest, me, peers, status, content, invite, ptt, mic) = {
            let r = self.room.borrow();
            (
                r.is_active(),
                r.is_guest(),
                r.me.clone(),
                r.peers.clone(),
                r.status.clone(),
                r.content.clone(),
                r.invite.is_some(),
                r.ptt_active(),
                r.mic_ok(),
            )
        };
        self.room_panel.set_active(active, guest);
        self.room_panel.set_people(me.as_ref(), &peers);
        self.room_panel.set_status(&status);
        let can_join = active && guest && !self.content_is_current(&content);
        self.room_panel.set_content(&content, can_join);
        self.room_panel
            .set_invite_visible(active && !guest && invite);
        self.room_panel.set_ptt(ptt, mic);
        self.refresh_room_sidebar();
    }

    /// Telefondan eşitlenen güncel ilerlemeyi bölüm listesi çubuklarına yansıtır.
    fn apply_phone_progress(&self) {
        let Some(p) = crate::sync::recent_phone_activity() else {
            return;
        };
        if p.title_id == 0 || p.season == 0 || p.episode == 0 || p.duration_ms == 0 {
            return;
        }
        let key = format!("{}:{}:{}", p.title_id, p.season, p.episode);
        let pos = p.position_ms as f64 / 1000.0;
        let dur = p.duration_ms as f64 / 1000.0;
        self.progress.borrow_mut().insert(key.clone(), (pos, dur));
        let Some(entry) = self.progress_bars.borrow().get(&key).cloned() else {
            return;
        };
        let already = *entry.watched.borrow();
        let (fraction, text) = crate::app::episode_bar_display(false, pos, dur);
        if already || fraction >= 0.9 {
            if !already {
                *entry.watched.borrow_mut() = true;
            }
            entry.bar.set_fraction(1.0);
            entry.bar.set_visible(true);
            entry.label.set_text("İzlendi");
            entry.label.set_visible(true);
        } else if let Some(text) = text {
            entry.bar.set_fraction(fraction);
            entry.bar.set_visible(true);
            entry.label.set_text(&text);
            entry.label.set_visible(true);
        }
    }

    fn sync_discord_presence(&self) {
        let room = self.room.borrow();
        let page = self.page_history.borrow().last().cloned();
        let activity = match page {
            Some(Page::Player { title, ep }) => {
                let state = crate::discord_rpc::episode_state(
                    ep.season,
                    ep.episode,
                    &ep.name,
                    title.is_movie(),
                );
                let image = title.backdrop.as_deref().or(title.poster.as_deref());
                let mut activity = crate::discord_rpc::Activity::from_playback(
                    &title.name,
                    &state,
                    0.0,
                    0.0,
                    false,
                    image,
                );
                if room.is_active() {
                    let party = room
                        .discord_party()
                        .map(|(id, size)| crate::discord_rpc::ActivityParty { id, size });
                    activity = activity.with_room_presence(party, room.discord_join_secret());
                }
                Some(activity)
            }
            _ if room.is_active() => {
                let mut activity = crate::discord_rpc::Activity::lobby(room.count() as u32);
                let party = room
                    .discord_party()
                    .map(|(id, size)| crate::discord_rpc::ActivityParty { id, size });
                activity = activity.with_room_presence(party, room.discord_join_secret());
                Some(activity)
            }
            _ => crate::sync::recent_phone_activity().map(|p| {
                let state = crate::discord_rpc::episode_state(
                    p.season,
                    p.episode,
                    &p.episode_name,
                    p.is_movie,
                );
                crate::discord_rpc::Activity::from_playback(
                    &p.title,
                    &state,
                    0.0,
                    0.0,
                    false,
                    p.image.as_deref(),
                )
            }),
        };

        if let Some(activity) = activity {
            self.discord_rpc.set_activity(activity);
        } else {
            self.discord_rpc.clear();
        }
    }

    fn can_accept_discord_join(&self) -> bool {
        let room = self.room.borrow();
        room.is_host()
            && room.count() < crate::watch_party::types::MAX_PEERS
            && room.discord_join_secret().is_some()
    }

    fn queue_discord_join_request(&self, user_id: String, user_name: String) {
        if !self.can_accept_discord_join() {
            self.discord_rpc.respond_join(&user_id, false);
            self.ops.info(
                "Birlikte İzle",
                &format!("{user_name} katılamadı: oda dolu veya host değilsin"),
                std::time::Duration::from_secs(4),
            );
            return;
        }
        self.discord_join_queue
            .borrow_mut()
            .push((user_id, user_name));
        self.show_next_discord_join_request();
    }

    fn show_next_discord_join_request(&self) {
        if self.discord_join_open.get() {
            return;
        }
        let Some((user_id, user_name)) = self.discord_join_queue.borrow_mut().pop() else {
            return;
        };
        let Some(weak) = self.self_weak.borrow().clone() else {
            return;
        };

        self.discord_join_open.set(true);
        let dialog = adw::MessageDialog::builder()
            .heading("Birlikte İzle isteği")
            .body(format!(
                "{user_name} Discord üzerinden odana katılmak istiyor."
            ))
            .build();
        dialog.add_response("reject", "Reddet");
        dialog.add_response("accept", "Kabul Et");
        dialog.set_response_appearance("accept", adw::ResponseAppearance::Suggested);
        dialog.set_response_appearance("reject", adw::ResponseAppearance::Destructive);
        dialog.set_close_response("reject");
        dialog.set_default_response(Some("accept"));
        dialog.set_transient_for(Some(&self.window));
        dialog.set_modal(true);

        let dialog_c = dialog.clone();
        glib::timeout_add_seconds_local_once(30, move || {
            if dialog_c.is_visible() {
                dialog_c.response("reject");
            }
        });

        let queue = self.discord_join_queue.clone();
        let open = self.discord_join_open.clone();
        let rpc = self.discord_rpc.clone();
        let weak = weak.clone();
        dialog.connect_response(None, move |_, response| {
            open.set(false);
            let accept = response == "accept";
            if let Some(app) = weak.upgrade() {
                if accept && !app.can_accept_discord_join() {
                    rpc.respond_join(&user_id, false);
                    app.ops.error(
                        "Birlikte İzle",
                        "Katılma isteği kabul edilemedi: oda dolu veya host değilsin",
                        std::time::Duration::from_secs(4),
                    );
                } else {
                    rpc.respond_join(&user_id, accept);
                    let message = if accept {
                        format!("{user_name} için Discord daveti gönderildi")
                    } else {
                        format!("{user_name} isteği reddedildi")
                    };
                    app.ops
                        .info("Birlikte İzle", &message, std::time::Duration::from_secs(4));
                }
                if !queue.borrow().is_empty() {
                    let w = weak.clone();
                    glib::idle_add_local_once(move || {
                        if let Some(app) = w.upgrade() {
                            app.show_next_discord_join_request();
                        }
                    });
                }
            }
        });
        self.window.present();
        dialog.present();
    }

    fn handle_discord_join_secret(&self, secret: &str, discord_name: Option<&str>) {
        if self.room.borrow().is_active() {
            self.ops.info(
                "Birlikte İzle",
                "Zaten bir odadasın; önce mevcut odadan ayrıl",
                std::time::Duration::from_secs(4),
            );
            return;
        }
        let invite = match crate::watch_party::Invite::decode(secret) {
            Ok(invite) => invite,
            Err(e) => {
                self.ops.error(
                    "Birlikte İzle",
                    &format!("Discord daveti okunamadı: {e}"),
                    std::time::Duration::from_secs(5),
                );
                return;
            }
        };
        if invite.is_expired(crate::watch_party::invite::now_ms()) {
            self.ops.error(
                "Birlikte İzle",
                "Discord davetinin süresi dolmuş",
                std::time::Duration::from_secs(5),
            );
            return;
        }
        let name = {
            let settings = self.settings.borrow();
            let name = settings.watch_party_name.trim();
            if !name.is_empty() {
                name.to_string()
            } else {
                discord_name
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or("Discord")
                    .to_string()
            }
        };
        self.room.borrow_mut().join(invite, &name);
        self.room_panel.set_active(true, true);
        self.room_panel.open();
        self.refresh_room_ui();
        self.sync_room_player();
        self.refresh_room_sidebar();
        self.sync_discord_presence();
        self.ops.info(
            "Birlikte İzle",
            "Discord davetiyle odaya katılındı",
            std::time::Duration::from_secs(4),
        );
    }

    fn poll_discord_events(&self) -> bool {
        let mut changed = false;
        for event in self.discord_rpc.poll_events() {
            changed = true;
            match event {
                crate::discord_rpc::DiscordEvent::JoinRequest { user_id, user_name } => {
                    self.queue_discord_join_request(user_id, user_name)
                }
                crate::discord_rpc::DiscordEvent::Join { secret, user_name } => {
                    self.handle_discord_join_secret(&secret, Some(&user_name))
                }
                crate::discord_rpc::DiscordEvent::Error { message } => {
                    eprintln!("[DISCORD] {message}");
                }
                crate::discord_rpc::DiscordEvent::Ready { .. } => {}
            }
        }
        changed
    }

    pub(crate) fn handle_discord_launch_uri(&self) {
        if let Some(uri) = crate::discord_rpc::take_launch_uri() {
            eprintln!("[DISCORD] başlatma URI'si: {uri}");
            if let Some(secret) = crate::discord_rpc::secret_from_launch_uri(&uri) {
                self.handle_discord_join_secret(&secret, None);
            }
        }
    }

    fn refresh_room_sidebar(&self) {
        let (active, count, unread) = {
            let r = self.room.borrow();
            (r.is_active(), r.count(), r.unread)
        };
        if let Some(side) = self.room_side.borrow().as_ref() {
            side.badge.set_visible(active);
            side.badge.remove_css_class("unread");
            if unread {
                side.badge.add_css_class("unread");
            }
            if active {
                side.btn.add_css_class("room-active");
            } else {
                side.btn.remove_css_class("room-active");
            }
            side.btn.set_tooltip_text(Some(&if active {
                format!("Birlikte İzle · {count} kişi")
            } else {
                "Birlikte İzle".to_string()
            }));
        }
    }

    fn sync_room_player(&self) {
        let (active, guest, count, unread) = {
            let r = self.room.borrow();
            (r.is_active(), r.is_guest(), r.count(), r.unread)
        };
        if let Some(player) = self.player.borrow().as_ref() {
            player.set_room_guest(active && guest);
            player.set_room_indicator(active, count, unread);
        }
    }

    fn content_is_current(&self, content: &RoomContent) -> bool {
        match self.page_history.borrow().last() {
            Some(Page::Player { title, ep }) => {
                content.kind == ContentKind::Watching
                    && content.title_id == Some(title.id)
                    && content.season == Some(ep.season)
                    && content.episode == Some(ep.episode)
            }
            _ => false,
        }
    }

    fn publish_room_content(&self, page: &Page) {
        if !self.room.borrow().is_host() {
            return;
        }
        let content = match page {
            Page::Welcome => RoomContent::browsing("Karşılama"),
            Page::Home => RoomContent::browsing("Ana Sayfa"),
            Page::Kesfet => RoomContent::browsing("Keşfet"),
            Page::Favs => RoomContent::browsing("Favoriler"),
            Page::Marathon => RoomContent::browsing("Maraton"),
            Page::History => RoomContent::browsing("Geçmiş"),
            Page::Stats => RoomContent::browsing("İstatistikler"),
            Page::Calendar => RoomContent::browsing("Takvim"),
            Page::News => RoomContent::browsing("Haberler"),
            Page::Downloads => RoomContent::browsing("İndirilenler"),
            Page::Settings => RoomContent::browsing("Ayarlar"),
            Page::Search => RoomContent::browsing("Arama"),
            Page::Account => RoomContent::browsing("Hesap"),
            Page::Shortcuts => RoomContent::browsing("Kısayollar"),
            Page::Episodes { title, .. } => RoomContent::choosing_episode(
                title.id,
                title.name.clone(),
                title.title_type.clone().unwrap_or_default(),
            ),
            Page::Movie { title, .. } => RoomContent::choosing_title(
                title.id,
                title.name.clone(),
                title.title_type.clone().unwrap_or_default(),
            ),
            Page::Player { title, .. } if title.id == 0 => RoomContent::browsing("Klipler"),
            Page::Player { title, ep } => RoomContent::watching(
                title.id,
                title.name.clone(),
                title.title_type.clone().unwrap_or_default(),
                ep.season,
                ep.episode,
                ep.name.clone(),
            ),
        };
        self.room.borrow_mut().publish_content(content.clone());
        self.room_panel.set_content(&content, false);
        self.refresh_room_sidebar();
    }

    pub(crate) fn follow_host_content(&self) {
        let content = self.room.borrow().content.clone();
        if content.kind != ContentKind::Watching {
            return;
        }
        let (Some(title_id), Some(season), Some(episode)) =
            (content.title_id, content.season, content.episode)
        else {
            return;
        };
        let title = Title {
            id: title_id,
            name: content.title_name.clone(),
            title_type: if content.title_type.is_empty() {
                None
            } else {
                Some(content.title_type.clone())
            },
            ..Default::default()
        };
        let ep = Episode {
            season,
            episode,
            name: content.episode_name.clone(),
        };
        self.play(&title, &ep);
        self.sync_room_player();
        self.refresh_room_ui();
    }

    pub fn open_episodes(&self, title: Title) {
        self.open_episodes_alt(title, Vec::new());
    }

    /// Takvimden açılan birleşik kayıt: tutulan başlıkta bölüm listesi boşsa
    /// grubun diğer kimliklerini sırayla dener (kopya kayıt fallback'i).
    pub fn open_episodes_alt(&self, title: Title, alt_ids: Vec<u64>) {
        let gen = self.ep_open_gen.get().wrapping_add(1);
        self.ep_open_gen.set(gen);
        self.busy(true);
        self.spawn_quiet(move |c| {
            // Yalnızca güvenilir sezon sayısı varsa paralel başlat: aksi
            // halde `episodes` kaç sezon çekeceğini bilemez.
            let raw_seasons = title.season_count.unwrap_or(0);
            let parallel = raw_seasons > 0 || title.is_movie();
            let (mut enriched, mut res) = if parallel {
                let (enriched, mut res) = std::thread::scope(|scope| {
                    let enrich = scope.spawn(|| c.enrich_title(&title));
                    let eps = scope.spawn(|| c.episodes(&title));
                    (enrich.join().unwrap(), eps.join().unwrap())
                });
                // Zenginleştirme daha fazla sezon bulduysa eksikleri tamamla:
                // ilk istek çoğu zaman önbellekten döner, yalnız yenisi gider.
                if enriched.season_count.unwrap_or(0) > raw_seasons {
                    res = c.episodes(&enriched);
                }
                (enriched, res)
            } else {
                let enriched = c.enrich_title(&title);
                let res = c.episodes(&enriched);
                (enriched, res)
            };
            let primary_empty = matches!(res.as_ref(), Ok(eps) if eps.is_empty());
            if primary_empty {
                for alt in &alt_ids {
                    let mut candidate = title.clone();
                    candidate.id = *alt;
                    let cand_enriched = c.enrich_title(&candidate);
                    if let Ok(cand_eps) = c.episodes(&cand_enriched) {
                        if !cand_eps.is_empty() {
                            enriched = cand_enriched;
                            res = Ok(cand_eps);
                            break;
                        }
                    }
                }
            }
            move || Msg::Eps(gen, enriched.clone(), res, false)
        });
    }

    /// Bölümleri cache'i atlayarak yeniler ve mevcut sayfayı yerinde değiştirir.
    pub fn refresh_episodes(&self, title: Title) {
        let gen = self.ep_open_gen.get().wrapping_add(1);
        self.ep_open_gen.set(gen);
        self.busy(true);
        self.spawn_quiet(move |c| {
            let enriched = c.enrich_title(&title);
            let res = c.episodes_fresh(&enriched);
            move || Msg::Eps(gen, enriched.clone(), res, true)
        });
    }

    /// Yenilenen bölüm listesini geçmişe yeni sayfa eklemeden değiştirir.
    fn replace_title_eps(&self, title: Title, eps: Vec<Episode>) {
        let title_id = title.id;
        let page = if eps.is_empty() || title.is_movie() {
            Page::Movie { title, eps }
        } else {
            Page::Episodes { title, eps }
        };
        {
            let mut st = self.page_history.borrow_mut();
            let same_title = matches!(
                st.last(),
                Some(Page::Episodes { title: t, .. }) | Some(Page::Movie { title: t, .. })
                    if t.id == title_id
            );
            if !same_title {
                return;
            }
            st.pop();
            push_page_history(&mut st, page.clone());
        }
        self.show_page(&page);
    }

    /// Tek bölüm indirme akışı: kalite sor + çevirmenleri önden çek.
    /// Takip düğmesi: durumu dosyadan okur, tıklamada günceller.
    pub(crate) fn make_follow_button(&self, title: &Title) -> gtk::Button {
        let following = crate::follow_store::is_followed(title.id);
        let b = components::follow_button(following);
        let tid = title.id;
        let name = title.name.clone();
        let poster = title.poster.clone();
        let title_type = title.title_type.clone();
        let season_count = title.season_count.map(|s| s.max(0) as u64);
        let this = self.clone_ref();
        b.connect_clicked(move |btn| {
            let now = crate::follow_store::now_secs();
            let following =
                crate::follow_store::toggle_follow(crate::follow_store::FollowedTitle {
                    title_id: tid,
                    name: name.clone(),
                    poster: poster.clone(),
                    title_type: title_type.clone(),
                    notify: true,
                    added_at: now,
                    season_count,
                });
            components::set_follow_state(btn, following);
            this.ops.info(
                if following {
                    "Yayın takibine eklendi"
                } else {
                    "Yayın takibinden çıkarıldı"
                },
                if following {
                    "Yeni bölüm çıkınca haber vereceğim."
                } else {
                    ""
                },
                std::time::Duration::from_secs(3),
            );
            if following {
                this.follow_tick();
            }
        });
        b
    }

    /// Pencere aktifliğini izler: aktifken `gui-active.lock` tutulur, daemon
    /// masaüstü bildirimi göndermez. Ayrıca 5 dakikalık takip turu kurulur.
    fn start_follow_watch(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.window
            .connect_notify_local(Some("is-active"), move |w, _| {
                if let Some(app) = weak.upgrade() {
                    if w.is_active() {
                        if app.gui_active_lock.borrow().is_none() {
                            *app.gui_active_lock.borrow_mut() =
                                crate::follow_store::try_gui_active_lock();
                        }
                        app.follow_tick();
                    } else {
                        *app.gui_active_lock.borrow_mut() = None;
                    }
                }
            });
        if self.window.is_active() {
            *self.gui_active_lock.borrow_mut() = crate::follow_store::try_gui_active_lock();
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_seconds_local_once(15, move || {
            if let Some(app) = weak.upgrade() {
                app.follow_tick();
            }
        });
        let weak = Rc::downgrade(self);
        glib::timeout_add_seconds_local_once(45, move || {
            if let Some(app) = weak.upgrade() {
                app.follow_tick();
            }
        });
        let weak = Rc::downgrade(self);
        glib::timeout_add_seconds_local(300, move || {
            if let Some(app) = weak.upgrade() {
                app.follow_tick();
            }
            glib::ControlFlow::Continue
        });
    }

    /// Takip turu: bölüm listelerini tazele, yeni bölümleri deftere işle,
    /// pencere aktifse uygulama içi bildirim göster. Ağ hatasında sessiz geçer.
    fn follow_tick(&self) {
        let (watch, autostart) = {
            let s = self.settings.borrow();
            (s.calendar_watch, s.calendar_watch_autostart)
        };
        if !watch {
            return;
        }
        // Eski sürüm/oturumlarda autostart girdisi kaybolmuş olabilir.
        // Ayar açıksa kendini onar ve arka plan takipçisini çalıştır.
        if autostart && !crate::flatpak::is_flatpak() {
            if !crate::follow_store::autostart_installed() {
                if let Err(e) = crate::desktop::install_follow_autostart() {
                    eprintln!("[WATCH] autostart kurulamadı: {e}");
                }
            }
            if !crate::follow_store::daemon_running() {
                if let Err(e) = crate::desktop::spawn_follow_daemon() {
                    eprintln!("[WATCH] arka plan takipçisi başlatılamadı: {e}");
                }
            }
        }
        if self.window.is_active() && self.gui_active_lock.borrow().is_none() {
            *self.gui_active_lock.borrow_mut() = crate::follow_store::try_gui_active_lock();
        }
        let follows = crate::follow_store::load_follows();
        if follows.corrupt && !self.follow_warned.replace(true) {
            self.ops.info(
                "Takip listesi okunamadı",
                "Bozuk follows.json yedeklendi; yapımları yeniden takibe alabilirsin.",
                std::time::Duration::from_secs(8),
            );
        }
        if !follows.schema_ok || follows.items.is_empty() {
            return;
        }
        let now = crate::follow_store::now_secs();
        if self.window.is_active() {
            let (pending, unread) = crate::follow_store::with_ledger_locked(|l| {
                let pending = crate::follow_store::claim_due(l, now, 3);
                crate::follow_store::mark_sent(l, &pending, now);
                let unread = crate::follow_store::claim_in_app_unread(l, now, 6);
                (pending, unread)
            })
            .unwrap_or_default();
            self.present_follow_claims(pending, unread);
        }
        let interval = self.settings.borrow().calendar_watch_interval.max(15) * 60;
        if now.saturating_sub(self.follow_last_fetch.get()) >= interval {
            self.follow_last_fetch.set(now);
            self.fetch_follow_episodes_background(false);
        }
    }

    /// Takip edilen yapımların bölüm listelerini arka planda çeker.
    fn fetch_follow_episodes_background(&self, manual: bool) {
        if manual {
            self.follow_refresh_pending.set(true);
        }
        let follows = crate::follow_store::load_follows();
        if follows.items.is_empty() {
            return;
        }
        self.spawn(move |c| {
            let now = crate::follow_store::now_secs();
            let mut rows = Vec::new();
            let mut errors = Vec::new();
            for follow in follows.items.iter().filter(|f| f.notify) {
                let row_res = if manual {
                    c.follow_episode_rows_fresh(follow, now)
                } else {
                    c.follow_episode_rows(follow, now)
                };
                match row_res {
                    Ok(mut list) => rows.append(&mut list),
                    Err(e) => errors.push(format!("{}: {e}", follow.name)),
                }
            }
            let result = if rows.is_empty() && !errors.is_empty() {
                Err(errors.join("; "))
            } else {
                Ok(rows)
            };
            move || Msg::FollowEpisodes(result)
        });
    }

    /// Bölüm listesinden gelen satırları deftere işler ve uygulama içi
    /// bildirimi gösterir.
    fn process_follow_rows(&self, rows: &[crate::follow_store::CalendarRow]) {
        if rows.is_empty() {
            return;
        }
        let follows = crate::follow_store::load_follows();
        if !follows.schema_ok || follows.items.is_empty() {
            return;
        }
        let now = crate::follow_store::now_secs();
        let active = self.window.is_active();
        let mut new_titles = Vec::new();
        let mut new_count = 0usize;
        let (pending, unread) = crate::follow_store::with_ledger_locked(|l| {
            let report = crate::follow_store::detect_new_report(&follows, l, rows, now);
            new_titles = report.titles;
            new_count = report.queued;
            let mut pending = Vec::new();
            if active {
                pending = crate::follow_store::claim_due(l, now, 3);
                crate::follow_store::mark_sent(l, &pending, now);
            }
            let unread = if active {
                crate::follow_store::claim_in_app_unread(l, now, 6)
            } else {
                Vec::new()
            };
            (pending, unread)
        })
        .unwrap_or_default();
        // Yeni bölüm çıkan yapıların bölüm cache'ini düşür; sayfa açıksa
        // listeyi hemen yerinde tazele.
        if new_count > 0 {
            eprintln!("[WATCH] {new_count} yeni bölüm algılandı");
        }
        for tid in &new_titles {
            self.client.invalidate_episodes_cache(*tid);
        }
        if !new_titles.is_empty() {
            let current = match self.page_history.borrow().last() {
                Some(Page::Episodes { title, .. }) | Some(Page::Movie { title, .. }) => {
                    Some(title.clone())
                }
                _ => None,
            };
            if let Some(title) = current {
                if new_titles.contains(&title.id) {
                    self.refresh_episodes(title);
                }
            }
        }
        self.present_follow_claims(pending, unread);
    }

    fn present_follow_claims(
        &self,
        pending: Vec<crate::follow_store::Claim>,
        unread: Vec<crate::follow_store::Claim>,
    ) {
        let mut claims = pending;
        for claim in unread {
            if !claims.iter().any(|c| {
                c.title_id == claim.title_id
                    && c.season == claim.season
                    && c.episode == claim.episode
            }) {
                claims.push(claim);
            }
        }
        if !claims.is_empty() {
            self.show_follow_toast(&claims);
            let _ = crate::follow_store::with_ledger_locked(|l| {
                crate::follow_store::mark_in_app_seen(l, &claims);
            });
        }
    }

    /// "Şimdi Kontrol Et": sonucu bekleyip defteri işler.
    fn follow_tick_force(&self) {
        if !self.settings.borrow().calendar_watch {
            self.ops.info(
                "Yayın takibi kapalı",
                "Ayarlardan ana anahtarı aç.",
                std::time::Duration::from_secs(3),
            );
            return;
        }
        if crate::follow_store::load_follows().items.is_empty() {
            self.ops.info(
                "Takip listesi boş",
                "Takvimden bir yapımı takibe al.",
                std::time::Duration::from_secs(3),
            );
            return;
        }
        self.follow_last_fetch.set(crate::follow_store::now_secs());
        self.fetch_follow_episodes_background(true);
    }

    fn show_follow_toast(&self, claims: &[crate::follow_store::Claim]) {
        if claims.len() == 1 {
            let c = &claims[0];
            let detail = if c.episode_name.is_empty() {
                format!("S{:02}E{:02}", c.season, c.episode)
            } else {
                format!("S{:02}E{:02} · {}", c.season, c.episode, c.episode_name)
            };
            self.ops.info(
                &format!("Yeni bölüm: {}", c.title_name),
                &detail,
                std::time::Duration::from_secs(7),
            );
        } else {
            let names: Vec<&str> = claims
                .iter()
                .take(3)
                .map(|c| c.title_name.as_str())
                .collect();
            self.ops.info(
                &format!("{} yapımda yeni bölüm", claims.len()),
                &names.join(", "),
                std::time::Duration::from_secs(7),
            );
        }
    }

    pub(crate) fn download_episode(&self, title: Title, ep: Episode) {
        if title.is_movie() {
            self.download_movie(title);
            return;
        }
        let this_q = self.clone_ref();
        let this = self.clone_ref();
        this_q.ask_download_quality(move |quality| {
            if let Some(quality) = quality {
                this.start_download_prefetch(title.clone(), vec![ep.clone()], quality, true);
            }
        });
    }

    /// Film indirmesi tek kaynak üzerinden yürür; bölüm/çevirmen aramaz.
    pub(crate) fn download_movie(&self, title: Title) {
        let this = self.clone_ref();
        self.ask_download_quality(move |quality| {
            let Some(quality) = quality else { return };
            let title = title.clone();
            let dir = this.effective_download_dir();
            this.busy(true);
            this.spawn(move |c| {
                let res = c.resolve_movie(title.id).map(|url| {
                    let series = crate::download::sanitize_filename(&title.name);
                    // Film kaynağı kalite etiketi taşımıyor; istenen kaliteyi
                    // doğrulanmış gibi yazma. Uzantıyı da URL'den koru.
                    let label = "en iyi";
                    let ext = crate::download::media_extension(&url);
                    let dest = dir.join(&series).join(format!(
                        "{} [{}].{ext}",
                        series,
                        crate::download::sanitize_filename(label)
                    ));
                    crate::download::DownloadRecord {
                        id: format!("film:{}:{quality}", title.id),
                        title_id: title.id,
                        title: series,
                        season: 1,
                        episode: 1,
                        is_movie: true,
                        ep_name: title.name.clone(),
                        fansub: String::new(),
                        quality: label.to_string(),
                        url,
                        referer: None,
                        dest,
                        total: 0,
                        have: 0,
                        status: crate::download::DownloadStatus::Queued,
                        skip: None,
                    }
                });
                move || match res {
                    Ok(rec) => Msg::DlBatchResolved(vec![rec], Vec::new(), true),
                    Err(e) => {
                        eprintln!("[DL] film çözülemedi: {e}");
                        Msg::DlBatchResolved(Vec::new(), vec![e], true)
                    }
                }
            });
        });
    }

    /// Chapter içermeyen indirmeler için skip planını arka planda çekip
    /// kaydeder; indirme/oynatma kritik yolunu bloklamaz.
    fn backfill_download_skips(&self, recs: Vec<crate::download::DownloadRecord>) {
        let pending: Vec<(String, u64, u64, u64)> = recs
            .into_iter()
            .filter(|r| r.skip.is_none() && r.title_id != 0)
            .map(|r| (r.id, r.title_id, r.season, r.episode))
            .collect();
        if pending.is_empty() {
            return;
        }
        let client = self.client.clone();
        let manager = self.dl_manager.clone();
        let secret = self.settings.borrow().official_skip_secret.clone();
        std::thread::spawn(move || {
            for (id, title_id, season, episode) in pending {
                if let Some(plan) = crate::skip::fetch_plan_for_embeds(
                    &client,
                    title_id,
                    season,
                    episode,
                    &[],
                    &[],
                    &secret,
                ) {
                    manager.set_skip(&id, plan);
                }
            }
        });
    }

    pub(crate) fn ask_download_quality(&self, cb: impl Fn(Option<String>) + 'static) {
        let dialog = adw::MessageDialog::builder()
            .heading("İndirme Kalitesi")
            .body("Bu indirme için hangi kalite kullanılsın?")
            .close_response("cancel")
            .default_response("best")
            .build();
        dialog.set_transient_for(Some(&self.window));
        dialog.add_response("cancel", "İptal");
        dialog.add_response("best", "En iyi");
        dialog.add_response("1080p", "1080p");
        dialog.add_response("720p", "720p");
        dialog.add_response("480p", "480p");
        dialog.set_response_appearance("best", adw::ResponseAppearance::Suggested);
        dialog.connect_response(None, move |_, resp| match resp {
            "best" | "1080p" | "720p" | "480p" => cb(Some(resp.to_string())),
            _ => cb(None),
        });
        dialog.present();
    }

    /// Bölüm listesinin çevirmenlerini worker'da önden çeker.
    fn start_download_prefetch(
        &self,
        title: Title,
        eps: Vec<Episode>,
        quality: String,
        is_single: bool,
    ) {
        self.busy(true);
        let title_c = title.clone();
        self.spawn(move |c| {
            let mut items = Vec::new();
            let prefer_first = matches!(quality.as_str(), "1080p" | "best");
            for ep in &eps {
                let mut fansubs = c
                    .list_fansubs(title_c.id, ep.episode, ep.season)
                    .unwrap_or_default();
                // Oynatmayla aynı sentetik kaynak indirmeye de eklenir.
                // 1080p/best seçiliyse doğrudan 1080p MKV öne alınır.
                crate::veilzonsubs::attach_for_episode(&mut fansubs, &title_c, ep, prefer_first);
                items.push((ep.clone(), fansubs));
            }
            move || Msg::DlLists {
                title: title_c,
                quality,
                items,
                is_single,
            }
        });
    }

    pub fn open_search_popup(&self) {
        self.open_search_popup_with("");
    }

    /// Headbar hapından devredilen metinle açılır (boşsa boş açılır;
    /// doluysa arama hemen başlar).
    pub fn open_search_popup_with(&self, initial: &str) {
        let dlg = adw::Window::new();
        dlg.set_title(Some("Ara"));
        dlg.set_modal(true);
        dlg.set_transient_for(Some(&self.window));
        dlg.set_default_size(520, 560);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let titlebar = adw::HeaderBar::new();
        let title = adw::WindowTitle::new("Ara", "");
        titlebar.set_title_widget(Some(&title));
        // Kapatma: HeaderBar'ın native pencere kontrolleri yeterli
        // (çift X olmaması için özel buton yok).
        root.append(&titlebar);

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header.set_margin_top(0);
        header.set_margin_bottom(12);
        header.set_margin_start(12);
        header.set_margin_end(12);
        let entry = gtk::SearchEntry::new();
        entry.set_placeholder_text(Some("Anime veya dizi ara…"));
        entry.set_hexpand(true);
        header.append(&entry);
        root.append(&header);

        let scroll = gtk::ScrolledWindow::new();
        crate::ui::smooth_scroll::attach(&scroll);
        scroll.set_hexpand(true);
        scroll.set_vexpand(true);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        let results = gtk::Box::new(gtk::Orientation::Vertical, 6);
        results.set_margin_top(10);
        results.set_margin_bottom(12);
        results.set_margin_start(12);
        results.set_margin_end(12);
        scroll.set_child(Some(&results));
        root.append(&scroll);
        dlg.set_content(Some(&root));

        fn clear(box_: &gtk::Box) {
            let mut cur = box_.first_child();
            while let Some(child) = cur {
                let next = child.next_sibling();
                box_.remove(&child);
                cur = next;
            }
        }

        fn show_empty(box_: &gtk::Box) {
            clear(box_);
            let col = gtk::Box::new(gtk::Orientation::Vertical, 8);
            col.set_halign(gtk::Align::Center);
            col.set_valign(gtk::Align::Center);
            col.set_vexpand(true);
            col.set_margin_top(64);
            let img = gtk::Image::from_icon_name("system-search-symbolic");
            img.set_pixel_size(48);
            img.set_opacity(0.35);
            let lbl = gtk::Label::new(Some("Aramak istediğiniz anime veya diziyi yazın"));
            lbl.add_css_class("dim-label");
            lbl.set_opacity(0.65);
            col.append(&img);
            col.append(&lbl);
            box_.append(&col);
        }

        fn spinner(box_: &gtk::Box) {
            clear(box_);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.set_halign(gtk::Align::Center);
            row.set_margin_top(48);
            let sp = gtk::Spinner::new();
            sp.start();
            let lbl = gtk::Label::new(Some("Aranıyor…"));
            lbl.add_css_class("dim-label");
            row.append(&sp);
            row.append(&lbl);
            box_.append(&row);
        }

        show_empty(&results);

        let dlg_w = dlg.downgrade();
        let gen = Rc::new(Cell::new(0u32));
        let first_hit: Rc<RefCell<Option<Title>>> = Rc::new(RefCell::new(None));
        {
            let results_w = results.downgrade();
            let dlg_w_rows = dlg_w.clone();
            let gen = gen.clone();
            let first_hit = first_hit.clone();
            let client = self.client.clone();
            let this = self.clone_ref();
            entry.connect_search_changed(move |e| {
                let q = e.text().to_string();
                let my = gen.get() + 1;
                gen.set(my);
                if q.trim().is_empty() {
                    if let Some(b) = results_w.upgrade() {
                        show_empty(&b);
                    }
                    *first_hit.borrow_mut() = None;
                    return;
                }
                if let Some(b) = results_w.upgrade() {
                    spinner(&b);
                }
                let results_w2 = results_w.clone();
                let dlg_w2 = dlg_w_rows.clone();
                let gen2 = gen.clone();
                let first_hit2 = first_hit.clone();
                let client2 = client.clone();
                let this2 = this.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(350), move || {
                    if gen2.get() != my {
                        return;
                    }
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(client2.search(&q));
                    });
                    glib::idle_add_local(move || match rx.try_recv() {
                        Ok(res) => {
                            if gen2.get() != my {
                                return glib::ControlFlow::Break;
                            }
                            let Some(box_) = results_w2.upgrade() else {
                                return glib::ControlFlow::Break;
                            };
                            clear(&box_);
                            match res {
                                Ok(list) => {
                                    let mut first: Option<Title> = None;
                                    for t in list.iter().take(15) {
                                        if first.is_none() {
                                            first = Some(t.clone());
                                        }
                                        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                                        row.add_css_class("history-item-card");
                                        row.set_margin_top(3);
                                        row.set_margin_bottom(3);
                                        row.set_margin_start(4);
                                        row.set_margin_end(4);
                                        let pic =
                                            this2.covers.cover_picture(t.poster.as_deref(), 48, 72);
                                        pic.set_valign(gtk::Align::Center);
                                        row.append(&pic);
                                        let vb = gtk::Box::new(gtk::Orientation::Vertical, 4);
                                        vb.set_valign(gtk::Align::Center);
                                        vb.set_hexpand(true);
                                        let name = gtk::Label::new(Some(&t.name));
                                        name.add_css_class("title-4");
                                        name.set_xalign(0.0);
                                        name.set_single_line_mode(true);
                                        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
                                        vb.append(&name);
                                        let meta = gtk::Label::new(Some(&t.meta_line()));
                                        meta.add_css_class("dim-label");
                                        meta.set_xalign(0.0);
                                        vb.append(&meta);
                                        row.append(&vb);
                                        let tc = t.clone();
                                        let this3 = this2.clone_ref();
                                        let dlg_w3 = dlg_w2.clone();
                                        let gesture = gtk::GestureClick::new();
                                        gesture.connect_pressed(move |_, _, _, _| {
                                            if let Some(d) = dlg_w3.upgrade() {
                                                d.close();
                                            }
                                            this3.open_episodes(tc.clone());
                                        });
                                        row.add_controller(gesture);
                                        box_.append(&row);
                                    }
                                    *first_hit2.borrow_mut() = first;
                                    if box_.first_child().is_none() {
                                        let col = gtk::Box::new(gtk::Orientation::Vertical, 8);
                                        col.set_halign(gtk::Align::Center);
                                        col.set_margin_top(48);
                                        let img =
                                            gtk::Image::from_icon_name("system-search-symbolic");
                                        img.set_pixel_size(48);
                                        img.set_opacity(0.35);
                                        let title = gtk::Label::new(Some("Sonuç bulunamadı"));
                                        title.add_css_class("title-4");
                                        let sub = gtk::Label::new(Some(
                                            "Farklı bir arama terimi deneyin",
                                        ));
                                        sub.add_css_class("dim-label");
                                        col.append(&img);
                                        col.append(&title);
                                        col.append(&sub);
                                        box_.append(&col);
                                    }
                                }
                                Err(err) => {
                                    let lbl =
                                        gtk::Label::new(Some(&format!("Arama başarısız: {err}")));
                                    lbl.add_css_class("dim-label");
                                    lbl.set_wrap(true);
                                    lbl.set_halign(gtk::Align::Center);
                                    lbl.set_margin_top(36);
                                    box_.append(&lbl);
                                }
                            }
                            glib::ControlFlow::Break
                        }
                        Err(_) => glib::ControlFlow::Continue,
                    });
                });
            });
        }
        {
            let dlg_w_act = dlg_w.clone();
            let first_hit = first_hit.clone();
            let this = self.clone_ref();
            entry.connect_activate(move |_| {
                if let Some(t) = first_hit.borrow().clone() {
                    if let Some(d) = dlg_w_act.upgrade() {
                        d.close();
                    }
                    this.open_episodes(t);
                }
            });
        }
        dlg.present();
        if !initial.trim().is_empty() {
            set_search_text_caret_end(&entry, initial);
        }
        entry.grab_focus();
        entry.set_position(-1);
    }

    fn do_search(&self, q: String) {
        let q = q.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.busy(true);
        self.spawn(move |c| {
            let res = c.search(&q);
            move || Msg::Search(res)
        });
    }

    /// Arama sonuçlarını Search sayfasında gösterir (do_search + palet ortak).
    fn show_search_results(&self, results: Vec<Title>) {
        *self.search_results.borrow_mut() = results;
        let mut st = self.page_history.borrow_mut();
        push_page_history(&mut st, Page::Search);
        drop(st);
        self.show_page(&Page::Search);
    }

    /// Başlık + bölümleri Episodes/Movie sayfasında gösterir (Eps + palet ortak).
    fn show_title_eps(&self, title: Title, eps: Vec<Episode>) {
        let page = if eps.is_empty() || title.is_movie() {
            Page::Movie { title, eps }
        } else {
            Page::Episodes { title, eps }
        };
        {
            let mut st = self.page_history.borrow_mut();
            push_page_history(&mut st, page.clone());
        }
        self.show_page(&page);
    }

    /// Sürüm notları: bilinen sürüm → kaydırılabilir yenilik penceresi.
    /// Her sürümde bir kez. CHANGELOG.md'deki Öne çıkanlar + Eklenenler
    /// başlıksız tek liste olarak konur (okunması kolay, kaydırmalı).
    pub(crate) fn maybe_show_changelog(&self) {
        let cur = crate::update::CURRENT_VERSION;
        let preview = std::env::var_os("ANIMECIX_CHANGELOG_PREVIEW").is_some();
        let seen = self.settings.borrow().seen_changelog.clone();
        if !should_show_changelog(cur, &seen, preview) {
            return;
        }
        if !preview {
            let mut s = self.settings.borrow_mut();
            s.seen_changelog = cur.to_string();
            self.client.save_settings(&s);
        }
        let version = if preview {
            crate::ui::changelog::PREVIEW_VERSION
        } else {
            cur
        };
        let Some((heading, items)) = changelog_items(version) else {
            return;
        };
        let videos = crate::ui::changelog::videos_for(version);
        let images = crate::ui::changelog::images_for(version);
        let apk_url = crate::ui::changelog::apk_url(version);
        crate::ui::changelog::present(
            &self.window,
            heading,
            &items,
            videos,
            images,
            apk_url.as_deref(),
        );
    }

    /// Açılış/giriş sessiz senkronu: favori birleşir + sunucu geçmişi
    /// state'e alınır. Toast/busy yok; 401'de oturum sessizce düşer.
    pub fn silent_sync(&self) {
        if !self.client.is_logged_in() {
            return;
        }
        let client = self.client.clone();
        let (tx, rx) = std::sync::mpsc::channel::<(usize, Vec<crate::api::ServerEntry>)>();
        std::thread::spawn(move || {
            let merged = client.merge_server_favs();
            // Lowell birebir: açılış/giriş SADECE çeker (union birleşir),
            // asla yazmaz (yerel modda itiş hiçbir yerde yok).
            let entries = client.server_top(3).unwrap_or_default().0;
            let _ = tx.send((merged, entries));
        });
        // UI güncellemesi ana döngüde (Rc<App> işçiye taşınmaz).
        let this = self.clone_ref();
        glib::idle_add_local(move || match rx.try_recv() {
            Ok((merged, entries)) => {
                let has_new = !entries.is_empty() || merged > 0;
                *this.server_history.borrow_mut() = entries;
                this.update_sidebar_account();
                // Yeni veri varsa görünen sayfayı tazele (yoksa rebuild yok).
                if has_new {
                    let cur = this
                        .page_history
                        .borrow()
                        .last()
                        .cloned()
                        .unwrap_or(Page::Home);
                    if matches!(cur, Page::Home | Page::Account | Page::History) {
                        this.show_page(&cur);
                    }
                }
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
        });
    }

    fn fetch_home(&self) {
        self.busy(true);
        crate::veilzonsubs::prefetch();
        self.spawn(move |c| {
            let res = c.home_lists();
            move || Msg::Cats(res)
        });
        self.spawn_quiet(move |c| {
            let res = c.clips_feed();
            move || Msg::Clips(res)
        });
    }

    /// Haber sayfası + önbellek doldurma (Lowell uyarlaması).
    fn fetch_news(&self, page: u32) {
        self.news_page.set(page.max(1));
        self.busy(true);
        let page = self.news_page.get();
        self.spawn(move |c| {
            let res = c.news(page);
            move || Msg::News(page, res)
        });
    }

    /// Takvim doldurma (Lowell uyarlaması).
    fn fetch_calendar(&self) {
        self.busy(true);
        self.spawn(move |c| {
            let res = c.calendar();
            move || Msg::Calendar(res)
        });
    }

    /// Keşfet: filtredeki sayfayla çalışır (Lowell uyarlaması).
    fn fetch_discover(&self) {
        let f = self.discover_filter.borrow().clone();
        self.busy(true);
        self.spawn(move |c| {
            let res = c.discover(&f);
            move || Msg::Discover(res)
        });
    }

    /// Sayfaya git + gerekiyorsa verisini çek (sidebar/kısayol ortak).
    pub fn open_data_page(&self, p: &Page) {
        match p {
            Page::News => {
                if self.news.borrow().is_none() {
                    self.fetch_news(self.news_page.get());
                }
            }
            Page::Calendar => {
                if self.calendar.borrow().is_none() {
                    self.fetch_calendar();
                }
            }
            Page::Kesfet if self.discover.borrow().is_none() => {
                self.fetch_discover();
            }
            _ => {}
        }
        self.navigate_to(p);
    }

    fn show_error(&self, msg: &str) {
        eprintln!("animecix hatası: {msg}");
        self.ops
            .error("Hata", msg, std::time::Duration::from_secs(6));
    }
}

/// Arama kutusuna metni yazar ve imleci metnin sonuna taşır.
/// `-1`, `GtkEditable` için son karakterden sonraki konumdur.
fn set_search_text_caret_end(entry: &gtk::SearchEntry, text: &str) {
    entry.set_text(text);
    entry.set_position(-1);
}

pub(crate) fn follow_daemon_should_run(settings: &crate::api::Settings) -> bool {
    settings.calendar_watch && settings.calendar_watch_autostart
}

fn should_show_changelog(current: &str, seen: &str, preview: bool) -> bool {
    preview || seen != current
}

/// Sürüm yenilik maddeleri (bilinmeyen sürüm → None, sessiz geçilir).
/// Kaynak: CHANGELOG.md (sürüm başlığı altındaki düz liste).
fn changelog_items(v: &str) -> Option<(&'static str, Vec<&'static str>)> {
    if v == "1.5.0.0027" {
        return Some((
            "Yenilikler (v1.5.0.0027)",
            vec![
                "Mobil takvim: Android'de artık ayrı bir Takvim sekmesi var; günlere göre yayınlanan bölümleri arar, yayın saatini görür ve bölümden detaya geçebilirsin. 'Sadece kitaplığım' filtresiyle favori ve maratonundaki yapımları öne çıkarır.",
                "Takvim kısayolları: Ana sayfadaki Takvim kartı artık Takvim sekmesini açar; geniş ekranda yan paneldeki Takvim kartına 'Tümü' bağlantısı eklendi.",
            ],
        ));
    }
    if v == "1.5.0.0026" {
        return Some((
            "Yenilikler (v1.5.0.0026)",
            vec![
                "Komut asistanı (masaüstü): Ctrl+K ile doğal dille bölüm açma, arama, indirme, oynatma ve ayar komutları; yanıtlar kelime kelime akar, silme/toplu indirme/ayar değişiklikleri onay ister. Ayarlar > AI Asistanı bölümünden OpenCode Go anahtarı girilir.",
                "Çok bağlantılı indirme: Android'de indirmeler birden fazla bağlantıyla hızlanıyor; Ayarlar'dan 1–16 arasında bağlantı sayısı seçilebilir.",
                "İntro/outro atlama ve şarkı kartı: Android oynatıcıda da İntroyu Atla / Outro'yu Atla düğmesi ve açılış/kapanış şarkı kartı var; kontroller gizlenince onlar da gizleniyor.",
                "Kaynak seçimi: Android'de bölüm kartına tıklayınca skeleton ile yüklenen fansub listesinden kaynak seçiliyor; indirme başlatırken de kaynak seçilebiliyor.",
                "İndirilen bölüm sorusu: Bir bölüm indirilmişse, açmadan önce indirilen dosyadan mı yoksa internetten mi oynatılacağı soruluyor.",
                "Yüklenen kısım: Oynatıcıdaki ilerleme çubuğunda bölümün yüklenen kısmı artık Android'de de görünüyor.",
                "Bölüm kapakları: Android'de kapak fotoğrafı olmayan bölümlerin kapağı artık otomatik yükleniyor; her bölüm kendi görüntüsüyle listeleniyor.",
                "Çevrimdışı atlama verisi: İndirilen bölümlerde intro/outro ve açılış/kapanış şarkı bilgisi artık Android'de de indirmeyle birlikte saklanıyor; toplu indirmelerde tüm bölümler kapsanıyor ve atlama aralıkları dosyanın kendi bölümlerine göre doğrulanıyor.",
                "Canlı ilerleme: Masaüstü ve Android bölüm listelerinde izleme ilerlemesi oynatma sırasında canlı güncelleniyor.",
                "Telefondan Discord'da izleme: Masaüstü açıkken telefonda izlenen bölüm masaüstü Discord Rich Presence'inde görünüyor.",
            ],
        ));
    }
    if v == "1.5.0.0025" {
        return Some((
            "Yenilikler (v1.5.0.0025)",
            vec![
                "Android uygulaması: AnimeciX artık telefonlarda; ana sayfa, keşfet, kitaplık, indirmeler ve yerleşik oynatıcı tek uygulamada.",
                "QR ile eşitleme: Telefon ve bilgisayar arasında izleme geçmişi, favoriler ve maraton iki yönlü eşitlenir; uygulamalar kapalıyken de arka planda sürer.",
                "Bölüm kapakları: Kapak fotoğrafı olmayan bölümler artık oynatma sırasında otomatik kapak kazanıyor; ek internet tüketilmez.",
            ],
        ));
    }
    if v == "1.5.0.0022" {
        return Some((
            "Yenilikler (v1.5.0.0022)",
            vec![
                "Geçmiş eşitleme: Bir tarafta silinen geçmiş kayıtları diğer tarafta geri gelmiyor.",
                "Favori kaldırma: Favoriden çıkarılan yapımlar her yerde anında kalkıyor.",
                "Bölüm kapakları: Kapağı olmayan bölümler için videonun ortasından kare alınıyor.",
            ],
        ));
    }
    if v == "1.5.0.0021" {
        return Some((
            "Yenilikler (v1.5.0.0021)",
            vec![
                "Güvenli eşitleme: Eşitleme diğer taraftaki verileri topluca silmiyor.",
                "İzlendi işaretleri: Bölüm listesinde ve maratonda izlendi olarak işaretlenen bölümler iki tarafta da sayılıyor.",
                "Maraton verisi: Maraton listen ve ilerlemen eşitlemede kaybolmuyor.",
            ],
        ));
    }
    if v == "1.5.0.0020" {
        return Some((
            "Yenilikler (v1.5.0.0020)",
            vec![
                "Maraton eşitleme: Maratondan silinen yapımlar hem masaüstünde hem telefonda anında kaldırılıyor.",
                "Telefon eşitleme servisi güncellemeden sonra otomatik yenileniyor.",
            ],
        ));
    }
    if v == "1.5.0.0019" {
        return Some((
            "Yenilikler (v1.5.0.0019)",
            vec![
                "Telefonla eşitleme: Ayarlar'daki QR kodu Android uygulamasından okutun; izleme geçmişi, favoriler ve maraton iki yönlü eşitlenir.",
                "VeilzonSubs güncel katalog: Yeni eklenen seriler ve bölümler otomatik bulunup oynatılır.",
            ],
        ));
    }
    if v == "1.5.0.0016" {
        return Some((
            "Yenilikler (v1.5.0.0016)",
            vec![
                "Kapak görselleri: İndirilen bölümlerden veya eski geçmiş kayıtlarından açılan yapımlarda (ör. K-On!) kapaklar artık yükleniyor; geçici hatalarda otomatik yeniden deneniyor.",
                "Klipler: Yarım/özel bölüm numaralı klipler (ör. 4.5) akışı bozmuyor; Klipler rafı yeniden görünüyor.",
            ],
        ));
    }
    if v == "1.5.0.0015" {
        return Some((
            "Yenilikler (v1.5.0.0015)",
            vec![
                "Modern yazı tipi: Arayüz, altyazı ve şarkı kartı yazıları gömülü Sora yazı tipiyle yenilendi.",
                "Arayüz hizası: Hero bilgi çipleri kırpılmadan görünür; İstatistikler'de Son 8 hafta grafiğinin çubukları ve alt etiketleri aynı sütunlara hizalandı.",
                "Animasyonlu temalar: Aurora Akışı ve Alacakaranlık; GPU üzerinde çizilen, belirgin şekilde süzülen renkli arka planlar; Ayarlar'dan kapatılabilir.",
                "Yumuşak kaydırma: Tüm sayfalarda fare tekerleğiyle kaydırma yumuşatıldı.",
                "Sidebar: Sayfa değişince seçim vurgusu yeni satıra animasyonla taşınıyor.",
                "Headerbar: Alt çizgi ve çerçeve kaldırıldı; tema arka planıyla bütünleşti.",
                "İndirilenler: Aktif indirmelerde duraklat butonunun solunda tahmini kalan süre göstergesi; indirme toast'ı kaldırıldı.",
                "Tema kontrastı: Açık aksanlı temalarda takip/tik ikonlarının siyah kalması düzeltildi.",
                "Otomatik çeviri: Seçilen çeviri diğer bölümlerde sorulmadan açılabilir; Ayarlar'daki Otomatik Çeviri satırından kaldırılabilir.",
                "Klavye Odak Halkası: Ayarlar → Görünüm'de isteğe bağlı ve varsayılan kapalı; açıkken yalnız düğmelerde görünür.",
            ],
        ));
    }
    if v == "1.5.0.0009" {
        return Some((
            "Yenilikler (v1.5.0.0009)",
            vec![
                "Modern arayüz: yüzen yan menü rayı, sinematik hero, poster çerçeveleri ve devam kartlarında hap ilerleme çubuğu.",
                "Oynatıcı: cam alt kontrol çubuğu ve seekbar üzerinde OP/ED chapter çentikleri.",
                "Erişilebilirlik: azaltılmış harekete saygı ve görünür odak halkaları.",
            ],
        ));
    }
    if v == "1.5.0.0008" {
        return Some((
            "Yenilikler (v1.5.0.0008)",
            vec![
                "VeilzonSubs VVC oynatma ayarı: Ayarlar'dan açılabilir (varsayılan kapalı); gömülü oynatıcıda bölümler VVC kalitesiyle açılır, dosya yoksa normal kaliteye düşülür.",
            ],
        ));
    }
    if v == "1.5.0.0007" {
        return Some((
            "Yenilikler (v1.5.0.0007)",
            vec![
                "VeilzonSubs hızlı açılış: bölümler ikinci kez açıldığında ve sararken daha hızlı başlar.",
                "Yayın koparsa oynatıcı o bölümü bitmiş saymaz; kaldığı yerden bir kez daha dener, olmazsa yedek kaynağa geçer.",
            ],
        ));
    }
    if v == "1.5.0.0006" {
        return Some((
            "Yenilikler (v1.5.0.0006)",
            vec![
                "VeilzonSubs: Bazı bölümlerin açılmaması düzeltildi (S02E03 dahil).",
                "VeilzonSubs yeni adrese geçti; eski bağlantılar da çalışmaya devam ediyor.",
                "VeilzonSubs MKV chapter'larından intro/outro atlama; isimli ve konumsal chapter eşlemesi hem gömülü hem harici oynatıcıda çalışır.",
                "Offline skip: indirilen MKV'de chapter'lar dosyayla gelir; chapter'sız indirmelerde API planı arka planda kaydedilir.",
                "Yerel oynatma artık skip planı için ağ beklemez; çevrimdışı açılışta 5-30 saniyelik gecikme kaldırıldı.",
                "İndirilenler: silme sonrası klasör açık/kapalı durumu ve arama metni korunur.",
                "İndirilenler: seçim modu, tümünü seçme, toplu silme ve silme sırasında spinner eklendi; tamamlanan videolar da diskten silinir.",
            ],
        ));
    }
    // Dört parçalı yayınlarda (1.5.0.0001) aynı üç parçalı sürümün notlarını
    // kullan; aksi halde sürüm notu penceresi sessizce açılmaz.
    let base: String = v.split('.').take(3).collect::<Vec<_>>().join(".");
    match base.as_str() {
        "1.5.0" => Some((
            "Yenilikler (v1.5.0)",
            vec![
                "Kaynak sabrı: ilk açılışta ayar artık 8 saniyeye kırpılmıyor; normal kaynaklarda seçilen süre, VeilzonSubs'ta en az 45 saniye bekleniyor. mpv ağ zaman aşımı da buna göre ayarlanıyor.",
                "Geç açılan kaynak: zaman aşımından sonra takılı kalan spinner ve 'Bölüm hiçbir kaynakta açılamadı' hatası düzeltildi; ilk kare gelince yükleme göstergesi ve hata temizleniyor.",
                "İndirme: 1080p isteği sessizce 720p'ye düşmüyor; kalite doğrulanamazsa net hata veriliyor ve yanlış kalite etiketi yazılmıyor.",
                "VeilzonSubs indirme: K-On OVA 1080p MKV doğrudan indiriliyor; kaynak indirme listesinde görünüyor, kalite ölçümü atlanıyor.",
                "Kaynak seçici: VeilzonSubs için 5 yıldız yerine 'Yeni' etiketi ve istemciye özel kaynak açıklaması gösteriliyor.",

            ],
        )),
        "1.4.9" => Some((
            "Yenilikler (v1.4.9)",
            vec![
                "VeilzonSubs kaynağı: K-On! S1 OVA ve K-On!! S2 1–26 + OVA bölümleri kaynak/fansub seçicide görünür; sabit HTTP yönlendiricisi üzerinden doğrudan oynatılır.",
                "K-On kaynağı 1080p HEVC, Japonca ses ve gömülü Türkçe ASS altyazı taşır; Türkçe altyazı track'i açılışta otomatik seçilir.",
                "Klipler rafı: spoiler katmanı kart sınırlarına kilitlendi, kart genişlikleri eşitlendi ve alt boşluk azaltıldı.",
                "Klipler rafı artık fareyle basılı tutup sürüklenerek kaydırılabilir.",
            ],
        )),
        "1.4.8" => Some((
            "Yenilikler (v1.4.8)",
            vec![
                "Klipler: Ana sayfada topluluğun paylaştığı 9:16 klipler için yatay raf; spoiler klipler kapalı açılır, uygulama içi oynatıcıda klip süresi kadar oynar.",
                "Discord: Oda aktifken join presence'ı instance=true ile gönderiliyor; 'Katıl' düğmesi bazı istemcilerde artık görünüyor.",
                "Birlikte İzle: Oda kapanırken yazma ucu kapatılıyor ve 2 sn timeout uygulanıyor; misafir tarafı takılmadan kapanıyor.",
                "Klip oynatımı geçmiş/ilerleme kaydı oluşturmaz; bölüm otomatik geçişi ve skip devre dışıdır.",
            ],
        )),
        "1.4.7" => Some((
            "Yenilikler (v1.4.7)",
            vec![
                "Birlikte İzle: Misafir, host oynarken otomatik başlar; 3 saniyelik seek döngüsü ve bölüm sesinin tamamen gitmesi düzeldi.",
                "Birlikte İzle: Host oynatıcıyı kapatınca veya odadan ayrılınca misafirdeki oynatıcı da kapanır.",
                "Bölüm listesi: 15 dakikalık önbellek, 'Bölümleri Yenile' düğmesi ve yeni bölüm algılandığında otomatik tazeleme.",
                "Arch güncelleme çakışmalarında açıklayıcı hata; AppImage minimal libmpv'ye ALSA ve ek ses decoderları.",
            ],
        )),
        "1.4.6" => Some((
            "Yenilikler (v1.4.6)",
            vec![
                "Birlikte İzle: En fazla 4 kişilik odalar, Yggdrasil üzerinden NAT arkasından bağlantı, oda sohbeti ve V ile bas-konuş ses.",
                "Oda uygulama seviyesinde: Oynatıcı kapansa da sohbet ve oda açık kalır; yeni misafirler son sohbeti ve host'un içeriğini görür.",
                "Performans: API yanıtları sıkıştırılıyor; bölüm listeleri ve ana sayfa belirgin şekilde daha hızlı açılıyor.",
                "Dayanıklılık: Boş/hatalı bölüm listesinde gereksiz film taraması ve tekrarlanan ağ istekleri engellendi.",
            ],
        )),
        "1.4.5" => Some((
            "Yenilikler (v1.4.5)",
            vec![
                "Veri Yönetimi: ayarlar, izleme verileri ve yayın takibi tek JSON dosyasına dışa/içe aktarılabilir; gizli alanlar yedeğe girmez.",
                "Önceki Yedekler: son 5 otomatik yedek listelenir, tek tıkla geri yüklenir; her işlem öncesi güvenlik yedeği alınır.",
                "Uygulamayı Kaldır (Verileri Koru) verileri silmez; Tüm Verileri Sıfırla yalnız canlı veriyi temizler ve yedekleri korur.",
                "Yayın Takibi artık bölüm listesini kontrol eder; kaçırılan bildirim uygulama açılınca bir kez gösterilir ve eksik autostart kendini onarır.",
            ],
        )),
        "1.4.4" => Some((
            "Yenilikler (v1.4.4)",
            vec![
                "Filmlerde izlendi işaretleme ve maraton tamamlanması düzeldi; film ilerlemesi anında ve kalıcı yansıyor.",
                "Ayarlar → Donanım Hızlandırma: Kapalı (varsayılan) veya Otomatik; gömülü ve harici mpv için geçerli. Kasma/CPU yüküne göre seç; altında kısa yönlendirme var.",
                "Üç yeni gradyan tema: Aurora, Gün Batımı, Neon. Bazı kullanıcı iyileştirmeleri.",
            ],
        )),
        "1.4.3" => Some((
            "Yenilikler (v1.4.3)",
            vec![
                "Oynatıcı kısayolları odak değişse de çalışır: Space, ←/→, ↑/↓, F, A, S/E, N/P. Popover kapanınca odak videoya döner.",
                "Oynatma sırasında ekranın kararması/uykuya girmesi engellenir; video bitince veya çıkınca engel bırakılır.",
                "Yayın Takibi 'Son kontrol' satırı canlı güncellenir; 'Şimdi Kontrol Et' sonucu en geç 2 saniye içinde görünür.",
            ],
        )),
        "1.4.2" => Some((
            "Yenilikler (v1.4.2)",
            vec![
                "Takvimde kapaklar artık başlığın solunda ve 16:9 oranında kırpılıyor; satır düzeni düzeldi.",
                "Oynatıcıda bölüm çekmecesi ipucu: çok bölümlü yapıda oynatma başladıktan 20 sn sonra 'Bölümler →' görünür; çekmeceyi açınca bir daha çıkmaz.",
                "Yayın takibi nasıl açılır: Takvim'de yapımı bul → satırdaki zile bas → Ayarlar → Yayın Takibi → 'Uygulama Kapalıyken Bildir'.",
                "1.4.1'deki takvim araması, kopya kayıt temizliği ve bildirim dayanıklılığı korunuyor.",
            ],
        )),
        "1.4.1" => Some((
            "Yenilikler (v1.4.1)",
            vec![
                "Yayın takviminde ad, alternatif ad, bölüm adı ve S01E07 ile arama; kopya kayıtlar bölüm verisi olan kayıtta birleşiyor.",
                "Yapım takibi: uygulama açıkken yeni bölüm toast'ı, kapalıyken hafif animecix-calendar arka plan takipçisiyle sistem bildirimi.",
                "Bildirim dayanıklılığı: ekran kilitliyken veya servis yokken bekleyen bildirim sonraki kontrollerde denenir; aynı bölüm bir kez gelir.",
                "Ayarlar → Yayın Takibi: ana anahtar, 15/30/60 dk aralık, autostart, durum ve 'Şimdi Kontrol Et'.",
                "Paketleme: deb/rpm/Arch/Flatpak/AppImage takipçi ikilisini taşır; kaldırmada autostart ve çalışan takipçi temizlenir.",
            ],
        )),
        "1.4.0" => Some((
            "Yenilikler (v1.4.0)",
            vec![
                "Uygulama içi libmpv oynatıcı varsayılan oldu; harici mpv Ayarlar'dan seçilebiliyor.",
                "Fansub, host ve kalite tek menüde; Mega.nz kaynakları ve otomatik yedek kaynak desteği eklendi.",
                "Bölüm çekmecesi, intro/outro atlama, şarkı kartı ve outro'yu otomatik atlama eklendi.",
                "Önbellek doluluk çubuğu, oynatma butonunda yükleme dönengeci, seek geri bildirimi ve 0.5x–2.0x hız.",
                "Ayarlar üç gruba ayrıldı; modern welcome, güncel F1 kısayolları ve çok sezonlu yapımlarda gerçek bölüm adları.",
            ],
        )),
        "1.3.5" => Some((
            "Yenilikler (v1.3.5)",
            vec![
                "Flatpak: mpv'nin ytdl desteği olmayan derlemelerinde oynatmayı engelleyen gereksiz '--ytdl-format' argümanı kaldırıldı.",
            ],
        )),
        "1.3.4" => Some((
            "Yenilikler (v1.3.4)",
            vec![
                "Güvenlik: TLS sertifika doğrulaması, tokio ve zstd bağımlılıkları güncellendi.",
                "Flatpak: mpv 0.36 m_option_value düzeltmesi; mpv --version ve kısa video oynatma CI'da doğrulanıyor.",
                "Flatpak güncellemeleri açılışta denetleniyor; güncelleme tek tıkla kurulup uygulama yeniden başlıyor.",
            ],
        )),
        "1.3.3" => Some((
            "Yenilikler (v1.3.3)",
            vec![
                "Flatpak'ta otomatik güncelleme: açılışta kontrol, tek tıkla güncelleme ve yeniden başlatma.",
                "Fedora COPR deposu: 'dnf copr enable veilzon/animecix' ile kurulum ve güncelleme.",
                "Flatpak, deb ve rpm güncellemeleri aynı güncelleme akışından yürütülüyor.",
            ],
        )),
        "1.3.2" => Some((
            "Yenilikler (v1.3.2)",
            vec![
                "Flatpak: kendi depomuzdan tek komutla kurulum ve 'flatpak update' ile güncelleme.",
                "Flatpak'ta Discord Rich Presence, indirme klasörü erişimi ve sistem entegrasyonu.",
                "Flatpak sürümünde bağımlılıklar ve masaüstü kısayolu paketle gelir.",
            ],
        )),
        "1.3.1" => Some((
            "Yenilikler (v1.3.1)",
            vec![
                "Discord Rich Presence: izlediğin anime/film ve bölüm bilgisi Discord'da görünüyor; varsayılan açık, Ayarlar → Discord'dan kapatılabilir.",
                "Geçmişte göreli zaman: 'Az önce', '5 dk önce' gibi etiketler.",
                "deb/rpm kurulumlarında masaüstü kısayolunu sistem paketi yönetiyor; 'Sistemden kaldır' paketi native paket yöneticisiyle kaldırıyor.",
                "GitHub güncellemeleri paralel parçalarla daha hızlı indiriliyor.",
            ],
        )),
        "1.3.0" => Some((
            "Yenilikler (v1.3.0)",
            vec![
                "İstatistikler sayfası: anime/bölüm/süre özeti, en çok izlenenler, sezon dağılımı ve son 8 haftanın ritmi; filmler bölüm sayılmıyor, ayrı film sayısı gösteriliyor.",
                "İndirilen bölümler normal listede öncelikli oynatılıyor; indirildi işareti ve sağ tıkla indirme eklendi.",
                "İndirilmiş bölümlerde intro/outro atlama (s/e) çalışıyor.",
                "İzlendi işaretlenen bölümün ilerleme çubuğu anında doluyor.",
                "MPV kapandıktan sonra uygulama belleği toparlanıyor.",
                "Tam ekranda kapaklar anında büyüyor; F11/Esc ile çıkış ve geniş pencere yerleşimi düzeltildi.",
                "Uygulama ikinci kez açıldığında yeni pencere yerine mevcut pencere öne geliyor.",
            ],
        )),
        "1.2.7" => Some((
            "Yenilikler (v1.2.7)",
            vec![
                "Ana sayfada arama çubuğu öne çıkan alanın üstüne taşındı; yazıp Enter'a basınca arama açılır.",
                "Oynatıcıda Ctrl + Sağ Ok ile sonraki bölüme geçilir.",
                "Yinelenen bölüm kayıtları teklenir; sonraki/önceki bölüme geçerken takılma olmaz.",
                "Kapak yüklemesi aksarsa sıra kendini toparlar, boş kapak kalmaz.",
            ],
        )),
        "1.2.6" => Some((
            "Yenilikler (v1.2.6)",
            vec![
                "Ana sayfa donması düzeltildi: kapaklar arka planda yükleniyor, sayfa açılırken takılma olmuyor.",
                "Hero eklendi: bölümü/filmi doğrulanmış animeler öneriliyor, tam genişlik.",
                "Haberler, Yayın Takvimi ve Keşfet eklendi: güncel haberleri ve yayın takvimini takip edebilir, Keşfet ile yeni animeler bulabilirsin.",
                "Arayüz ölçeği serbest oldu: %100–%125 arası istediğin değer.",
                "Arayüz Lowell'in katkılarıyla yenilendi: yan ray + daraltma, arama dialogu, headbar arama hapı, devam rafı, sayfalı raflar.",
                "Puan hapı, sezon ve izlendi filtreleri, detay sekmeleri eklendi.",
                "F1 kısayollar penceresi ve F11 tam ekran eklendi.",
                "Kuantum responsive kartlar: pencere büyüyünce kartlar da büyür; poster üzerine gelince hafifçe kalkar.",
                "Sürüm-notları popup'ı eklendi.",
                "Gömülü Adwaita ikonları eklendi (59 SVG).",
                "Kapak kalite değişiminde önbellek-temizleme uyarısı eklendi.",
            ],
        )),
        _ => None,
    }
}

#[cfg(test)]
mod decide_retry_tests {
    use super::App;
    use crate::api::Title;

    #[test]
    fn decide_retry_source_error_retries() {
        let (retry, playing) = App::decide_retry(true, false, true);
        assert!(retry, "kaynak hatası yeniden denenmeli");
        assert!(!playing);
    }

    #[test]
    fn decide_retry_user_close_no_retry() {
        let (retry, playing) = App::decide_retry(true, true, true);
        assert!(!retry);
        assert!(playing);
    }

    #[test]
    fn decide_retry_not_exited_no_retry() {
        let (retry, playing) = App::decide_retry(false, false, true);
        assert!(!retry);
        assert!(playing);
    }

    #[test]
    fn decide_retry_never_opened_no_retry_flag() {
        let (retry, playing) = App::decide_retry(true, false, false);
        assert!(!retry);
        assert!(!playing);
    }

    #[test]
    fn slow_source_within_window_is_not_killed() {
        assert!(
            !App::source_is_dead(5, true, 0.0, false, 20),
            "5sn'de öldürülmemeli"
        );
        assert!(
            !App::source_is_dead(19, true, 0.0, false, 20),
            "19sn'de hâlâ sabırlı olunmalı"
        );
    }

    #[test]
    fn never_loaded_idle_source_is_dead_after_threshold() {
        assert!(
            App::source_is_dead(20, true, 0.0, false, 20),
            "20sn+idle+dur=0 -> ölü"
        );
        assert!(App::source_is_dead(120, true, 0.0, false, 20));
    }

    #[test]
    fn threshold_is_user_configurable() {
        assert!(
            !App::source_is_dead(45, true, 0.0, false, 90),
            "90sn sabırda 45sn ölü sayılmamalı"
        );
        assert!(
            App::source_is_dead(90, true, 0.0, false, 90),
            "90sn sabırda eşikte ölü"
        );
    }

    #[test]
    fn loaded_source_is_never_killed_by_dead_check() {
        assert!(!App::source_is_dead(600, true, 1435.0, true, 20));
        assert!(
            !App::source_is_dead(600, true, 0.0, true, 20),
            "yüklendiyse duration anlık 0 okunsa bile"
        );
    }

    #[test]
    fn playing_source_or_unknown_duration_not_dead() {
        assert!(!App::source_is_dead(600, false, 0.0, false, 20));
        assert!(!App::source_is_dead(600, true, 12.0, false, 20));
    }

    #[test]
    fn hero_pool_orders_and_dedups() {
        let t = |id: u64, rating: Option<f64>, year: Option<i64>, genres: &[&str]| Title {
            id,
            name: format!("t{id}"),
            rating,
            year,
            poster: Some("p".to_string()),
            genres: Some(genres.iter().map(|s| s.to_string()).collect()),
            ..Default::default()
        };
        let cats = vec![
            crate::api::Category {
                name: "a".to_string(),
                items: vec![
                    t(1, Some(8.5), Some(2023), &["action"]),
                    t(2, None, Some(1999), &["action"]),
                    t(3, None, None, &["action"]),
                ],
            },
            crate::api::Category {
                name: "b".to_string(),
                items: vec![
                    t(1, Some(8.5), Some(2023), &["action"]), // tekrar
                    Title {
                        id: 4,
                        name: "t4".to_string(),
                        ..Default::default()
                    }, // görsel yok
                ],
            },
        ];
        // t(4)'ün posteri yok → elenir; t(1) bir kez.
        let pool = super::hero_pool(&cats);
        let ids: Vec<u64> = pool.iter().map(|x| x.id).collect();
        assert_eq!(ids, vec![1, 2, 3], "puan+yıl öne, tekrar/görsel-elendi");
    }

    #[test]
    fn hero_pool_skips_certain_empty_anime_but_not_movies() {
        let t = |id: u64, eps: Option<i64>, tt: Option<&str>| Title {
            id,
            name: format!("t{id}"),
            poster: Some("p".to_string()),
            episode_count: eps,
            title_type: tt.map(|s| s.to_string()),
            ..Default::default()
        };
        let cats = vec![crate::api::Category {
            name: "a".to_string(),
            items: vec![
                t(1, Some(0), None),          // kesin boş anime → elenir
                t(2, Some(0), Some("movie")), // film muaf → kalır
                t(3, Some(12), None),         // bölümlü → kalır
                t(4, None, None),             // bilinmeyen → kalır (arkada)
            ],
        }];
        let pool = super::hero_pool(&cats);
        let ids: Vec<u64> = pool.iter().map(|x| x.id).collect();
        assert!(!ids.contains(&1), "bölümsüz anime elendi");
        assert!(ids.contains(&2), "film muaf");
        assert!(ids.contains(&3) && ids.contains(&4), "diğerleri durur");
        assert_eq!(*ids.last().unwrap(), 4, "bilinmeyen en arkada");
    }

    #[test]
    fn pick_spotlight_table() {
        let pool: Vec<Title> = (0..10)
            .map(|i| Title {
                id: i,
                name: format!("t{i}"),
                ..Default::default()
            })
            .collect();
        // Aynı tohum → aynı sıra.
        let a = super::pick_spotlight(&pool, 8, 42);
        let b = super::pick_spotlight(&pool, 8, 42);
        assert_eq!(
            a.iter().map(|t| t.id).collect::<Vec<_>>(),
            b.iter().map(|t| t.id).collect::<Vec<_>>()
        );
        // Slot sayısı respected.
        assert_eq!(super::pick_spotlight(&pool, 8, 42).len(), 8);
        assert_eq!(super::pick_spotlight(&pool, 99, 42).len(), 10);
        assert!(super::pick_spotlight(&[], 8, 42).is_empty());
        // Farklı tohum → farklı sıra (10 öğede pratikte kesin).
        let c = super::pick_spotlight(&pool, 8, 1337);
        assert_ne!(
            a.iter().map(|t| t.id).collect::<Vec<_>>(),
            c.iter().map(|t| t.id).collect::<Vec<_>>()
        );
    }

    #[test]
    fn socket_timeout_only_when_socket_never_seen() {
        assert!(
            App::socket_timeout_hit(26, false, 25),
            "soket hiç gelmedi + 25sn doldu -> vazgeç"
        );
        assert!(
            !App::socket_timeout_hit(24, false, 25),
            "henüz süre dolmadı"
        );
        assert!(
            !App::socket_timeout_hit(600, true, 25),
            "soket varken zaman aşımı uygulanmaz"
        );
    }

    #[test]
    fn veilzon_socket_timeout_waits_longer() {
        assert!(
            !App::socket_timeout_hit(44, false, 45),
            "45sn Veilzon tabanından önce vazgeçilmemeli"
        );
        assert!(App::socket_timeout_hit(45, false, 45));
    }

    #[test]
    fn changelog_items_accept_four_part_build() {
        let (title, items) = super::changelog_items("1.5.0.0025").expect("1.5.0.0025 notları");
        assert!(title.contains("1.5.0.0025"));
        assert!(items.iter().any(|i| i.contains("Android uygulaması")));
        assert!(items.iter().any(|i| i.contains("QR ile eşitleme")));
        let (_, items) = super::changelog_items("1.5.0.0016").expect("1.5.0.0016 notları");
        assert_eq!(items.len(), 2);
        assert!(items.iter().any(|i| i.contains("Kapak görselleri")));
        assert!(items.iter().any(|i| i.contains("Klipler")));
        let (_, items) = super::changelog_items("1.5.0.0015").expect("1.5.0.0015 notları");
        assert_eq!(items.len(), 10);
        assert!(items.iter().any(|i| i.contains("Modern yazı tipi")));
        assert!(items.iter().any(|i| i.contains("Arayüz hizası")));
        assert!(items.iter().any(|i| i.contains("Animasyonlu temalar")));
        assert!(items.iter().any(|i| i.contains("Yumuşak kaydırma")));
        let (_, items) = super::changelog_items("1.5.0.0001").expect("1.5.0.0001 notları");
        assert!(!items.is_empty());
        let (title, items) = super::changelog_items("1.5.0.0006").expect("1.5.0.0006 notları");
        assert!(title.contains("1.5.0.0006"));
        assert!(items.iter().any(|i| i.contains("chapter")));
        let (title, items) = super::changelog_items("1.5.0.0007").expect("1.5.0.0007 notları");
        assert!(title.contains("1.5.0.0007"));
        assert!(items.iter().any(|i| i.contains("hızlı açılış")));
    }

    #[test]
    fn changelog_140_has_five_items_and_videos() {
        let (_, items) = super::changelog_items("1.4.0").expect("1.4.0 kaydı");
        assert_eq!(items.len(), 5);
        assert!(!items.iter().any(|i| i.to_lowercase().contains("paket")));
        assert_eq!(crate::ui::changelog::videos_for("1.4.0").len(), 3);
    }

    #[test]
    fn preview_shows_without_touching_seen_state() {
        assert!(super::should_show_changelog("1.3.5", "1.3.5", true));
        assert!(!super::should_show_changelog("1.3.5", "1.3.5", false));
        assert!(super::should_show_changelog("1.3.5", "1.3.4", false));
    }

    #[test]
    fn changelog_known_and_unknown() {
        assert!(super::changelog_items("1.4.0").is_some());
        assert!(super::changelog_items("1.3.5").is_some());
        assert!(super::changelog_items("1.3.4").is_some());
        assert!(super::changelog_items("1.3.3").is_some());
        assert!(super::changelog_items("1.3.2").is_some());
        assert!(super::changelog_items("1.3.1").is_some());
        assert!(super::changelog_items("1.3.0").is_some());
        assert!(super::changelog_items("1.2.6").is_some());
        assert!(super::changelog_items("9.9.9").is_none());
    }

    #[test]
    fn page_history_is_bounded() {
        let mut st = Vec::new();
        for i in 0..(super::MAX_PAGE_HISTORY + 10) {
            let page = if i % 2 == 0 {
                super::Page::Home
            } else {
                super::Page::Favs
            };
            super::push_page_history(&mut st, page);
        }
        assert_eq!(st.len(), super::MAX_PAGE_HISTORY);
        assert_eq!(st.last(), Some(&super::Page::Favs));
    }

    #[test]
    fn anime4k_normal_maps_to_bundled_cnn_shader() {
        let p = super::resolve_upscale_shader("Anime4K_Upscale_CNN_x2_M.glsl");
        assert!(
            p.is_some(),
            "normal modu için CNN_x2_M shader'ı bundle edilmiş olmalı"
        );
    }
}

#[cfg(test)]
mod search_caret_tests {
    use super::set_search_text_caret_end;
    use gtk::prelude::*;
    use std::rc::Rc;

    #[gtk::test]
    fn shelf_pager_builds_only_visible_page() {
        let (_, wire) = super::build_shelf_pager(
            "Test",
            50,
            10,
            Rc::new(|flow, idx| {
                let l = gtk::Label::new(Some(&idx.to_string()));
                flow.append(&l);
            }),
        );
        let flow = gtk::FlowBox::new();
        wire(&flow);
        let mut count = 0;
        let mut child = flow.first_child();
        while let Some(c) = child {
            count += 1;
            child = c.next_sibling();
        }
        assert_eq!(count, 10, "yalnızca ilk sayfanın kartları kurulmalı");
    }

    #[gtk::test]
    fn search_text_sets_caret_to_end() {
        let entry = gtk::SearchEntry::new();
        set_search_text_caret_end(&entry, "frieren");
        assert_eq!(entry.position(), 7);
    }

    #[gtk::test]
    fn search_text_empty_keeps_caret_at_zero() {
        let entry = gtk::SearchEntry::new();
        set_search_text_caret_end(&entry, "");
        assert_eq!(entry.position(), 0);
    }
}

#[cfg(test)]
mod episode_bar_tests {
    use super::episode_bar_display;

    #[test]
    fn watched_is_always_full() {
        assert_eq!(
            episode_bar_display(true, 10.0, 100.0),
            (1.0, Some("İzlendi".to_string()))
        );
        assert_eq!(
            episode_bar_display(true, 0.0, 0.0),
            (1.0, Some("İzlendi".to_string()))
        );
    }

    #[test]
    fn unwatched_uses_fraction() {
        let (fraction, text) = episode_bar_display(false, 30.0, 100.0);
        assert_eq!(fraction, 0.3);
        assert_eq!(text.as_deref(), Some("0:30 / 1:40"));
    }

    #[test]
    fn unwatched_without_duration_hides() {
        assert_eq!(episode_bar_display(false, 0.0, 0.0), (0.0, None));
    }
}

#[cfg(test)]
mod play_lifecycle_tests {
    use super::{opening_finish_delay, play_terminal, PlayTerminal};
    use std::time::Duration;

    #[test]
    fn play_terminal_media_is_done() {
        assert_eq!(play_terminal(true), PlayTerminal::Done);
    }

    #[test]
    fn play_terminal_no_media_is_failed() {
        assert_eq!(play_terminal(false), PlayTerminal::Failed);
    }

    #[test]
    fn opening_finish_delay_boundaries() {
        assert_eq!(
            opening_finish_delay(Duration::ZERO),
            Some(Duration::from_secs(10))
        );
        assert_eq!(
            opening_finish_delay(Duration::from_secs(5)),
            Some(Duration::from_secs(5))
        );
        assert_eq!(
            opening_finish_delay(Duration::from_millis(9_999)),
            Some(Duration::from_millis(1))
        );
        assert_eq!(opening_finish_delay(Duration::from_secs(10)), None);
        assert_eq!(opening_finish_delay(Duration::from_secs(11)), None);
    }
}

#[cfg(test)]
mod data_management_ui_tests {
    use adw::prelude::*;

    fn find_entry_by_placeholder(widget: &gtk::Widget, placeholder: &str) -> Option<gtk::Entry> {
        if let Some(entry) = widget.downcast_ref::<gtk::Entry>() {
            if entry.placeholder_text().as_deref() == Some(placeholder) {
                return Some(entry.clone());
            }
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(found) = find_entry_by_placeholder(&node, placeholder) {
                return Some(found);
            }
            child = node.next_sibling();
        }
        None
    }

    fn find_combo_by_title(widget: &gtk::Widget, title: &str) -> Option<adw::ComboRow> {
        if let Some(row) = widget.downcast_ref::<adw::ComboRow>() {
            if row.title() == title {
                return Some(row.clone());
            }
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(found) = find_combo_by_title(&node, title) {
                return Some(found);
            }
            child = node.next_sibling();
        }
        None
    }

    fn collect_text(widget: &gtk::Widget, out: &mut String) {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            out.push_str(label.text().as_str());
            out.push('\n');
        }
        if let Some(row) = widget.downcast_ref::<adw::ActionRow>() {
            out.push_str(row.title().as_str());
            out.push('\n');
        }
        if let Some(group) = widget.downcast_ref::<adw::PreferencesGroup>() {
            out.push_str(group.title().as_str());
            out.push('\n');
        }
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            out.push_str(button.label().unwrap_or_default().as_str());
            out.push('\n');
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            collect_text(&node, out);
            child = node.next_sibling();
        }
    }

    #[gtk::test]
    fn settings_data_group_has_export_and_previous_backups() {
        let view = crate::ui::views::SettingsView::build(
            &crate::api::Settings::default(),
            |_| {},
            |_| {},
            |_| {},
            |_| {},
            || {},
            || {},
            || {},
            || {},
        );
        let mut text = String::new();
        collect_text(view.upcast_ref(), &mut text);
        assert!(text.contains("Verileri Dışa Aktar"), "{text}");
        assert!(text.contains("Verileri İçe Aktar"), "{text}");
        assert!(text.contains("Önceki Yedekler"), "{text}");
        assert!(text.contains("Uygulamayı Kaldır (Verileri Koru)"), "{text}");
        assert!(text.contains("Tüm Verileri Sıfırla"), "{text}");
        assert!(text.contains("Bulunan RPC Soketleri"), "{text}");
        assert!(text.contains("Elle Soket Yolu"), "{text}");
        assert!(text.contains("RPC Bağlantı Durumu"), "{text}");
        assert!(text.contains("Yeniden Tara"), "{text}");
        assert!(text.contains("Test Et"), "{text}");
    }

    #[gtk::test]
    fn settings_discord_socket_choices_persist() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let saved: Rc<RefCell<Option<crate::api::Settings>>> = Rc::new(RefCell::new(None));
        let saved_c = saved.clone();
        let view = crate::ui::views::SettingsView::build(
            &crate::api::Settings::default(),
            move |new_settings| *saved_c.borrow_mut() = Some(new_settings),
            |_| {},
            |_| {},
            |_| {},
            || {},
            || {},
            || {},
            || {},
        );

        let entry = find_entry_by_placeholder(view.upcast_ref(), "Otomatik")
            .expect("Discord soket girişi bulunamadı");
        entry.set_text("/tmp/discord-ipc-9");
        entry.emit_activate();
        assert_eq!(
            saved
                .borrow()
                .as_ref()
                .expect("manuel yol kaydedilmedi")
                .discord_rpc_socket
                .as_deref(),
            Some("/tmp/discord-ipc-9")
        );

        let combo = find_combo_by_title(view.upcast_ref(), "Bulunan RPC Soketleri")
            .expect("Discord soket listesi bulunamadı");
        combo.set_selected(0);
        assert_eq!(
            saved
                .borrow()
                .as_ref()
                .expect("otomatik seçim kaydedilmedi")
                .discord_rpc_socket,
            None
        );
        assert_eq!(entry.text().as_str(), "");
    }

    #[test]
    fn follow_daemon_after_import_requires_both_flags() {
        let mut s = crate::api::Settings::default();
        s.calendar_watch = false;
        s.calendar_watch_autostart = true;
        assert!(!super::follow_daemon_should_run(&s));
        s.calendar_watch = true;
        assert!(super::follow_daemon_should_run(&s));
    }
}
