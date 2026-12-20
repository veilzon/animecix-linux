use crate::api::Client;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn ensure_size_provider(w: i32, h: i32) {
    static CACHE: Mutex<Option<HashMap<(i32, i32), ()>>> = Mutex::new(None);
    let mut guard = CACHE.lock().unwrap();
    let map = guard.get_or_insert_with(HashMap::new);
    if map.contains_key(&(w, h)) {
        return;
    }

    let css = gtk::CssProvider::new();
    css.load_from_data(&format!(
        ".cover-fixed-{w}-{h} {{ \
            min-width:{w}px; \
            min-height:{h}px; \
        }}"
    ));

    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    map.insert((w, h), ());
}

pub fn new_sized_picture(w: i32, h: i32) -> gtk::Picture {
    let pic = gtk::Picture::new();
    pic.set_width_request(w);
    pic.set_height_request(h);
    pic.set_hexpand(false);
    pic.set_vexpand(false);
    pic.set_can_shrink(true);
    pic.set_content_fit(gtk::ContentFit::Cover);

    let size_class = match w {
        0..=60 => "cover-thumb",
        61..=130 => "cover-header",
        131..=150 => "cover-shelf",
        _ => "cover-movie-header",
    };

    ensure_size_provider(w, h);
    let fixed_class = format!("cover-fixed-{w}-{h}");
    pic.set_css_classes(&["cover", size_class, &fixed_class]);
    pic
}

pub struct CoverManager {
    client: Arc<Client>,
    cache: Rc<RefCell<HashMap<String, Option<gtk::gdk::Texture>>>>,
    /// Anahtar → yaklaşık doku baytı (RGBA); LRU bayt bütçesi için.
    bytes: Rc<RefCell<HashMap<String, usize>>>,
    waiters: Rc<RefCell<HashMap<String, Vec<gtk::Picture>>>>,
    queue: Arc<Mutex<VecDeque<String>>>,
    active: Rc<Cell<usize>>,
    /// L1 LRU sırası (önde eski). Negatif (None) girdiler de dahildir.
    order: Rc<RefCell<VecDeque<String>>>,
    /// Başarısız anahtarlar: kalıcı negatif yok, backoff sonrası tekrar denenir.
    failed: Rc<RefCell<HashMap<String, CoverFailure>>>,
    /// Halen işçide/kuyrukta olan URL'ler; mükerrer indirmeyi engeller.
    in_flight: Rc<RefCell<HashSet<String>>>,
    /// `reset()` nesli: eski işçilerin sonucu yeni nesle karışmaz.
    epoch: Rc<Cell<u64>>,
}

#[derive(Clone, Copy)]
struct CoverFailure {
    at: Instant,
    attempts: u32,
}

/// Çözümlü kapak üst sınırı (adet).
const MAX_L1_COVERS: usize = 128;
/// Çözümlü kapak dokularının toplam bellek bütçesi.
const MAX_L1_BYTES: usize = 16 * 1024 * 1024;
/// Geçici kapak hatasından sonra ilk deneme gecikmesi ve üst sınırı.
const COVER_RETRY_BASE_MS: u64 = 3_000;
const COVER_RETRY_MAX_MS: u64 = 60_000;

fn texture_bytes_for(w: i32, h: i32) -> usize {
    (w.max(0) as usize)
        .saturating_mul(h.max(0) as usize)
        .saturating_mul(4)
}

fn texture_bytes(t: &gtk::gdk::Texture) -> usize {
    texture_bytes_for(t.width(), t.height())
}

/// Aynı anda çalışan kapak işçisi (donma testi 1'di; 3 paralel + UI-dışı
/// decode ile hem hızlı hem donmasız).
const MAX_COVER_WORKERS: usize = 3;

/// UI-dışı işçide üretilen ham doku: boyutlar + RGBA/RGB pikseller.
/// `Pixbuf`/`Texture` `Send` olmadığından ham bayt taşınır; UI'da
/// `from_bytes` ile sarılır (yalnızca memcpy + doku sargısı).
struct RawCover {
    w: i32,
    h: i32,
    stride: i32,
    has_alpha: bool,
    pixels: Vec<u8>,
}

fn retry_delay(attempts: u32) -> Duration {
    let exp = attempts.saturating_sub(1).min(5);
    let ms = COVER_RETRY_BASE_MS
        .saturating_mul(1u64 << exp)
        .min(COVER_RETRY_MAX_MS);
    Duration::from_millis(ms)
}

fn parse_cover_key(key: &str, url: &str) -> Option<(i32, i32)> {
    let rest = key.strip_prefix(url)?.strip_prefix('@')?;
    let (ws, hs) = rest.split_once('x')?;
    Some((ws.parse().ok()?, hs.parse().ok()?))
}

impl CoverManager {
    pub fn new(client: Arc<Client>) -> Self {
        Self {
            client,
            cache: Rc::new(RefCell::new(HashMap::new())),
            bytes: Rc::new(RefCell::new(HashMap::new())),
            waiters: Rc::new(RefCell::new(HashMap::new())),
            queue: Arc::new(Mutex::new(VecDeque::new())),
            active: Rc::new(Cell::new(0)),
            order: Rc::new(RefCell::new(VecDeque::new())),
            failed: Rc::new(RefCell::new(HashMap::new())),
            in_flight: Rc::new(RefCell::new(HashSet::new())),
            epoch: Rc::new(Cell::new(0)),
        }
    }

    pub fn clone_ref(&self) -> Self {
        Self {
            client: self.client.clone(),
            cache: self.cache.clone(),
            bytes: self.bytes.clone(),
            waiters: self.waiters.clone(),
            queue: self.queue.clone(),
            active: self.active.clone(),
            order: self.order.clone(),
            failed: self.failed.clone(),
            in_flight: self.in_flight.clone(),
            epoch: self.epoch.clone(),
        }
    }

    /// Bellek önbelleğini sıfırlar (kalite değişimi / wipe öncesi).
    /// Bekleyen kuyruk da düşer; havadaki eski işçiler epoch uyuşmadığı
    /// için yeni neslin durumuna dokunamaz.
    pub fn reset(&self) {
        self.epoch.set(self.epoch.get().wrapping_add(1));
        self.cache.borrow_mut().clear();
        self.bytes.borrow_mut().clear();
        self.order.borrow_mut().clear();
        self.waiters.borrow_mut().clear();
        self.failed.borrow_mut().clear();
        self.in_flight.borrow_mut().clear();
        self.queue.lock().unwrap().clear();
        self.active.set(0);
    }

    fn cache_bytes(&self) -> usize {
        self.bytes.borrow().values().copied().sum()
    }

    /// LRU önbelleğini verilen bayt bütçesine çeker. Görüntülenen
    /// `Picture`'lar kendi texture referanslarını tuttuğu için ekrandaki
    /// kapaklar bu işlemden etkilenmez.
    pub fn trim_budget(&self, max_bytes: usize) {
        let mut order = self.order.borrow_mut();
        while self.cache_bytes() > max_bytes {
            let Some(old) = order.pop_front() else {
                break;
            };
            self.cache.borrow_mut().remove(&old);
            self.bytes.borrow_mut().remove(&old);
            self.failed.borrow_mut().remove(&old);
        }
    }

    /// LRU dokunuşu: anahtarı sona al; adet veya bayt bütçesi taşınca
    /// en eski girdileri at.
    fn lru_touch(&self, key: &str) {
        let mut order = self.order.borrow_mut();
        if let Some(pos) = order.iter().position(|k| k == key) {
            order.remove(pos);
        }
        order.push_back(key.to_string());
        while order.len() > MAX_L1_COVERS || self.cache_bytes() > MAX_L1_BYTES {
            if let Some(old) = order.pop_front() {
                self.cache.borrow_mut().remove(&old);
                self.bytes.borrow_mut().remove(&old);
                self.failed.borrow_mut().remove(&old);
            } else {
                break;
            }
        }
    }

    pub fn cover_picture(&self, url: Option<&str>, w: i32, h: i32) -> gtk::Picture {
        let pic = new_sized_picture(w, h);
        self.load_cover(url, &pic, w, h);
        pic
    }

    /// Kapak yaşam döngüsü: Picture map olunca isteği başlat, unmapped
    /// olunca dokuyu bırak. Tüm doğrudan `cover_picture`/`load_cover`
    /// kullanıcıları da böylece map/unmap güvenli olur.
    pub fn load_cover(&self, url: Option<&str>, pic: &gtk::Picture, w: i32, h: i32) {
        let Some(url) = url else { return };
        let url = crate::api::tmdb_sized_url(url, &self.client.current_cover_quality());
        if !pic.has_css_class("cover-wired") {
            pic.add_css_class("cover-wired");
            let covers = self.clone_ref();
            let url_map = url.clone();
            pic.connect_map(move |p| covers.request_cover(p, &url_map, w, h));
            pic.connect_unmap(|p| p.set_paintable(None::<&gtk::gdk::Texture>));
        }
        if pic.is_mapped() {
            self.request_cover(pic, &url, w, h);
        }
    }

    fn request_cover(&self, pic: &gtk::Picture, url: &str, w: i32, h: i32) {
        let key = format!("{url}@{w}x{h}");
        // NOT: borrow guard'ı lru_touch'tan ÖNCE düşmeli; lru_touch taşmada
        // aynı cache'e borrow_mut yapar (if-let koşul guard'ı gövde boyu yaşar).
        let hit = self.cache.borrow().get(&key).cloned();
        if let Some(Some(t)) = hit {
            self.lru_touch(&key);
            pic.set_paintable(Some(&t));
            return;
        }
        if let Some(None) = hit {
            let wait = self
                .failed
                .borrow()
                .get(&key)
                .and_then(|f| retry_delay(f.attempts).checked_sub(f.at.elapsed()));
            if let Some(remaining) = wait {
                self.schedule_retry(pic, url, w, h, remaining);
                return;
            }
            self.cache.borrow_mut().remove(&key);
            self.failed.borrow_mut().remove(&key);
        }

        self.waiters
            .borrow_mut()
            .entry(key)
            .or_default()
            .push(pic.clone());
        self.enqueue_url(url);
        self.pump_covers();
    }

    fn enqueue_url(&self, url: &str) {
        if self.in_flight.borrow().contains(url) {
            return;
        }
        let mut q = self.queue.lock().unwrap();
        if !q.iter().any(|u| u == url) {
            q.push_back(url.to_string());
        }
    }

    fn schedule_retry(&self, pic: &gtk::Picture, url: &str, w: i32, h: i32, delay: Duration) {
        let weak = pic.downgrade();
        let covers = self.clone_ref();
        let url = url.to_string();
        let delay = delay.max(Duration::from_millis(20));
        glib::timeout_add_local_once(delay, move || {
            if let Some(p) = weak.upgrade() {
                if p.is_mapped() {
                    covers.request_cover(&p, &url, w, h);
                }
            }
        });
    }

    fn dec_active(&self) {
        let curr = self.active.get();
        if curr > 0 {
            self.active.set(curr - 1);
        }
    }

    /// Baytları bir kez çözüp `Pixbuf` verir (aynı URL'nin her boyu
    /// ayrı decode etmez; bkz. `finish_cover_work`).
    fn decode_pixbuf(bytes: &[u8]) -> Option<gdk_pixbuf::Pixbuf> {
        let loader = gdk_pixbuf::PixbufLoader::new();
        loader.write(bytes).ok()?;
        loader.close().ok()?;
        loader.pixbuf()
    }

    /// Pixbuf'tan hedef boyda kırpılmış pixbuf üretir (oranı koruyup
    /// doldur-kırp). Saf pixbuf işlemi: UI-dışı işçide de çalışır.
    fn crop_to_size(src: &gdk_pixbuf::Pixbuf, w: i32, h: i32) -> Option<gdk_pixbuf::Pixbuf> {
        let (sw, sh) = (src.width() as f64, src.height() as f64);
        if sw <= 0.0 || sh <= 0.0 || w <= 0 || h <= 0 {
            return None;
        }
        let scale = (w as f64 / sw).max(h as f64 / sh);
        let (dw, dh) = ((sw * scale).round() as i32, (sh * scale).round() as i32);
        let pb = src.scale_simple(dw, dh, gdk_pixbuf::InterpType::Bilinear)?;
        let x = ((dw - w) / 2).max(0);
        let y = ((dh - h) / 2).max(0);
        Some(pb.new_subpixbuf(x, y, w.min(dw), h.min(dh)))
    }

    fn pump_covers(&self) {
        let max_workers = MAX_COVER_WORKERS;
        let mut active = self.active.get();

        while active < max_workers {
            let url = self.queue.lock().unwrap().pop_front();
            let Some(url) = url else { break };
            if self.in_flight.borrow().contains(&url) {
                continue;
            }
            self.in_flight.borrow_mut().insert(url.clone());

            self.active.set(active + 1);
            active += 1;

            let client = self.client.clone();
            let url2 = url.clone();
            // UI tarafında boyut anlık görüntüsü: devirde eklenen
            // bekleyenler iş bitiminde yeniden kuyruğa girer.
            let sizes: Vec<(String, i32, i32)> = self
                .waiters
                .borrow()
                .keys()
                .filter_map(|key| parse_cover_key(key, &url).map(|(w, h)| (key.clone(), w, h)))
                .collect();
            let (tx, rx) = std::sync::mpsc::channel::<(String, Vec<(String, Option<RawCover>)>)>();
            std::thread::spawn(move || {
                // Ağ + JPEG decode + Bilinear scale TAMAMI işçide;
                // UI'ya yalnız ham piksel taşınır (donma düzeltmesi).
                let bytes = client.get_bytes(&url2);
                let decoded = bytes.as_deref().and_then(Self::decode_pixbuf);
                if bytes.is_some() && decoded.is_none() {
                    // Diske yazılmış olabilecek bozuk/yarım gövde tekrar
                    // kullanılmasın; sonraki deneme ağdan tazelenir.
                    client.invalidate_cached_image(&url2);
                }
                let out: Vec<(String, Option<RawCover>)> = match decoded {
                    Some(src) => sizes
                        .into_iter()
                        .map(|(key, w, h)| {
                            let raw = Self::crop_to_size(&src, w, h).map(|pb| RawCover {
                                w: pb.width(),
                                h: pb.height(),
                                stride: pb.rowstride(),
                                has_alpha: pb.has_alpha(),
                                pixels: pb.read_pixel_bytes().to_vec(),
                            });
                            (key, raw)
                        })
                        .collect(),
                    None => sizes.into_iter().map(|(key, _, _)| (key, None)).collect(),
                };
                let _ = tx.send((url2, out));
            });

            let this = self.clone_ref();
            let epoch = self.epoch.get();
            let url_cb = url.clone();
            glib::timeout_add_local(Duration::from_millis(20), move || match rx.try_recv() {
                Ok((u, done)) => {
                    if this.epoch.get() == epoch {
                        this.finish_cover_work(&u, done);
                        this.dec_active();
                        this.pump_covers();
                    }
                    glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if this.epoch.get() == epoch {
                        this.fail_pending_url(&url_cb);
                        this.dec_active();
                        this.pump_covers();
                    }
                    glib::ControlFlow::Break
                }
            });
        }
    }

    fn mark_failed(&self, url: &str, key: &str, pics: &[gtk::Picture]) {
        let attempts = self
            .failed
            .borrow()
            .get(key)
            .map(|f| f.attempts)
            .unwrap_or(0)
            .saturating_add(1);
        self.cache.borrow_mut().insert(key.to_string(), None);
        self.bytes.borrow_mut().remove(key);
        self.failed.borrow_mut().insert(
            key.to_string(),
            CoverFailure {
                at: Instant::now(),
                attempts,
            },
        );
        self.lru_touch(key);
        if let Some((w, h)) = parse_cover_key(key, url) {
            let delay = retry_delay(attempts);
            for p in pics {
                if p.is_mapped() {
                    self.schedule_retry(p, url, w, h, delay);
                }
            }
        }
    }

    /// İşçi sonuç göndremeden kapandığında bekleyenleri sahipsiz bırakma.
    fn fail_pending_url(&self, url: &str) {
        self.in_flight.borrow_mut().remove(url);
        let items: Vec<(String, Vec<gtk::Picture>)> = {
            let mut waiters = self.waiters.borrow_mut();
            let keys: Vec<String> = waiters
                .keys()
                .filter(|k| parse_cover_key(k, url).is_some())
                .cloned()
                .collect();
            keys.into_iter()
                .filter_map(|k| waiters.remove(&k).map(|pics| (k, pics)))
                .collect()
        };
        for (key, pics) in items {
            self.mark_failed(url, &key, &pics);
        }
        if self
            .waiters
            .borrow()
            .keys()
            .any(|k| parse_cover_key(k, url).is_some())
        {
            self.enqueue_url(url);
        }
    }

    /// İşçi çıktısını uygular: ham pikseli sar + bekleyen resimlere bas.
    /// UI'daki iş yalnız memcpy + doku sargısıdır. Anlık görüntü dışında
    /// kalıp sonradan eklenen bekleyenler yeniden kuyruğa girer.
    fn finish_cover_work(&self, url: &str, done: Vec<(String, Option<RawCover>)>) {
        self.in_flight.borrow_mut().remove(url);
        let mut waiters = self.waiters.borrow_mut();
        let mut successes: Vec<(String, RawCover, Vec<gtk::Picture>)> = Vec::new();
        let mut failures: Vec<(String, Vec<gtk::Picture>)> = Vec::new();
        for (key, raw) in done {
            let Some(pics) = waiters.remove(&key) else {
                continue;
            };
            match raw {
                Some(r) => successes.push((key, r, pics)),
                None => failures.push((key, pics)),
            }
        }
        let requeue = waiters
            .keys()
            .any(|key| parse_cover_key(key, url).is_some());
        drop(waiters);
        for (key, r, pics) in successes {
            let bytes = glib::Bytes::from(r.pixels.as_slice());
            let pb = gdk_pixbuf::Pixbuf::from_bytes(
                &bytes,
                gdk_pixbuf::Colorspace::Rgb,
                r.has_alpha,
                8,
                r.w,
                r.h,
                r.stride,
            );
            let t = gtk::gdk::Texture::for_pixbuf(&pb);
            for p in &pics {
                // Gizli/çıkarılmış kartlara doku referansı verme;
                // görünür olduklarında L1 önbelleğinden bağlanır.
                if p.is_mapped() {
                    p.set_paintable(Some(&t));
                }
            }
            let b = texture_bytes(&t);
            self.cache.borrow_mut().insert(key.clone(), Some(t));
            self.bytes.borrow_mut().insert(key.clone(), b);
            self.failed.borrow_mut().remove(&key);
            self.lru_touch(&key);
        }
        for (key, pics) in failures {
            self.mark_failed(url, &key, &pics);
        }
        if requeue {
            self.enqueue_url(url);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_workers_are_sequential() {
        // Donma düzeltmesi 1 işçiydi; 3 paralel + UI-dışı yük ile denge.
        assert_eq!(
            MAX_COVER_WORKERS, 3,
            "işçi sayısı değişirse kuyruk hesabı gözden geçir"
        );
    }

    #[test]
    fn texture_bytes_uses_rgba_size() {
        assert_eq!(texture_bytes_for(10, 20), 800);
        assert_eq!(texture_bytes_for(0, 20), 0);
        assert_eq!(texture_bytes_for(-1, 20), 0);
    }

    #[test]
    fn reset_clears_mem_state() {
        let m = CoverManager::new(std::sync::Arc::new(Client::new()));
        m.cache.borrow_mut().insert("k".to_string(), None);
        m.bytes.borrow_mut().insert("k".to_string(), 123);
        m.order.borrow_mut().push_back("k".to_string());
        m.waiters.borrow_mut().insert("k".to_string(), Vec::new());
        m.queue.lock().unwrap().push_back("u".to_string());
        m.failed.borrow_mut().insert(
            "k".to_string(),
            CoverFailure {
                at: Instant::now(),
                attempts: 1,
            },
        );
        m.in_flight.borrow_mut().insert("u".to_string());
        m.active.set(1);
        let epoch = m.epoch.get();
        m.reset();
        assert!(m.cache.borrow().is_empty(), "cache boşalmalı");
        assert!(m.bytes.borrow().is_empty(), "bayt sayacı boşalmalı");
        assert!(m.order.borrow().is_empty(), "sıra boşalmalı");
        assert!(m.waiters.borrow().is_empty(), "bekleyenler boşalmalı");
        assert!(m.failed.borrow().is_empty(), "hata tablosu boşalmalı");
        assert!(m.in_flight.borrow().is_empty(), "uçuş tablosu boşalmalı");
        assert!(m.queue.lock().unwrap().is_empty(), "kuyruk boşalmalı");
        assert_eq!(m.active.get(), 0, "sayaç sıfırlanmalı");
        assert_eq!(m.epoch.get(), epoch + 1, "nesil artmalı");
    }

    #[test]
    fn retry_delay_backs_off_and_caps() {
        assert_eq!(retry_delay(0).as_millis(), 3_000);
        assert_eq!(retry_delay(1).as_millis(), 3_000);
        assert_eq!(retry_delay(2).as_millis(), 6_000);
        assert_eq!(retry_delay(3).as_millis(), 12_000);
        assert_eq!(retry_delay(9).as_millis(), 60_000);
    }

    #[test]
    fn cover_key_roundtrip_parses_size() {
        let url = "https://image.tmdb.org/t/p/w185/a.jpg";
        let key = format!("{url}@140x210");
        assert_eq!(parse_cover_key(&key, url), Some((140, 210)));
        assert_eq!(parse_cover_key("başka@1x2", url), None);
        assert_eq!(parse_cover_key(&format!("{url}@bozuk"), url), None);
    }

    #[test]
    fn mark_failed_tracks_attempts_and_negative_entry() {
        let m = CoverManager::new(std::sync::Arc::new(Client::new()));
        let url = "https://image.tmdb.org/t/p/w185/yok.jpg";
        let key = format!("{url}@48x72");
        m.mark_failed(url, &key, &[]);
        assert!(matches!(m.cache.borrow().get(&key), Some(None)));
        assert_eq!(m.failed.borrow().get(&key).map(|f| f.attempts), Some(1));
        m.mark_failed(url, &key, &[]);
        assert_eq!(
            m.failed.borrow().get(&key).map(|f| f.attempts),
            Some(2),
            "ikinci hata deneme sayacını artırmalı"
        );
        assert!(
            retry_delay(2) > retry_delay(1),
            "tekrar aralığı artmalı, kalıcı kilit olmamalı"
        );
    }
}
