use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub(crate) const BASE: &str = "https://animecix.tv";
const TAU: &str = "https://tau-video.xyz";
const API_TTL_SECS: u64 = 3 * 3600;
const IMG_TTL_SECS: u64 = 7 * 24 * 3600;
/// Bölüm listesi en fazla bu kadar bayat olsun; yeni bölüm bildirimi ve
/// sayfa açılışı aynı pencereyi kullanır.
const EPISODES_TTL_SECS: u64 = 15 * 60;
const FOLLOW_EPISODES_TTL_SECS: u64 = EPISODES_TTL_SECS;
/// Film videoları taramasının üst sınırı (sayfa başı ~15 video).
const MOVIE_VIDEO_MAX_ITEMS: usize = 600;
/// Seri bölüm listesi boş dönerse denenen sınırlı film yedeği (2 sayfa).
const SERIES_MOVIE_FALLBACK_ITEMS: usize = 30;

const MAX_JSON_CACHE_ENTRIES: usize = 24;

/// JSON bellek önbelleğine ekler: arama sonuçları cache'lenmez (tek seferlik),
/// taşma durumunda en eski zaman damgalılar atılır (LRU).
fn mem_cache_insert(
    map: &mut HashMap<String, (u64, serde_json::Value)>,
    key: &str,
    t: u64,
    v: serde_json::Value,
) {
    if key.starts_with("search:") {
        return;
    }
    map.insert(key.to_string(), (t, v));
    if map.len() <= MAX_JSON_CACHE_ENTRIES {
        return;
    }
    let mut by_time: Vec<(u64, String)> = map.iter().map(|(k, (ts, _))| (*ts, k.clone())).collect();
    by_time.sort_unstable();
    let excess = map.len() - MAX_JSON_CACHE_ENTRIES;
    for (_, k) in by_time.into_iter().take(excess) {
        map.remove(&k);
    }
}
// NOT: yalnız `#[cfg(not(test))]` kod yolunda kullanılır; test derlemesinde
// ölü-kod kapısına takılmaması için muaf.
#[allow(dead_code)]
const CACHE_VERSION: &str = "3";

pub struct Client {
    pub(crate) http: crate::http::Http,
    /// Kapak/resim istekleri ayrı işçide: API ve bölüm listesi istekleri
    /// görsel indirmelerinin arkasında beklemesin.
    img_http: crate::http::Http,
    cache: std::sync::Mutex<HashMap<String, (u64, serde_json::Value)>>,
    /// Aynı başlık için tekrar ağ araması yapmamak üzere oturum içi önbellek.
    enriched_titles: std::sync::Mutex<HashMap<u64, Title>>,
    /// Aynı cache anahtarı için eşzamanlı ağ isteklerini tekilleştirir.
    inflight: std::sync::Mutex<HashSet<String>>,
    inflight_cv: std::sync::Condvar,
    /// Kapak kalitesinin bellek kopyası (covers hot-path disk okumasın diye).
    /// save_settings + Client::new ile ayarlarla eşlenir.
    cover_quality_mem: std::sync::Mutex<String>,
    cache_dir: PathBuf,
    translators: std::sync::Mutex<HashMap<i64, TranslatorMeta>>,
    /// slug → (zaman, plan verisi). Bellek-içi, TTL 6sa.
    skip_plans: std::sync::Mutex<HashMap<String, (u64, CachedSkip)>>,
    /// Mega AES-CTR proxy'lerinin yaşam boyu (Client kadar).
    mega_proxies: std::sync::Mutex<Vec<crate::mega::MegaProxy>>,
    /// Kasa sırrı önbelleği (zaman, sır). TTL 1sa; el girdisi bypass eder.
    vault: std::sync::Mutex<(u64, String)>,
    /// Cookie oturumu (yerel modda okunmaz; tip korunur).
    #[allow(dead_code)]
    pub(crate) session: std::sync::Mutex<crate::auth::Session>,
    /// Bu açılışta kapak wipe'ı yapıldı mı (popup kararı).
    pub covers_wiped_this_boot: bool,
}

/// Aynı cache anahtarını yükleyen lider bitince bekleyenleri uyandırır.
struct InflightGuard<'a> {
    client: &'a Client,
    key: String,
}

impl Drop for InflightGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut set) = self.client.inflight.lock() {
            set.remove(&self.key);
        }
        self.client.inflight_cv.notify_all();
    }
}

/// Kapak wipe bayrak dosyası (cache kökünde). Eski proses yazar,
/// yeni proses ilk indirmeden önce tüketir (yarış yok).
const WIPE_FLAG_FILE: &str = "covers_wipe_pending";

/// Bayrak varsa covers/ dizinini silip bayrağı kaldırır.
/// Yol parametreli; unit test edilebilir.
pub(crate) fn consume_wipe_flag(cache_dir: &std::path::Path) -> bool {
    let flag = cache_dir.join(WIPE_FLAG_FILE);
    if !flag.exists() {
        return false;
    }
    let _ = std::fs::remove_dir_all(cache_dir.join("covers"));
    let _ = std::fs::create_dir_all(cache_dir.join("covers"));
    let _ = std::fs::remove_file(&flag);
    true
}

/// Sunucu geçmiş kaydı (başlık + tarih + son bölüm).
#[derive(Clone, Debug)]
pub struct ServerEntry {
    pub title: Title,
    pub date: u64,
    pub season: u64,
    pub episode: u64,
}

/// Önbelleğe giren plan verisi (ömür bağımsız, serileşebilir şekil).
#[derive(Clone, Debug, Default)]
pub struct CachedSkip {
    pub times: SkipTimes,
    pub music_op: Option<String>,
    pub music_ed: Option<String>,
    pub song_url: Option<String>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// most-sought hata türü: ağ-hatası ile boş-DB'yi çağıran ayırt eder.
#[derive(Clone, Debug, PartialEq)]
pub enum FetchSkipError {
    NoMeta,
    Network(String),
}

#[derive(Clone, Debug)]
pub struct TranslatorMeta {
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SkipTimes {
    pub op_start: Option<f64>,
    pub op_end: Option<f64>,
    pub ed_start: Option<f64>,
    pub ed_end: Option<f64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FansubInfo {
    pub template_id: i64,
    pub name: String,
    pub rating: f64,
    pub total_votes: i64,
    pub language: String,
    pub approved_only: bool,
    pub mirror_count: usize,
    pub hosts: Vec<String>,
    pub mirrors: Vec<FansubMirror>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FansubMirror {
    pub id: u64,
    pub host: String,
    pub url: String,
    pub quality: Option<String>,
    pub approved: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Title {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub year: Option<i64>,
    #[serde(default)]
    pub title_type: Option<String>,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub season_count: Option<i64>,
    #[serde(default)]
    pub genres: Option<Vec<String>>,
    #[serde(default)]
    pub runtime: Option<i64>,
    #[serde(default)]
    pub backdrop: Option<String>,
    #[serde(default)]
    pub episode_count: Option<i64>,
    #[serde(default)]
    pub release_date: Option<String>,
    #[serde(default)]
    pub rating: Option<f64>,
}

/// Film türü varyantları ("movie", "movies", "film") tek yerden tanınır.
pub fn is_movie_type(kind: Option<&str>) -> bool {
    kind.map(|k| {
        matches!(
            k.trim().to_ascii_lowercase().as_str(),
            "movie" | "movies" | "film"
        )
    })
    .unwrap_or(false)
}

impl Title {
    pub fn is_movie(&self) -> bool {
        is_movie_type(self.title_type.as_deref())
    }

    pub fn from_value(r: &serde_json::Value) -> Option<Title> {
        let id = r["id"].as_u64().or_else(|| r["title_id"].as_u64())?;
        let tt = r["title_type"].as_str().unwrap_or("").to_string();
        let genres = r["genres"].as_array().map(|arr| {
            arr.iter()
                .filter_map(|g| {
                    if g.is_string() {
                        g.as_str().map(|s| s.to_string())
                    } else {
                        g["display_name"]
                            .as_str()
                            .or_else(|| g["name"].as_str())
                            .map(|s| s.to_string())
                    }
                })
                .collect()
        });
        Some(Title {
            id,
            name: r["name"].as_str().unwrap_or("").to_string(),
            year: r["year"].as_i64(),
            title_type: if tt.is_empty() { None } else { Some(tt) },
            poster: r["poster"].as_str().map(|s| s.to_string()),
            backdrop: r["backdrop"].as_str().map(|s| s.to_string()),
            description: r["description"].as_str().map(|s| s.to_string()),
            season_count: r["season_count"].as_i64(),
            genres,
            runtime: r["runtime"].as_i64(),
            episode_count: r["episode_count"].as_i64(),
            release_date: r["release_date"].as_str().map(|s| s.to_string()),
            rating: r["tmdb_vote_average"]
                .as_f64()
                .or_else(|| r["local_vote_average"].as_f64())
                .filter(|v| *v > 0.0),
        })
    }

    pub fn display_name(&self) -> String {
        match self.year {
            Some(y) => format!("{} ({})", self.name, y),
            None => self.name.clone(),
        }
    }

    pub(crate) fn tr_genre(s: &str) -> String {
        let t = match s.trim().to_lowercase().as_str() {
            "drama" => "Dram",
            "animation" => "Animasyon",
            "animasyon" => "Animasyon",
            "comedy" => "Komedi",
            "documentary" => "Belgesel",
            "family" => "Aile",
            "kids" => "Çocuk",
            "news" => "Haber",
            "reality" => "Gerçeklik",
            "soap" => "Pembe Dizi",
            "talk" => "Talk Show",
            "war & politics" => "Savaş & Politika",
            "western" => "Western",
            "crime" => "Suç",
            "mystery" => "Gizem",
            "thriller" => "Gerilim",
            "horror" => "Korku",
            "romance" => "Romantik",
            "music" => "Müzik",
            "war" => "Savaş",
            "fantasy" => "Fantezi",
            "science fiction" => "Bilim Kurgu",
            "sci-fi & fantasy" => "Bilim Kurgu & Fantezi",
            "sci-fi" => "Bilim Kurgu",
            "action & adventure" => "Aksiyon & Macera",
            "action" => "Aksiyon",
            "adventure" => "Macera",
            _ => return s.to_string(),
        };
        t.to_string()
    }

    pub fn genre_line(&self) -> Option<String> {
        let gens = self.genres.as_ref()?;
        let mut parts: Vec<String> = gens
            .iter()
            .map(|g| Self::tr_genre(g))
            .filter(|g| g != "Animasyon")
            .collect();
        parts.dedup();
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("  •  "))
        }
    }

    /// Teknik türleri eleyen ilk anlamlı etiket (kart/hero için).
    /// Anime bağlamında ayırt edici olmayanlar elenir.
    pub fn display_genre(&self) -> Option<String> {
        const TECH: &[&str] = &[
            "animasyon",
            "belgesel",
            "haber",
            "gerçeklik",
            "talk show",
            "pembe dizi",
        ];
        let gens = self.genres.as_ref()?;
        gens.iter().map(|g| Self::tr_genre(g)).find(|t| {
            let f = t.trim().to_lowercase();
            !f.is_empty() && !TECH.contains(&f.as_str())
        })
    }

    /// Kart alt yazısı: anlamlı tür, yoksa yıl, o da yoksa tip.
    /// Boş dönmez (hayalet " " en son).
    pub fn card_subtitle(&self) -> String {
        if let Some(g) = self.display_genre() {
            return g;
        }
        if let Some(y) = self.year {
            return y.to_string();
        }
        if self.is_movie() {
            return "Film".to_string();
        }
        match self.title_type.as_deref() {
            Some("anime") => "Anime".to_string(),
            _ => " ".to_string(),
        }
    }

    fn fmt_release_date(s: &str) -> Option<String> {
        let p: Vec<&str> = s.split('-').collect();
        if p.len() == 3 {
            if let (Ok(y), Ok(m), Ok(d)) = (
                p[0].parse::<i64>(),
                p[1].parse::<i64>(),
                p[2].parse::<i64>(),
            ) {
                return Some(format!("{}/{}/{}", d, m, y));
            }
        }
        None
    }

    pub fn detail_facts(&self) -> Vec<String> {
        let mut facts: Vec<String> = Vec::new();
        if let Some(rt) = self.runtime {
            if rt > 0 {
                facts.push(format!("{} dakika", rt));
            }
        }
        match self.episode_count {
            Some(ec) if ec > 0 => facts.push(format!("{} bölüm", ec)),
            _ if self.is_movie() => facts.push("Film".to_string()),
            _ => {}
        }
        if let Some(rd) = &self.release_date {
            if let Some(d) = Self::fmt_release_date(rd) {
                facts.push(format!("Yayın: {d}"));
            }
        }
        facts
    }

    pub fn meta_line(&self) -> String {
        let parts: Vec<String> = [
            self.year.map(|y| y.to_string()),
            self.title_type.as_deref().map(|t| {
                match t {
                    "anime" => "Anime Serisi",
                    "movie" => "Film",
                    _ => "Dizi",
                }
                .to_string()
            }),
            self.season_count
                .filter(|s| *s > 0 && !self.is_movie())
                .map(|s| format!("{s} Sezon")),
        ]
        .into_iter()
        .flatten()
        .collect();
        parts.join("  •  ")
    }
}

/// `base` başlığının dolu alanlarını korur, boş alanları `extra`'dan tamamlar.
/// Zenginleştirme önbelleği ve arama sonuçları için kullanılır.
pub(crate) fn merge_missing_title(base: &Title, extra: &Title) -> Title {
    let mut out = base.clone();
    if out.name.is_empty() {
        out.name = extra.name.clone();
    }
    if out.year.is_none() {
        out.year = extra.year;
    }
    if out.title_type.is_none() {
        out.title_type = extra.title_type.clone();
    }
    if out.poster.is_none() {
        out.poster = extra.poster.clone();
    }
    if out.backdrop.is_none() {
        out.backdrop = extra.backdrop.clone();
    }
    if out.description.is_none() {
        out.description = extra.description.clone();
    }
    // Bilinen en yüksek sezon sayısını koru: eski kayıttaki eksik sayı
    // yüzünden sonraki sezonlar atlanmasın.
    if extra.season_count.unwrap_or(0) > out.season_count.unwrap_or(0) {
        out.season_count = extra.season_count;
    }
    if !out.genres.as_ref().is_some_and(|g| !g.is_empty()) {
        out.genres = extra.genres.clone();
    }
    if !out.runtime.is_some_and(|r| r > 0) {
        out.runtime = extra.runtime;
    }
    if out.episode_count.is_none_or(|e| e <= 0) {
        out.episode_count = extra.episode_count;
    }
    if !out
        .release_date
        .as_ref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        out.release_date = extra.release_date.clone();
    }
    if out.rating.is_none() {
        out.rating = extra.rating;
    }
    out
}

#[derive(Clone, Debug)]
pub struct Category {
    pub name: String,
    pub items: Vec<Title>,
}

// ---- Keşfet / Haber / Takvim / Son bölümler (Lowell uyarlaması) ----

/// Başlık incelemesi (reviews?titleId=). Giriş ister (UI'da auth sonrası).
/// NOT: Faz 2 (İncelemeler sekmesi) şeması; o zamana dek ölü-kod kapısından muaf.
#[allow(dead_code)]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Review {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub score: f64,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub avatar: Option<String>,
}

/// Son eklenen bölüm (last-episodes). Herkese açık.
#[allow(dead_code)] // İleride "son bölümler" yüzeyi için; testlerle korunuyor.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct LastEpisode {
    #[serde(default)]
    pub title_id: u64,
    #[serde(default)]
    pub title_name: String,
    #[serde(default)]
    pub title_poster: Option<String>,
    #[serde(default)]
    pub title_type: Option<String>,
    #[serde(default)]
    pub season: u64,
    #[serde(default)]
    pub episode: u64,
    #[serde(default)]
    pub release_date: String,
}

impl LastEpisode {
    /// Bölüm listesini açmak için en az bilgiyle başlık kurar.
    #[allow(dead_code)] // LastEpisode yüzeyi bağlanınca kullanılacak.
    pub fn ref_title(&self) -> Title {
        Title {
            id: self.title_id,
            name: if self.title_name.is_empty() {
                format!("Anime #{}", self.title_id)
            } else {
                self.title_name.clone()
            },
            title_type: self.title_type.clone(),
            poster: self.title_poster.clone(),
            ..Default::default()
        }
    }
}

/// Site haberi (/secure/news): başlık + gövde + kapak (meta.image).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NewsItem {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub backdrop: Option<String>,
}

/// Yayın takvimi günü (/secure/calendar): gün + o günkü bölümler.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CalendarEpisode {
    #[serde(default)]
    pub title: Title,
    #[serde(default)]
    pub season: u64,
    #[serde(default)]
    pub episode: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub release_date: String,
    /// Aynı yapımın diğer dillerdeki adları (arama için).
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Kopya kayıt birleştirildiyse grubun diğer başlık kimlikleri.
    #[serde(default)]
    pub alt_title_ids: Vec<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CalendarDay {
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub episodes: Vec<CalendarEpisode>,
}

/// Takvim yanıtını günlere/bölümlere çevirir; kopya satırları birleştirir.
/// Ham JSON üzerinde çalışır çünkü `mal_id`/`tmdb_id`/alternatif adlar
/// `Title` modeline girmeden önce gereklidir.
fn parse_calendar_days(d: &serde_json::Value) -> Vec<CalendarDay> {
    let mut d = d.clone();
    crate::calendar_feed::dedup_calendar_json(&mut d);
    let mut days = Vec::new();
    if let Some(arr) = d["data"].as_array() {
        for day in arr {
            let mut eps = Vec::new();
            if let Some(eparr) = day["episodes"].as_array() {
                for e in eparr {
                    let title = Title::from_value(&e["title"]).unwrap_or(Title {
                        id: Client::u64_field(e, "title_id"),
                        ..Default::default()
                    });
                    eps.push(CalendarEpisode {
                        title,
                        season: Client::u64_field(e, "season_number"),
                        episode: Client::u64_field(e, "episode_number"),
                        name: Client::str_field(e, "name"),
                        description: Client::str_field(e, "description"),
                        poster: e["poster"]
                            .as_str()
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty()),
                        release_date: Client::str_field(e, "release_date"),
                        aliases: e["aliases"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|v| v.as_str().map(str::to_string))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        alt_title_ids: e["alt_title_ids"]
                            .as_array()
                            .map(|a| a.iter().filter_map(serde_json::Value::as_u64).collect())
                            .unwrap_or_default(),
                    });
                }
            }
            days.push(CalendarDay {
                date: Client::str_field(day, "date"),
                episodes: eps,
            });
        }
    }
    days
}

/// ISO-8601 ("2026-09-07T17:00:00.000Z") içinden tarih/saat parçaları.
/// Saat dilimi dönüşümü yapmaz (site UTC verir; gösterimde +3 TSİ eklenir).
pub fn split_iso(s: &str) -> Option<(i64, u32, u32, u32, u32)> {
    let (d, t) = s.split_once('T')?;
    let dp: Vec<&str> = d.split('-').collect();
    if dp.len() != 3 {
        return None;
    }
    let y = dp[0].parse::<i64>().ok()?;
    let m = dp[1].parse::<u32>().ok()?;
    let day = dp[2].parse::<u32>().ok()?;
    let tp: Vec<&str> = t.split(':').collect();
    if tp.len() < 2 {
        return None;
    }
    let hh = tp[0].parse::<u32>().ok()?;
    let mm = tp[1].parse::<u32>().ok()?;
    // TSİ = UTC+3 (gün taşması umursanmaz; rozet gösterimi için yeterli).
    let hh = (hh + 3) % 24;
    Some((y, m, day, hh, mm))
}

/// Keşfet sıraları (etiket, site değeri).
pub const DISCOVER_ORDERS: &[(&str, Option<&str>)] = &[
    ("Popülerite", None),
    ("Kullanıcı Puanı", Some("user_score:desc")),
];

/// Keşfet filtresi (site `/browse` ile birebir).
#[derive(Clone, Debug, Default)]
pub struct DiscoverFilter {
    pub genres: Vec<String>,
    pub keywords: Vec<String>,
    pub title_type: Option<String>,
    pub order: Option<String>,
    pub only_streamable: bool,
    pub page: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Episode {
    pub episode: u64,
    pub season: u64,
    pub name: String,
}

/// AnimeciX "Klipler" akışındaki tek bir klip.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Clip {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub clip_key: String,
    #[serde(default)]
    pub video_url: String,
    #[serde(default)]
    pub still_url: String,
    #[serde(default)]
    pub caption: Option<String>,
    #[serde(default)]
    pub spoiler: bool,
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub end: f64,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub season: u64,
    #[serde(default)]
    pub episode: f64,
    #[serde(default)]
    pub likes: u64,
    #[serde(default)]
    pub views: u64,
    #[serde(default)]
    pub score: f64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub title: ClipTitle,
    #[serde(default)]
    pub user: ClipUser,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ClipTitle {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub backdrop: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ClipUser {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ClipFeed {
    #[serde(default)]
    pub items: Vec<Clip>,
}

/// HTML entity'lerini tek geçişte çözer.
///
/// Sayısal entity'ler önce, isimli entity'ler sonra denenir; `&amp;` da aynı
/// taramada tüketilir, böylece `&amp;lt;` girdisi `&lt;` üretir ve ikinci kez
/// decode edilmez.
pub(crate) fn decode_html_entities(input: &str) -> String {
    fn numeric(tail: &str) -> Option<(char, usize)> {
        let after_amp = tail.strip_prefix('&')?;
        let after_hash = after_amp.strip_prefix('#')?;
        let (radix, digits, prefix_len) = if let Some(hex) = after_hash
            .strip_prefix('x')
            .or_else(|| after_hash.strip_prefix('X'))
        {
            (16, hex, 3)
        } else {
            (10, after_hash, 2)
        };
        let semi = digits.find(';')?;
        if semi == 0 {
            return None;
        }
        let code = u32::from_str_radix(&digits[..semi], radix).ok()?;
        let ch = char::from_u32(code)?;
        Some((ch, prefix_len + semi + 1))
    }

    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        if let Some((ch, consumed)) = numeric(tail) {
            out.push(ch);
            rest = &tail[consumed..];
            continue;
        }
        let named = [
            ("&lt;", '<'),
            ("&gt;", '>'),
            ("&quot;", '"'),
            ("&apos;", '\''),
            ("&amp;", '&'),
        ];
        if let Some((pat, ch)) = named.iter().find(|(pat, _)| tail.starts_with(pat)) {
            out.push(*ch);
            rest = &tail[pat.len()..];
            continue;
        }
        // Tanınmayan `&`: olduğu gibi bırak.
        out.push('&');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

/// `name` alanı bölüm numarasından başka bir şey taşımıyorsa `true`.
/// API diğer sezonlarda "2. Sezon 1. Bölüm", "S02E01" gibi biçimler
/// gönderebiliyor; bunlar da gerçek ad sayılmamalı.
pub(crate) fn is_generic_episode_name(name: &str, episode: u64) -> bool {
    let n = name.trim().to_lowercase();
    let ep = episode.to_string();
    let exact = [
        format!("{ep}. Bölüm"),
        format!("Bölüm {ep}"),
        format!("{ep}. Episode"),
        format!("Episode {ep}"),
    ];
    if exact.iter().any(|p| n == p.to_lowercase()) {
        return true;
    }

    let mut marker = false;
    for word in n.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() || word.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if is_episode_code(word) {
            marker = true;
            continue;
        }
        match word {
            "bölüm" | "bolum" | "episode" | "ep" | "sezon" | "season" => marker = true,
            _ => return false,
        }
    }
    marker
}

/// "S02E01", "s2e1", "2x01" gibi kompakt sezon/bölüm kodları.
fn is_episode_code(word: &str) -> bool {
    let w = word.strip_prefix('s').unwrap_or(word);
    if let Some((season, ep)) = w.split_once('e') {
        return !season.is_empty()
            && !ep.is_empty()
            && season.bytes().all(|c| c.is_ascii_digit())
            && ep.bytes().all(|c| c.is_ascii_digit());
    }
    if let Some((season, ep)) = w.split_once('x') {
        return !season.is_empty()
            && !ep.is_empty()
            && season.bytes().all(|c| c.is_ascii_digit())
            && ep.bytes().all(|c| c.is_ascii_digit());
    }
    false
}

/// Bölüm için gösterilecek adı seçer: gerçek `name` > `description` > numara.
pub(crate) fn episode_display_name(raw_name: &str, description: &str, episode: u64) -> String {
    let raw = decode_html_entities(raw_name).trim().to_string();
    let desc = decode_html_entities(description).trim().to_string();
    if !raw.is_empty() && !is_generic_episode_name(&raw, episode) {
        raw
    } else if !desc.is_empty() {
        desc
    } else if !raw.is_empty() {
        raw
    } else {
        format!("Bölüm {episode}")
    }
}

/// Aynı `(sezon, bölüm)` kayıtlarından gerçek adlı olanı korur (saf).
///
/// Sonuç `(sezon, bölüm)` sırasına göre sıralanır; eşit derecede iyi
/// adaylarda (ikisi de gerçek ya da ikisi de genel) ilk kayıt kalır.
pub(crate) fn dedup_episodes(mut eps: Vec<Episode>) -> Vec<Episode> {
    eps.sort_by_key(|e| (e.season, e.episode));
    let mut out: Vec<Episode> = Vec::with_capacity(eps.len());
    for ep in eps {
        match out.last_mut() {
            Some(kept) if (kept.season, kept.episode) == (ep.season, ep.episode) => {
                let kept_generic = kept.name.trim().is_empty()
                    || is_generic_episode_name(&kept.name, kept.episode);
                let new_generic =
                    ep.name.trim().is_empty() || is_generic_episode_name(&ep.name, ep.episode);
                if kept_generic && !new_generic {
                    *kept = ep;
                }
            }
            _ => out.push(ep),
        }
    }
    out
}

/// Sezon isteklerini birleştirir; başarılı istek sayısını ve ilk hatayı
/// korur. Böylece "hiç istek başarılı olmadı" ile "başarılı ama boş"
/// durumu ayırt edilebilir.
fn merge_season_results(
    results: Vec<Result<Vec<Episode>, String>>,
) -> (Vec<Episode>, usize, Option<String>) {
    let mut all = Vec::new();
    let mut ok_count = 0usize;
    let mut first_err = None;
    for res in results {
        match res {
            Ok(eps) => {
                ok_count += 1;
                all.extend(eps);
            }
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
    }
    (dedup_episodes(all), ok_count, first_err)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub title: Title,
    pub episode: Episode,
    pub ts: u64,
}

/// Sıralı bölüm listesinden komşu bölümü bulur (saf).
/// `dir`: +1 sonraki, -1 önceki. Liste (sezon, bölüm) sırasına konur;
/// film/tekil içerikte veya sınırda `None` (arayüz toast verir).
pub fn neighbor_episode(eps: &[Episode], season: u64, episode: u64, dir: i8) -> Option<Episode> {
    if eps.is_empty() || (dir != 1 && dir != -1) {
        return None;
    }
    let mut sorted: Vec<&Episode> = eps.iter().collect();
    sorted.sort_by_key(|e| (e.season, e.episode));
    sorted.dedup_by_key(|e| (e.season, e.episode));
    let pos = sorted
        .iter()
        .position(|e| e.season == season && e.episode == episode)?;
    if dir > 0 {
        sorted.get(pos + 1).cloned().cloned()
    } else if pos > 0 {
        sorted.get(pos - 1).cloned().cloned()
    } else {
        None
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Watched {
    pub title_id: u64,
    pub episode: u64,
    pub season: u64,
    #[serde(default)]
    pub title_name: Option<String>,
    #[serde(default)]
    pub title_type: Option<String>,
    #[serde(default)]
    pub watched_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MarathonItem {
    pub title: Title,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub added_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct State {
    pub current: Option<Watched>,
    pub watched: HashMap<String, Vec<Watched>>,
    #[serde(default)]
    pub saved: Vec<Title>,
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
    #[serde(default)]
    pub welcome_seen: bool,
    #[serde(default)]
    pub progress: HashMap<String, (f64, f64)>,
    #[serde(default)]
    pub quick_search_tip_seen: bool,
    #[serde(default)]
    pub search_tip_seen: bool,
    #[serde(default)]
    pub right_click_tip_seen: bool,
    #[serde(default)]
    pub tools_tip_seen: bool,
    /// Oynatıcıdaki bölüm çekmecesi ipucu gösterildi mi?
    #[serde(default)]
    pub player_drawer_tip_seen: bool,
    #[serde(default)]
    pub marathon: Vec<MarathonItem>,
    #[serde(default)]
    pub preferred_source: HashMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_loading")]
    pub loading_style: String,
    #[serde(default = "default_quick_search")]
    pub quick_search_enabled: bool,
    #[serde(default = "default_shortcut")]
    pub quick_search_shortcut: String,
    #[serde(default = "default_search_shortcut")]
    pub search_shortcut: String,
    /// Desktop AI komut asistanı açık mı? (Anahtar boşsa çalışmaz.)
    #[serde(default = "default_true")]
    pub assistant_enabled: bool,
    /// OpenCode Go API anahtarı; boşsa asistan kullanılamaz. Loglanmaz.
    #[serde(default)]
    pub assistant_api_key: String,
    #[serde(default = "default_assistant_shortcut")]
    pub assistant_shortcut: String,
    #[serde(default = "default_true")]
    pub auto_fullscreen: bool,
    /// Video varsayılan olarak uygulama içinde mi oynatılsın?
    /// Kapalıysa mevcut harici mpv penceresi kullanılır.
    #[serde(default = "default_true")]
    pub embedded_player: bool,
    /// Gömülü oynatıcıda sağ alttaki İntro/Outro atla düğmesi.
    #[serde(default = "default_true")]
    pub embedded_skip_button: bool,
    /// Gömülü oynatıcıda sol alttaki şarkı kartı.
    #[serde(default = "default_true")]
    pub embedded_song_card: bool,
    /// Gömülü oynatıcıda şarkı kartındaki Shift+M ipucu.
    #[serde(default = "default_true")]
    pub embedded_music_hint: bool,
    #[serde(default = "default_true")]
    pub auto_update: bool,
    #[serde(default = "default_true")]
    pub notify_uptodate: bool,
    #[serde(default = "default_upscale")]
    pub upscale: String,
    /// Donanım decode: "off" (CPU/yazılım) veya "auto" (auto-safe).
    #[serde(default = "default_hwdec")]
    pub hwdec: String,
    #[serde(default)]
    pub light_mode: bool,
    #[serde(default = "default_patience")]
    pub source_patience_secs: u64,
    /// Aynı anda indirilen bölüm sayısı (1-32, varsayılan 1).
    #[serde(default = "default_max_parallel")]
    pub max_parallel_downloads: u64,
    /// mpv ileri önbelleği (MB). Varsayılan 64; yüksek değer daha akıcı
    /// tampon sağlar, daha fazla RAM kullanır.
    #[serde(default = "default_mpv_cache_forward_mb")]
    pub mpv_cache_forward_mb: u64,
    /// mpv geri sarma önbelleği (MB). Varsayılan 16.
    #[serde(default = "default_mpv_cache_back_mb")]
    pub mpv_cache_back_mb: u64,
    /// Listeden silme ipucu gösterildi mi (bir kez, 10sn toast).
    #[serde(default)]
    pub seen_remove_hint: bool,
    #[serde(default)]
    pub default_fansub_template: Option<i64>,
    /// Hatırlanan otomatik çevirinin görünen adı (boşsa yalnız kimlik saklanır).
    #[serde(default)]
    pub default_fansub_name: String,
    #[serde(default = "default_true")]
    pub fansub_ask_each_time: bool,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    /// Haber gövde yazı boyu: "small" / "normal" / "large".
    #[serde(default = "default_news_font")]
    pub news_font_size: String,
    /// Tarayıcıdan alınan cf_clearance bileti (boşsa takılmaz). Log'a yazılmaz.
    #[serde(default)]
    pub cf_clearance: String,
    /// Resmi oynatıcı intro/outro imzası sırrı (boşsa resmi kaynak denenmez).
    /// Kullanıcı Ayarlar'a eliyle girer; repoya/harici günlüğe yazılmaz.
    #[serde(default)]
    pub official_skip_secret: String,
    /// Ana sayfadaki büyük öne çıkan (hero) alan gösterilsin mi?
    #[serde(default = "default_true")]
    pub show_home_hero: bool,
    /// Birlikte izleme odalarında görünen ad (boşsa "Ben").
    #[serde(default)]
    pub watch_party_name: String,
    /// Tema kimliği (sabit palet; örn. "koyu", "bordo").
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Animasyonlu tema arka planı hareket etsin mi? (varsayılan açık;
    /// azaltılmış hareket tercihi ayrıca her zaman önceliklidir).
    #[serde(default = "default_true")]
    pub theme_animation: bool,
    /// Kapak kalitesi: "yuksek" (olduğu gibi), "orta" (w342), "dusuk" (w185).
    #[serde(default = "default_cover_quality")]
    pub cover_quality: String,
    /// Şarkı satırında `Shift+M` ipucu gösterilir (varsayılan açık).
    #[serde(default = "default_true")]
    pub show_music_hint: bool,
    /// İntro/outro başlangıç bildirimleri gösterilir (varsayılan açık).
    #[serde(default = "default_true")]
    pub show_intro_hint: bool,
    /// Oynatma öncesi kalite sorulsun (varsayılan kapalı; indirmeden bağımsız).
    #[serde(default)]
    pub play_ask_quality: bool,
    /// Klavye odağı halkası (varsayılan kapalı).
    #[serde(default)]
    pub keyboard_focus_ring: bool,
    /// VeilzonSubs bölümlerini VVC dosyalarıyla oynat (varsayılan kapalı;
    /// yalnızca gömülü oynatıcıda; dosya yoksa HEVC'e düşülür).
    #[serde(default)]
    pub veilzonsubs_vvc: bool,
    /// Bölüm bitince sıradakine otomatik geç (varsayılan kapalı; manuel
    /// `n`/`p` her zaman açık ve mpv içinden çalışır).
    #[serde(default)]
    pub auto_next: bool,
    /// Otomatik geçiş açıkken outro penceresine girilince outro sonunu
    /// beklemeden sonraki bölüme geç (varsayılan kapalı).
    #[serde(default)]
    pub auto_skip_outro: bool,
    /// İndirme klasörü (boşsa Videolar/Animecix).
    #[serde(default)]
    pub download_dir: Option<String>,
    /// Yenilik popup'ı en son hangi sürümde gösterildi (her sürümde bir kez).
    #[serde(default)]
    pub seen_changelog: String,
    /// Discord Rich Presence açık mı? (varsayılan açık)
    #[serde(default = "default_true")]
    pub discord_rpc_enabled: bool,
    /// Discord IPC soketi; boşsa otomatik bulunur.
    #[serde(default)]
    pub discord_rpc_socket: Option<String>,
    /// Yayın takibi (yeni bölüm bildirimi) açık mı?
    #[serde(default)]
    pub calendar_watch: bool,
    /// Uygulama kapalıyken hafif arka plan takipçisi çalışsın mı?
    #[serde(default)]
    pub calendar_watch_autostart: bool,
    /// Arka plan kontrol aralığı (dakika): 15/30/60.
    #[serde(default = "default_calendar_watch_interval")]
    pub calendar_watch_interval: u64,
}
fn default_loading() -> String {
    "overlay".into()
}
fn default_quick_search() -> bool {
    true
}
fn default_shortcut() -> String {
    "/".into()
}
fn default_search_shortcut() -> String {
    "Ctrl+S".into()
}
fn default_assistant_shortcut() -> String {
    "Ctrl+K".into()
}
fn default_true() -> bool {
    true
}
fn default_upscale() -> String {
    "hafif".into()
}
fn default_hwdec() -> String {
    "off".into()
}
fn default_patience() -> u64 {
    20
}
fn default_calendar_watch_interval() -> u64 {
    15
}
fn default_max_parallel() -> u64 {
    1
}
fn default_mpv_cache_forward_mb() -> u64 {
    64
}
fn default_mpv_cache_back_mb() -> u64 {
    16
}

pub const MPV_CACHE_FORWARD_MIN_MB: u64 = 16;
pub const MPV_CACHE_FORWARD_MAX_MB: u64 = 512;
pub const MPV_CACHE_BACK_MIN_MB: u64 = 4;
pub const MPV_CACHE_BACK_MAX_MB: u64 = 128;
fn default_ui_scale() -> f32 {
    1.0
}
fn default_news_font() -> String {
    "normal".into()
}
fn default_theme() -> String {
    "koyu".into()
}
fn default_cover_quality() -> String {
    "orta".into()
}

/// Haber yazı boyu seçenekleri (id, görünen ad). Sıra ComboRow ile eşleşir.
pub const NEWS_FONT_OPTIONS: [(&str, &str); 3] =
    [("small", "Küçük"), ("normal", "Normal"), ("large", "Büyük")];
/// Kapak kalite seçenekleri (id, görünen ad). Sıra ComboRow indeksleriyle eşleşir.
pub const COVER_QUALITIES: [(&str, &str); 3] =
    [("yuksek", "Yüksek"), ("orta", "Orta"), ("dusuk", "Düşük")];
pub const DEFAULT_COVER_QUALITY: &str = "orta";

/// TMDB kapak URL'sini kaliteye göre boyutlandırır. TMDB dışı URL aynen geçer.
/// Bilinmeyen kalite güvenli varsayılana (orta) düşer.
pub fn tmdb_sized_url(url: &str, quality: &str) -> String {
    if !url.contains("image.tmdb.org/t/p/") {
        return url.to_string();
    }
    let t = match quality {
        "yuksek" => return url.to_string(),
        "dusuk" => "w185",
        _ => "w342",
    };
    url.replace(
        "image.tmdb.org/t/p/original",
        &format!("image.tmdb.org/t/p/{t}"),
    )
    .replace(
        "image.tmdb.org/t/p/w500",
        &format!("image.tmdb.org/t/p/{t}"),
    )
    .replace(
        "image.tmdb.org/t/p/w342",
        &format!("image.tmdb.org/t/p/{t}"),
    )
    .replace(
        "image.tmdb.org/t/p/w185",
        &format!("image.tmdb.org/t/p/{t}"),
    )
}

/// Maraton özet kartı için (tamamlanan_sayısı, yüzde) hesaplar.
/// Girdi: her yapımın 0.0-1.0 arası ilerleme oranı.
/// %100'e ulaşan (0.999+) yapım tamamlanmış sayılır, yüzde ortalamadır.
pub fn marathon_summary(fracs: &[f64]) -> (usize, u32) {
    let total = fracs.len();
    let done = fracs.iter().filter(|f| **f >= 0.999).count();
    let percent = if total > 0 {
        ((fracs.iter().sum::<f64>() / total as f64) * 100.0).round() as u32
    } else {
        0
    };
    (done, percent.min(100))
}

/// Sunucu-koruması/kısıt hatası mı? (403/429/5xx → yeniden deneme + yedek yol adayı)
pub fn is_server_error(e: &str) -> bool {
    e.contains("HTTP 403")
        || e.contains("HTTP 429")
        || e.contains("HTTP 500")
        || e.contains("HTTP 502")
        || e.contains("HTTP 503")
        || e.contains("HTTP 504")
}

/// tau-video gömülü adresinden (embed_id, vid) çıkarır. tau dışı/kısa id'de None.
pub fn parse_tau_embed(url: &str) -> Option<(String, String)> {
    if !url.contains("tau-video.xyz") {
        return None;
    }
    let rest = url.split("/embed/").nth(1)?;
    let (embed_id, vid) = match rest.split_once("?vid=") {
        Some((e, v)) => (e.to_string(), v.to_string()),
        None => (rest.trim_end_matches('?').to_string(), String::new()),
    };
    if embed_id.len() >= 24 {
        Some((embed_id, vid))
    } else {
        None
    }
}

/// tau-video `/api/video` cevabından oynatma + most-sought malzemesi.
/// Resmi istemcideki `Video` tipinin bize lazım olan alt kümesi.
#[derive(Clone, Debug, Default)]
pub struct TauVideoMeta {
    /// `_id` → most-sought `tauId` parametresi.
    pub id: String,
    pub title_id: String,
    pub season_number: String,
    pub episode_number: String,
    /// Çevirmen/şablon kimliği (örn. slug sonundaki `47`).
    pub translator: String,
    /// NOT: yalnız `probe` okur; ana üründe ölü-kod kapısından muaf.
    #[allow(dead_code)]
    pub duration: f64,
}

impl TauVideoMeta {
    /// Resmi slug: `{title_id}_{sezon}_{bölüm}_{çevirmen}` (örn. `13463_1_1_47`).
    pub fn most_sought_slug(&self) -> String {
        format!(
            "{}_{}_{}_{}",
            self.title_id, self.season_number, self.episode_number, self.translator
        )
    }
}

/// `Video` JSON'undan meta çıkarır; kimlik alanları eksikse None döner.
pub fn parse_tau_video_meta(v: &serde_json::Value) -> Option<TauVideoMeta> {
    let id = v["_id"].as_str().filter(|s| !s.is_empty())?.to_string();
    let str_field = |k: &str| -> String {
        v[k].as_str()
            .map(str::to_string)
            .unwrap_or_else(|| v[k].as_u64().map(|n| n.to_string()).unwrap_or_default())
    };
    let title_id = str_field("title_id");
    let translator = str_field("translator");
    if title_id.is_empty() || translator.is_empty() {
        return None;
    }
    Some(TauVideoMeta {
        id,
        title_id,
        season_number: str_field("season_number"),
        episode_number: str_field("episode_number"),
        translator,
        duration: v["duration"].as_f64().unwrap_or(0.0),
    })
}

/// most-sought URL'si kurar (resmi istemcideki `useVideoData` akışı).
pub fn most_sought_url(slug: &str, tau_id: &str) -> String {
    format!("{TAU}/api/most-sought/{slug}?tauId={tau_id}")
}

/// `x-player-sig` imzası: HMAC-SHA256(secret, slug), hex kodlu.
/// Secret resmi ekipten alınır; boş secret ile çağrılmaz (çağıran korur).
pub fn sign_most_sought_slug(secret: &str, slug: &str) -> String {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC her anahtarı kabul eder");
    mac.update(slug.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Resmi intro sırrı kasası: sunucudaki şifreli blob'un adresi.
/// Blob herkese açıktır ama şifrelidir: {"v":1,"nonce":"<24 hex>","ct":"<hex>"}.
pub const SKIP_VAULT_URL: &str =
    "https://raw.githubusercontent.com/veilzon/animecix-linux/main/docs/skip-vault.json";

/// Gömülü varsayılan oynatıcı sırrı: tau-video.xyz herkese açık oynatıcı
/// paketindeki imza anahtarıyla birebir (`assets/index-*.js`, `const gj`;
/// her tarayıcıya inen kod — gizli değil, sitenin kendi istemcisi).
/// El girdisi ve derleme kasası bundan önceliklidir; hiçbiri yoksa imzalı
/// istek (küratör satır + müzik alanları) bununla atılır.
pub const DEFAULT_PLAYER_SECRET: &str = "t4u_pl4y3r_s3cr3t_k3y";

/// Derleme anında gömülen kasa anahtarı (ANIMECIX_VAULT_KEY, 64 hex).
/// Tanımlı değilse kasa kapalıdır; el girdisi yine çalışır.
fn vault_key_hex() -> Option<String> {
    option_env!("ANIMECIX_VAULT_KEY").map(str::to_string)
}

/// Testler/yerel prova için çalışma anı geçersiz kılma (yoksa sabit URL).
fn vault_url() -> String {
    std::env::var("ANIMECIX_VAULT_URL").unwrap_or_else(|_| SKIP_VAULT_URL.to_string())
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || s.is_empty() {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// Kasa blob'unu çözer (AES-256-GCM). Bozuk girdi/yanlış anahtarda None;
/// sır hiçbir koşulda log'a yazılmaz.
pub fn decrypt_vault_secret(key_hex: &str, vault_json: &serde_json::Value) -> Option<String> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Key, Nonce};
    let key_bytes = hex_decode(key_hex)?;
    if key_bytes.len() != 32 {
        return None;
    }
    let nonce_bytes = hex_decode(vault_json["nonce"].as_str()?)?;
    if nonce_bytes.len() != 12 {
        return None;
    }
    let ct = hex_decode(vault_json["ct"].as_str()?)?;
    if ct.is_empty() {
        return None;
    }
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key_bytes));
    let pt = cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ct.as_ref())
        .ok()?;
    String::from_utf8(pt).ok().filter(|s| !s.is_empty())
}

/// Resmi intro/outro aralığı (saniye).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SkipSegment {
    pub from: f64,
    pub to: f64,
}

/// Resmi `MusicData` karşılığı (açılış/kapanış şarkısı).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MusicData {
    pub title: String,
    pub artist: String,
    pub spotify_url: Option<String>,
    pub apple_music_url: Option<String>,
    pub song_link: Option<String>,
}

/// Resmi `SkipMeta` karşılığı: intro/outro + şarkı bilgileri.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SkipMeta {
    pub intro: Option<SkipSegment>,
    pub outro: Option<SkipSegment>,
    pub music: Option<MusicData>,
    pub outro_music: Option<MusicData>,
}

/// Sağlıklı atlama aralığı: negatif yok, bitiş > başlangıç, süre ≥5sn, ≤24sa.
/// Resmi veriye uygulanır (bozuk sunucu verisini eler).
pub fn sane_range(from: f64, to: f64) -> bool {
    from >= 0.0 && to > from && to - from >= 5.0 && to <= 86_400.0
}

fn parse_skip_segment(v: &serde_json::Value) -> Option<SkipSegment> {
    Some(SkipSegment {
        from: v["from"].as_f64()?,
        to: v["to"].as_f64()?,
    })
}

fn parse_music_data(v: &serde_json::Value) -> Option<MusicData> {
    if !v.is_object() {
        return None;
    }
    let title = v["title"].as_str().unwrap_or("").to_string();
    let artist = v["artist"].as_str().unwrap_or("").to_string();
    if title.is_empty() && artist.is_empty() {
        return None;
    }
    let opt = |k: &str| v[k].as_str().map(str::to_string);
    Some(MusicData {
        title,
        artist,
        spotify_url: opt("spotify_url"),
        apple_music_url: opt("apple_music_url"),
        song_link: opt("song_link"),
    })
}

/// most-sought JSON'unu ayrıştırır; bilinmeyen/eksik alanlar sessizce atlanır.
pub fn parse_skip_meta(v: &serde_json::Value) -> SkipMeta {
    SkipMeta {
        intro: parse_skip_segment(&v["intro"]),
        outro: parse_skip_segment(&v["outro"]),
        music: parse_music_data(&v["music"]),
        outro_music: parse_music_data(&v["outro_music"]),
    }
}

impl SkipMeta {
    /// Akıl sağlığı filtresi: ters (8→4), negatif, 5 sn'den kısa veya
    /// 24 saatten uzun aralıkları eler. Çift (başlangıç+bitiş) atomik düşer.
    pub fn sanitized_times(&self) -> SkipTimes {
        let sane = |s: Option<&SkipSegment>| -> (Option<f64>, Option<f64>) {
            match s {
                Some(seg) if sane_range(seg.from, seg.to) => (Some(seg.from), Some(seg.to)),
                _ => (None, None),
            }
        };
        let (op_start, op_end) = sane(self.intro.as_ref());
        let (ed_start, ed_end) = sane(self.outro.as_ref());
        SkipTimes {
            op_start,
            op_end,
            ed_start,
            ed_end,
        }
    }

    /// Şarkı bilgi satırı (toast/OSD). Şarkı yoksa None döner.
    pub fn music_line(&self) -> Option<String> {
        let m = self.music.as_ref()?;
        let mut line = format!("🎵 Açılış: {} — {}", m.title, m.artist);
        if m.spotify_url.is_some() || m.apple_music_url.is_some() {
            line.push_str(" ▶");
        }
        Some(line)
    }

    /// Kapanış şarkısı bilgi satırı. Yoksa None döner.
    pub fn outro_music_line(&self) -> Option<String> {
        let m = self.outro_music.as_ref()?;
        Some(format!("🎵 Kapanış: {} — {}", m.title, m.artist))
    }
}

/// Ham oynatma hatasını kullanıcı diline çevirir. Bilinmeyen metin aynen geçer.
pub fn friendly_play_error(e: &str) -> String {
    if e.starts_with("HTTP 403") {
        return "Sunucu koruması isteği kesti (403). Birazdan tekrar dene.".to_string();
    }
    if e.starts_with("HTTP 429") {
        return "Çok fazla istek gönderildi (429). Biraz bekleyip tekrar dene.".to_string();
    }
    if e.starts_with("HTTP 5") {
        return format!("Sunucu hatası ({e}). Birazdan tekrar dene.");
    }
    if e.contains("SendRequest") || e.contains("error sending request") {
        return "Bağlantı kurulamadı (ağ veya koruma kesti). İnternetini kontrol edip tekrar dene."
            .to_string();
    }
    e.to_string()
}

/// Otomatik çeviri geçiş sırası: seçilen önce, kalanlar verildiği sırayla (tekrarsız).
pub fn fansub_fallback_order(chosen: &FansubInfo, rest: &[FansubInfo]) -> Vec<FansubInfo> {
    let mut out = vec![chosen.clone()];
    out.extend(
        rest.iter()
            .filter(|f| f.template_id != chosen.template_id)
            .cloned(),
    );
    out
}

/// Ayarlardaki kullanıcı dostu donanım hızlandırma modunu mpv değerine çevirir.
pub(crate) fn hwdec_mpv_value(mode: &str) -> &'static str {
    match mode {
        "auto" => "auto-safe",
        _ => "no",
    }
}

/// Upscale için mpv argümanlarını üretir.
///
/// `video_height` biliniyorsa (mpv açılmadan önceki metadata) akıllı skip uygular:
///   - video >= 1080p ise shader (hafif/ultra/hafif_keskin) GPU'yu boşa yakar,
///     sadece hafif_keskin ise unsharp vf uygulanır (shader atlanır).
///   - video < 1080p ise normal akış: shader + unsharp.
pub(crate) fn upscale_mpv_args(
    upscale: &str,
    shader_path: Option<&str>,
    video_height: Option<u32>,
) -> Vec<String> {
    let skip_shader = matches!(video_height, Some(h) if h >= 1080)
        && matches!(upscale, "hafif" | "ultra" | "hafif_keskin");

    match upscale {
        "sharp" => vec![
            "--scale=ewa_lanczossharp".into(),
            "--cscale=ewa_lanczossharp".into(),
        ],
        "hafif" => {
            if skip_shader {
                Vec::new()
            } else {
                match shader_path {
                    Some(p) => vec![format!("--glsl-shaders={p}")],
                    None => Vec::new(),
                }
            }
        }
        "ultra" => {
            if skip_shader {
                Vec::new()
            } else {
                match shader_path {
                    Some(p) => vec![format!("--glsl-shaders={p}")],
                    None => Vec::new(),
                }
            }
        }
        "hafif_keskin" => {
            if skip_shader {
                vec!["--vf=unsharp=5:5:1.0:5:5:0.4".into()]
            } else {
                match shader_path {
                    Some(p) => vec![
                        format!("--glsl-shaders={p}"),
                        "--vf=unsharp=5:5:1.0:5:5:0.4".into(),
                    ],
                    None => vec!["--vf=unsharp=5:5:1.0:5:5:0.4".into()],
                }
            }
        }
        _ => Vec::new(),
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            loading_style: default_loading(),
            quick_search_enabled: default_quick_search(),
            quick_search_shortcut: default_shortcut(),
            search_shortcut: default_search_shortcut(),
            assistant_enabled: true,
            assistant_api_key: String::new(),
            assistant_shortcut: default_assistant_shortcut(),
            auto_fullscreen: default_true(),
            embedded_player: true,
            embedded_skip_button: true,
            embedded_song_card: true,
            embedded_music_hint: true,
            auto_update: default_true(),
            notify_uptodate: default_true(),
            upscale: default_upscale(),
            hwdec: default_hwdec(),
            light_mode: false,
            source_patience_secs: default_patience(),
            max_parallel_downloads: default_max_parallel(),
            mpv_cache_forward_mb: default_mpv_cache_forward_mb(),
            mpv_cache_back_mb: default_mpv_cache_back_mb(),
            seen_remove_hint: false,
            default_fansub_template: None,
            default_fansub_name: String::new(),
            fansub_ask_each_time: true,
            ui_scale: default_ui_scale(),
            news_font_size: default_news_font(),
            cf_clearance: String::new(),
            official_skip_secret: String::new(),
            show_music_hint: true,
            show_intro_hint: true,
            play_ask_quality: false,
            keyboard_focus_ring: false,
            veilzonsubs_vvc: false,
            auto_next: false,
            auto_skip_outro: false,
            show_home_hero: true,
            watch_party_name: String::new(),
            theme: default_theme(),
            theme_animation: true,
            cover_quality: default_cover_quality(),
            download_dir: None,
            seen_changelog: String::new(),
            discord_rpc_enabled: true,
            discord_rpc_socket: None,
            calendar_watch: false,
            calendar_watch_autostart: false,
            calendar_watch_interval: default_calendar_watch_interval(),
        }
    }
}

pub const DEFAULT_PING_HOSTS: &[&str] = &["1.1.1.1", "8.8.8.8", "9.9.9.9"];
pub const DEFAULT_PROBE_URL: &str = "https://cloudflare.com/cdn-cgi/trace";

#[derive(Debug, Clone, PartialEq)]
pub enum InternetStatus {
    Online,
    Offline { reason: String },
}

/// İnternet bağlantısını kontrol eder. Önce ICMP ping dener (root gerektirmez,
/// Linux'ta SOCK_DGRAM ile datagram ping), tüm ping'ler başarısız olursa
/// HTTP fallback (HEAD/GET isteği) ile doğrular. ~3 sn timeout.
/// Paylaşılan engelleyici HTTP istemcisi (tek havuz; her çağrıda ayrı
/// istemci kurmanın thread/havuz maliyetini önler). Varsayılan 30sn zaman
/// aşımı; daha kısa isteyen çağrı isteğe `.timeout()` ekler.
pub(crate) fn shared_blocking_client() -> reqwest::blocking::Client {
    static C: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("paylaşılan engelleyici istemci")
    })
    .clone()
}

pub fn check_internet() -> InternetStatus {
    use std::net::SocketAddr;
    use std::time::Duration;

    let timeout = Duration::from_millis(1500);
    for host in DEFAULT_PING_HOSTS {
        let target = match host.parse::<std::net::IpAddr>() {
            Ok(ip) => SocketAddr::new(ip, 80),
            Err(_) => continue,
        };
        if let Ok(stream) = std::net::TcpStream::connect_timeout(&target, timeout) {
            drop(stream);
            return InternetStatus::Online;
        }
    }

    let client = shared_blocking_client();
    match client
        .get(DEFAULT_PROBE_URL)
        .timeout(Duration::from_secs(3))
        .send()
    {
        Ok(r) if r.status().is_success() => return InternetStatus::Online,
        Ok(r) => {
            return InternetStatus::Offline {
                reason: format!("HTTP {} alındı", r.status()),
            };
        }
        Err(e) => InternetStatus::Offline {
            reason: format!("ağ erişilemez: {e}"),
        },
    }
}

/// Diskteki kapak baytları ham tutulur (zstd kaldırıldı; eski zstd
/// dosyalar covers wipe ile temizlenir, tek tek çözülmez).
fn encode_stored_image(raw: &[u8]) -> Vec<u8> {
    raw.to_vec()
}

/// HTML/hata gövdesi veya boş baytı görsel sanmayı önler.
fn looks_like_image(bytes: &[u8]) -> bool {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return true; // JPEG
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return true;
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return true;
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return true;
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return true; // AVIF/HEIC vb.
    }
    false
}

fn write_file_atomic(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cover".to_string());
    let tmp = path.with_file_name(format!(".{name}.{}.{}.tmp", std::process::id(), n));
    std::fs::write(&tmp, data)?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn decode_stored_image(stored: &[u8]) -> Option<Vec<u8>> {
    looks_like_image(stored).then(|| stored.to_vec())
}

impl Client {
    pub fn new() -> Self {
        let http = crate::http::Http::new(None)
            .unwrap_or_else(|e| panic!("HTTP istemcisi baslatilamadi: {e}"));
        let img_http = crate::http::Http::new(None)
            .unwrap_or_else(|e| panic!("Görsel HTTP istemcisi baslatilamadi: {e}"));

        let cache_dir = {
            let mut p = dirs_cache_or_home();
            p.push(".cache/animecix");
            p
        };
        std::fs::create_dir_all(cache_dir.join("api")).ok();
        std::fs::create_dir_all(cache_dir.join("covers")).ok();

        #[cfg(not(test))]
        let wiped_this_boot: bool;
        #[cfg(not(test))]
        {
            let ver_path = cache_dir.join("api").join(".cache_version");
            let old_ver = std::fs::read_to_string(&ver_path).ok();
            // Sürüm yükselmesi: kapak wipe'ı yeni prosese bırak (bayrak),
            // indirme başlamadan tüketilir (yarış yok).
            if matches!(old_ver.as_deref(), Some(v) if v != CACHE_VERSION) {
                let _ = std::fs::write(cache_dir.join(WIPE_FLAG_FILE), "");
            }
            wiped_this_boot = consume_wipe_flag(&cache_dir);
            if old_ver.as_deref() != Some(CACHE_VERSION) {
                let _ = std::fs::remove_dir_all(cache_dir.join("api"));
                let _ = std::fs::create_dir_all(cache_dir.join("api"));
                let _ = std::fs::write(&ver_path, CACHE_VERSION);
            }
        }

        let c = Self {
            http,
            img_http,
            cache: std::sync::Mutex::new(HashMap::new()),
            enriched_titles: std::sync::Mutex::new(HashMap::new()),
            inflight: std::sync::Mutex::new(HashSet::new()),
            inflight_cv: std::sync::Condvar::new(),
            cache_dir,
            translators: std::sync::Mutex::new(HashMap::new()),
            skip_plans: std::sync::Mutex::new(HashMap::new()),
            mega_proxies: std::sync::Mutex::new(Vec::new()),
            vault: std::sync::Mutex::new((0, String::new())),
            session: std::sync::Mutex::new(crate::auth::Session::load()),
            cover_quality_mem: std::sync::Mutex::new(default_cover_quality()),
            #[cfg(not(test))]
            covers_wiped_this_boot: wiped_this_boot,
            #[cfg(test)]
            covers_wiped_this_boot: false,
        };
        c.set_cf_clearance(&c.load_settings().cf_clearance);
        c.remember_cover_quality(&c.load_settings().cover_quality);
        c
    }

    pub fn set_cf_clearance(&self, v: &str) {
        self.http.set_cf_clearance(v);
        self.img_http.set_cf_clearance(v);
    }

    pub fn load_translators(&self) -> Result<(), String> {
        if !self.translators.lock().unwrap().is_empty() {
            return Ok(());
        }
        let d = self.cache_get("translators:list", 86400, |http| {
            http.get(format!("{BASE}/secure/translators"))
                .header("Accept", "application/json")
                .send()
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json()
                .map_err(|e| e.to_string())
        })?;
        let arr = d.as_array().cloned().unwrap_or_default();
        let mut map = self.translators.lock().unwrap();
        map.clear();
        for t in arr {
            let id = t["id"].as_i64().unwrap_or(0);
            if id == 0 {
                continue;
            }
            let name = t["name"].as_str().unwrap_or("").to_string();
            let long_name = t["translator"].as_str().unwrap_or("").to_string();
            let display = if !name.is_empty() {
                name
            } else {
                long_name.clone()
            };
            map.insert(id, TranslatorMeta { name: display });
        }
        eprintln!("[TRANSLATORS] {} çevirmen yüklendi", map.len());
        Ok(())
    }

    pub fn translator_name(&self, template_id: i64) -> Option<String> {
        self.translators
            .lock()
            .unwrap()
            .get(&template_id)
            .map(|t| t.name.clone())
    }

    fn api_cache_path(&self, key: &str) -> PathBuf {
        let safe: String = key
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.cache_dir.join("api").join(format!("{safe}.json"))
    }

    fn img_cache_path(&self, url: &str) -> PathBuf {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in url.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        let ext = url
            .split('?')
            .next()
            .unwrap_or("")
            .rsplit('.')
            .next()
            .filter(|e| e.len() <= 5 && e.chars().all(|c| c.is_alphanumeric()))
            .unwrap_or("bin");
        self.cache_dir.join("covers").join(format!("{h:x}.{ext}"))
    }

    pub fn sweep_expired_covers(&self) {
        const COVER_DISK_MAX_BYTES: u64 = 500 * 1024 * 1024;
        let dir = self.cache_dir.join("covers");
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };

        let mut files: Vec<(u64, u64, PathBuf)> = Vec::new(); // (mtime, size, path)
        let mut removed_expired = 0u32;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let mtime = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(now);
            let size = meta.len();
            if now.saturating_sub(mtime) >= IMG_TTL_SECS {
                let _ = std::fs::remove_file(&path);
                removed_expired += 1;
            } else {
                files.push((mtime, size, path));
            }
        }

        let mut total: u64 = files.iter().map(|f| f.1).sum();
        let mut removed_overcap = 0u32;
        if total > COVER_DISK_MAX_BYTES {
            files.sort_unstable_by_key(|f| f.0); // en eskiden
            for (_, size, path) in &files {
                if total <= COVER_DISK_MAX_BYTES {
                    break;
                }
                if std::fs::remove_file(path).is_ok() {
                    total = total.saturating_sub(*size);
                    removed_overcap += 1;
                }
            }
        }
        if removed_expired + removed_overcap > 0 {
            eprintln!(
                "[SWEEP] kapak önbelleği: {} süresi dolmuş, {} tavan fazlası silindi",
                removed_expired, removed_overcap
            );
        }
    }

    fn disk_api_load(&self, key: &str) -> Option<(u64, serde_json::Value)> {
        let path = self.api_cache_path(key);
        let text = std::fs::read_to_string(&path).ok()?;
        let mut lines = text.splitn(2, '\n');
        let ts: u64 = lines.next()?.trim().parse().ok()?;
        let json: serde_json::Value = serde_json::from_str(lines.next()?).ok()?;
        Some((ts, json))
    }

    fn disk_api_save(&self, key: &str, ts: u64, value: &serde_json::Value) {
        let path = self.api_cache_path(key);
        let body = format!("{ts}\n{}", serde_json::to_string(value).unwrap_or_default());
        std::fs::write(&path, body).ok();
    }

    fn try_begin_inflight(&self, key: &str) -> bool {
        let mut set = self.inflight.lock().unwrap();
        if set.contains(key) {
            false
        } else {
            set.insert(key.to_string());
            true
        }
    }

    fn wait_inflight(&self, key: &str) {
        let mut set = self.inflight.lock().unwrap();
        while set.contains(key) {
            set = self.inflight_cv.wait(set).unwrap();
        }
    }

    fn cache_get(
        &self,
        key: &str,
        ttl: u64,
        loader: impl FnOnce(&crate::http::Http) -> Result<serde_json::Value, String>,
    ) -> Result<serde_json::Value, String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        {
            let mem = self.cache.lock().unwrap();
            if let Some((t, v)) = mem.get(key) {
                if now.saturating_sub(*t) < ttl {
                    return Ok(v.clone());
                }
            }
        }

        // Aynı anahtar zaten yükleniyorsa ikinci ağ isteği açma; lider
        // bitince bellek/disk önbelleğinden tekrar dene.
        if !self.try_begin_inflight(key) {
            self.wait_inflight(key);
            return self.cache_get(key, ttl, loader);
        }
        let _inflight = InflightGuard {
            client: self,
            key: key.to_string(),
        };

        if let Some((t, v)) = self.disk_api_load(key) {
            if now.saturating_sub(t) < ttl {
                mem_cache_insert(&mut self.cache.lock().unwrap(), key, t, v.clone());
                return Ok(v);
            }
            let stale = v.clone();
            let t0 = std::time::Instant::now();
            let net_res = loader(&self.http);
            if std::env::var_os("ANIMECIX_BENCH").is_some() {
                eprintln!("[bench] api {key} -> {:.1?}ms", t0.elapsed());
            }
            match net_res {
                Ok(fresh) => {
                    mem_cache_insert(&mut self.cache.lock().unwrap(), key, now, fresh.clone());
                    self.disk_api_save(key, now, &fresh);
                    return Ok(fresh);
                }
                Err(_) => {
                    mem_cache_insert(&mut self.cache.lock().unwrap(), key, now, stale.clone());
                    return Ok(stale);
                }
            }
        }

        let t0 = std::time::Instant::now();
        let v = loader(&self.http)?;
        if std::env::var_os("ANIMECIX_BENCH").is_some() {
            eprintln!("[bench] api {key} -> {:.1?}ms", t0.elapsed());
        }
        mem_cache_insert(&mut self.cache.lock().unwrap(), key, now, v.clone());
        self.disk_api_save(key, now, &v);
        Ok(v)
    }

    /// Ana sayfa "Klipler" rafı. Ortak akış herkese açık; 5 dk cache.
    pub fn clips_feed(&self) -> Result<Vec<Clip>, String> {
        let d = self.cache_get("clips:feed", 300, |http| {
            http.get(format!("{BASE}/secure/web/shared-clips/feed"))
                .header("Accept", "application/json")
                .send()
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json()
                .map_err(|e| e.to_string())
        })?;
        let feed: ClipFeed =
            serde_json::from_value(d).map_err(|e| format!("klip akışı okunamadı: {e}"))?;
        Ok(feed
            .items
            .into_iter()
            .filter(|c| !c.video_url.is_empty() && !c.id.is_empty())
            .collect())
    }

    pub fn home_lists(&self) -> Result<Vec<Category>, String> {
        let d = self.cache_get("lists", API_TTL_SECS, |http| {
            http.get(format!("{BASE}/secure/homepage/lists-guests"))
                .header("Accept", "application/json")
                .send()
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json()
                .map_err(|e| e.to_string())
        })?;
        let mut cats = Vec::new();
        if let Some(lists) = d["lists"].as_array() {
            for lst in lists {
                let mut items = Vec::new();
                if let Some(arr) = lst["items"].as_array() {
                    for it in arr {
                        let t = it["title_type"].as_str().unwrap_or("");
                        let m = it["model_type"].as_str().unwrap_or("");
                        if t != "anime" && t != "movie" && m != "title" {
                            continue;
                        }
                        if it["id"]
                            .as_u64()
                            .or_else(|| it["title_id"].as_u64())
                            .is_some()
                        {
                            if let Some(t) = Title::from_value(it) {
                                items.push(t);
                            }
                        }
                    }
                }
                if !items.is_empty() {
                    cats.push(Category {
                        name: lst["name"].as_str().unwrap_or("").to_string(),
                        items,
                    });
                }
            }
        }
        Ok(cats)
    }

    fn parse_search_results(d: &serde_json::Value) -> Vec<Title> {
        let mut out = Vec::new();
        if let Some(results) = d["results"].as_array() {
            for r in results {
                if let Some(t) = Title::from_value(r) {
                    out.push(t);
                }
            }
        }
        out
    }

    pub fn search(&self, q: &str) -> Result<Vec<Title>, String> {
        let key = format!("search:{q}");
        let d = self.cache_get(&key, 300, |http| {
            http.get(format!("{BASE}/secure/search/{}", q))
                .header("Accept", "application/json")
                .query(&[("limit", "20")])
                .send()
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json()
                .map_err(|e| e.to_string())
        })?;
        Ok(Self::parse_search_results(&d))
    }

    /// Ağa çıkmadan yalnız bellek/disk arama önbelleğinden sonuç okur.
    fn search_cached(&self, q: &str) -> Option<Vec<Title>> {
        let key = format!("search:{q}");
        let now = now_secs();
        let mem = {
            let cache = self.cache.lock().ok()?;
            cache
                .get(&key)
                .filter(|(ts, _)| now.saturating_sub(*ts) <= 7 * 24 * 3600)
                .map(|(_, v)| v.clone())
        };
        if let Some(v) = mem {
            return Some(Self::parse_search_results(&v));
        }
        let (ts, v) = self.disk_api_load(&key)?;
        if now.saturating_sub(ts) <= 7 * 24 * 3600 {
            Some(Self::parse_search_results(&v))
        } else {
            None
        }
    }

    fn u64_field(v: &serde_json::Value, key: &str) -> u64 {
        v.get(key)
            .and_then(|x| x.as_u64().or_else(|| x.as_str()?.parse::<u64>().ok()))
            .unwrap_or(0)
    }

    fn str_field(v: &serde_json::Value, key: &str) -> String {
        v.get(key)
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string()
    }

    /// Site haberleri (1-indexli sayfa) → (öğeler, toplam, son_sayfa).
    /// Herkese açık. 1 saat önbellekli. (Lowell uyarlaması.)
    pub fn news(&self, page: u32) -> Result<(Vec<NewsItem>, usize, u32), String> {
        let page = page.max(1);
        let key = format!("news:{page}");
        let d = self.cache_get(&key, 3600, |http| {
            http.get(format!("{BASE}/secure/news"))
                .header("Accept", "application/json")
                .query(&[("page", &page.to_string())])
                .send()
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json()
                .map_err(|e| e.to_string())
        })?;
        let p = &d["pagination"];
        let total = p["total"].as_u64().unwrap_or(0) as usize;
        let last = p["last_page"].as_u64().unwrap_or(1).max(1) as u32;
        let mut out = Vec::new();
        if let Some(arr) = p["data"].as_array() {
            for n in arr {
                let meta = &n["meta"];
                out.push(NewsItem {
                    id: Self::u64_field(n, "id"),
                    title: Self::str_field(n, "title"),
                    body: Self::str_field(n, "body"),
                    created_at: Self::str_field(n, "created_at"),
                    image: meta["image"]
                        .as_str()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                    backdrop: meta["backdrop"]
                        .as_str()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                });
            }
        }
        Ok((out, total, last))
    }

    /// Haftalık yayın takvimi → günler + bölümler. 1 saat önbellekli.
    /// Herkese açık. (Lowell uyarlaması.)
    pub fn calendar(&self) -> Result<Vec<CalendarDay>, String> {
        self.calendar_with_ttl(3600)
    }

    fn calendar_with_ttl(&self, ttl: u64) -> Result<Vec<CalendarDay>, String> {
        let d = self.cache_get("calendar", ttl, |http| {
            http.get(format!("{BASE}/secure/calendar"))
                .header("Accept", "application/json")
                .send()
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json()
                .map_err(|e| e.to_string())
        })?;
        Ok(parse_calendar_days(&d))
    }

    /// Site istek imzası (X-E-H): AES-256-GCM ile sorgu imzalama.
    /// (Lowell137/animecix-linux, MIT lisanslı uyarlama.)
    ///
    /// Angular istemcinin birebir kopyasıdır:
    /// - düz metin: `"{version}" + sorgu-dizesi`
    /// - anahtar: 32 bayt ASCII birleşimi (AES-256)
    /// - değer: `base64(sifreli).base64(iv)` (12 bayt rastgele IV)
    /// - başlık adı: `X-E-H`
    fn sign_query(query: &str) -> Result<String, String> {
        use base64::Engine as _;
        use ring::{aead, rand::SecureRandom};
        const KEY: &[u8; 32] = b"i4C7R2fXGocdYgFLzCbDlsJjukf8G58b";
        let rng = ring::rand::SystemRandom::new();
        let mut iv = [0u8; 12];
        rng.fill(&mut iv)
            .map_err(|_| "rastgele IV üretilemedi".to_string())?;
        let key = aead::LessSafeKey::new(
            aead::UnboundKey::new(&aead::AES_256_GCM, KEY)
                .map_err(|_| "imza anahtarı geçersiz".to_string())?,
        );
        let mut data = format!("{{version}}{query}").into_bytes();
        key.seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(iv),
            aead::Aad::empty(),
            &mut data,
        )
        .map_err(|_| "istek imzalanamadı".to_string())?;
        let eng = base64::engine::general_purpose::STANDARD;
        Ok(format!("{}.{}", eng.encode(&data), eng.encode(iv)))
    }

    /// Keşfet kataloğu: `/secure/titles` + X-E-H imzası (siteyle aynı).
    /// Sayfa 1-indexli. 1 saat önbellekli. (Lowell uyarlaması.)
    pub fn discover(&self, f: &DiscoverFilter) -> Result<(Vec<Title>, usize, u32), String> {
        let page = f.page.max(1);
        let mut q = String::new();
        let mut push = |k: &str, v: &str| {
            if !q.is_empty() {
                q.push('&');
            }
            q.push_str(k);
            q.push('=');
            q.push_str(v);
        };
        if let Some(t) = &f.title_type {
            push("type", t);
        }
        if !f.genres.is_empty() {
            push("genre", &f.genres.join(","));
        }
        if !f.keywords.is_empty() {
            push("keyword", &f.keywords.join(","));
        }
        if let Some(o) = &f.order {
            push("order", o);
        }
        if f.only_streamable {
            push("onlyStreamable", "true");
        }
        push("page", &page.to_string());
        push("perPage", "20");
        let key = format!("discover:{q}");
        let d = self.cache_get(&key, 3600, |http| {
            let sig = Self::sign_query(&q)?;
            http.get(format!("{BASE}/secure/titles?{q}"))
                .header("Accept", "application/json")
                .header("X-Requested-With", "XMLHttpRequest")
                .header("X-E-H", &sig)
                .send()
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json()
                .map_err(|e| e.to_string())
        })?;
        let pg = &d["pagination"];
        let pg = if pg.is_object() { pg } else { &d };
        let total = pg["total"]
            .as_u64()
            .or_else(|| pg["totalData"].as_u64())
            .or_else(|| pg["totalCount"].as_u64())
            .unwrap_or(0) as usize;
        let last = pg["last_page"]
            .as_u64()
            .or_else(|| pg["lastPage"].as_u64())
            .unwrap_or(1)
            .max(1) as u32;
        let mut out = Vec::new();
        let arr = pg["data"]
            .as_array()
            .or_else(|| pg["items"].as_array())
            .or_else(|| pg["titles"].as_array());
        if let Some(arr) = arr {
            // Serde değil from_value: türler obje-dizisi, puanlar string
            // gelebiliyor; katı Deserialize 19/20 öğeyi eliyor (canlı bulgu).
            for v in arr {
                if let Some(t) = Title::from_value(v) {
                    out.push(t);
                }
            }
        }
        Ok((out, total, last))
    }

    pub fn enrich_title(&self, t: &Title) -> Title {
        let has_genres = t.genres.as_ref().is_some_and(|g| !g.is_empty());
        let has_runtime = t.runtime.is_some_and(|r| r > 0);
        let has_release = t
            .release_date
            .as_ref()
            .is_some_and(|s| !s.trim().is_empty());
        if has_genres && has_runtime && has_release {
            return t.clone();
        }

        // Oturum içi negatif/pozitif sonuç: aynı başlık her açılışta
        // yeniden arama yapmasın. Gelen başlığın yeni alanları korunur.
        let cached = self
            .enriched_titles
            .lock()
            .ok()
            .and_then(|m| m.get(&t.id).cloned());
        if let Some(cached) = cached {
            return merge_missing_title(t, &cached);
        }

        let found = (|| {
            if let Ok(cats) = self.home_lists() {
                for cat in &cats {
                    for it in &cat.items {
                        if it.id == t.id {
                            return Some(it.clone());
                        }
                    }
                }
            }
            if let Ok(results) = self.search(&t.id.to_string()) {
                if let Some(src) = results.into_iter().find(|x| x.id == t.id) {
                    return Some(src);
                }
            }
            if !t.name.is_empty() {
                if let Ok(results) = self.search(&t.name) {
                    if let Some(src) = results.into_iter().find(|x| x.id == t.id) {
                        return Some(src);
                    }
                }
            }
            None
        })();

        match found {
            Some(src) => {
                let out = merge_missing_title(t, &src);
                // Yalnızca bulunan sonucu sakla: geçici ağ hatası oturum
                // boyunca negatif önbelleğe dönüşmesin.
                if let Ok(mut map) = self.enriched_titles.lock() {
                    map.insert(t.id, out.clone());
                }
                out
            }
            None => t.clone(),
        }
    }

    pub fn episodes(&self, t: &Title) -> Result<Vec<Episode>, String> {
        self.episodes_with_ttl(t, EPISODES_TTL_SECS)
    }

    /// Bölüm listesini cache'i atlayarak yeniden çeker ("Bölümleri Yenile").
    pub fn episodes_fresh(&self, t: &Title) -> Result<Vec<Episode>, String> {
        self.episodes_with_ttl(t, 0)
    }

    /// Bir yapının tüm sezon bölüm cache'lerini (bellek + disk) düşürür.
    /// Yeni bölüm algılandığında sayfa bir sonraki açılışta taze gelsin.
    pub(crate) fn invalidate_episodes_cache(&self, title_id: u64) {
        let mem_prefix = format!("ep:{title_id}:");
        self.cache
            .lock()
            .unwrap()
            .retain(|key, _| !key.starts_with(&mem_prefix));
        let disk_prefix = format!("ep_{title_id}_");
        let dir = self.cache_dir.join("api");
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(&disk_prefix) && name.ends_with(".json") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    pub(crate) fn episodes_with_ttl(&self, t: &Title, ttl: u64) -> Result<Vec<Episode>, String> {
        if t.is_movie() {
            return self.movie_episodes(t.id);
        }
        let seasons = t.season_count.unwrap_or(1).max(1) as u64;

        let results: Vec<Result<Vec<Episode>, String>> = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for s in 1..=seasons {
                handles.push(scope.spawn(move || {
                    let key = format!("ep:{tid}:{s}", tid = t.id);
                    let d = self.cache_get(&key, ttl, |http| {
                        http.get(format!("{BASE}/secure/related-videos"))
                            .header("Accept", "application/json")
                            .query(&[
                                ("episode", "1"),
                                ("season", &s.to_string()),
                                ("videoId", "0"),
                                ("titleId", &t.id.to_string()),
                            ])
                            .send()
                            .map_err(|e| e.to_string())?
                            .error_for_status()
                            .map_err(|e| e.to_string())?
                            .json()
                            .map_err(|e| e.to_string())
                    })?;
                    let mut season_eps = Vec::new();
                    if let Some(vids) = d["videos"].as_array() {
                        for v in vids {
                            let ep = v["episode_num"].as_u64().unwrap_or(0);
                            let sez = v["season_num"].as_u64().unwrap_or(0);
                            if ep == 0 || sez != s {
                                continue;
                            }
                            let raw_name = v["name"].as_str().unwrap_or("");
                            let desc = v["description"].as_str().unwrap_or("");
                            season_eps.push(Episode {
                                episode: ep,
                                season: sez,
                                name: episode_display_name(raw_name, desc, ep),
                            });
                        }
                    }
                    Ok(season_eps)
                }));
            }
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

        let (all, ok_count, first_err) = merge_season_results(results);

        if all.is_empty() {
            if ok_count == 0 {
                return Err(first_err.unwrap_or_else(|| "Bölüm listesi alınamadı".to_string()));
            }
            // Seride bölüm yok ama film kaydı olabilir: tüm /secure/videos
            // sayfalarını taramak yerine sınırlı bir yedek dene.
            return self.movie_episodes_limited(t.id, SERIES_MOVIE_FALLBACK_ITEMS);
        }
        Ok(all)
    }

    /// Takip edilen yapının **bölüm listesini** takip satırlarına çevirir.
    /// Takvim tarihi kullanılmaz; API'de görünen bölüm "yayınlanmış"tir.
    pub(crate) fn follow_episode_rows(
        &self,
        follow: &crate::follow_store::FollowedTitle,
        now: u64,
    ) -> Result<Vec<crate::follow_store::CalendarRow>, String> {
        self.follow_episode_rows_with_ttl(follow, now, FOLLOW_EPISODES_TTL_SECS)
    }

    /// "Şimdi Kontrol Et": cache'i atlayarak takip listesini denetler.
    pub(crate) fn follow_episode_rows_fresh(
        &self,
        follow: &crate::follow_store::FollowedTitle,
        now: u64,
    ) -> Result<Vec<crate::follow_store::CalendarRow>, String> {
        self.follow_episode_rows_with_ttl(follow, now, 0)
    }

    fn follow_episode_rows_with_ttl(
        &self,
        follow: &crate::follow_store::FollowedTitle,
        now: u64,
        ttl: u64,
    ) -> Result<Vec<crate::follow_store::CalendarRow>, String> {
        let mut title = Title {
            id: follow.title_id,
            name: follow.name.clone(),
            title_type: follow.title_type.clone(),
            season_count: follow.season_count.map(|s| s as i64),
            ..Default::default()
        };
        if title.season_count.is_none() {
            title = self.enrich_title(&title);
        }
        let eps = self.episodes_with_ttl(&title, ttl)?;
        Ok(eps
            .into_iter()
            .map(|e| crate::follow_store::CalendarRow {
                title_id: follow.title_id,
                alt_ids: Vec::new(),
                title_name: follow.name.clone(),
                season: e.season,
                episode: e.episode,
                episode_name: e.name,
                release_epoch: now as i64,
            })
            .collect())
    }

    fn movie_videos(&self, title_id: u64) -> Result<serde_json::Value, String> {
        self.movie_videos_limited(title_id, MOVIE_VIDEO_MAX_ITEMS)
    }

    fn movie_videos_limited(
        &self,
        title_id: u64,
        max_items: usize,
    ) -> Result<serde_json::Value, String> {
        let key = format!("mvid:{title_id}:{max_items}");
        self.cache_get(&key, 6 * 3600, |http| {
            let mut merged: Vec<serde_json::Value> = Vec::new();
            let mut page: u32 = 1;
            loop {
                let r: serde_json::Value = http
                    .get(format!("{BASE}/secure/videos"))
                    .header("Accept", "application/json")
                    .query(&[
                        ("titleId", &title_id.to_string()),
                        ("page", &page.to_string()),
                    ])
                    .send()
                    .map_err(|e| e.to_string())?
                    .error_for_status()
                    .map_err(|e| e.to_string())?
                    .json()
                    .map_err(|e| e.to_string())?;
                if let Some(data) = r["pagination"]["data"].as_array() {
                    merged.extend(data.clone());
                }
                let last = r["pagination"]["last_page"].as_u64().unwrap_or(1);
                if page as u64 >= last || merged.len() >= max_items {
                    break;
                }
                page += 1;
            }
            Ok(serde_json::json!({ "data": merged }))
        })
    }

    fn movie_episodes(&self, title_id: u64) -> Result<Vec<Episode>, String> {
        self.movie_episodes_limited(title_id, MOVIE_VIDEO_MAX_ITEMS)
    }

    fn movie_episodes_limited(
        &self,
        title_id: u64,
        max_items: usize,
    ) -> Result<Vec<Episode>, String> {
        let d = self.movie_videos_limited(title_id, max_items)?;
        let has_full = d["data"]
            .as_array()
            .map(|a| {
                a.iter().any(|v| {
                    v["category"].as_str() == Some("full")
                        && !v["url"].as_str().unwrap_or("").is_empty()
                })
            })
            .unwrap_or(false);
        if has_full {
            Ok(vec![Episode {
                episode: 1,
                season: 1,
                name: "Filmi izle".to_string(),
            }])
        } else {
            Ok(Vec::new())
        }
    }

    pub fn resolve_movie(&self, title_id: u64) -> Result<String, String> {
        let d = self.movie_videos(title_id)?;
        let mut candidates: Vec<serde_json::Value> = Vec::new();
        if let Some(data) = d["data"].as_array() {
            let mut full_videos: Vec<&serde_json::Value> = data
                .iter()
                .filter(|v| {
                    v["category"].as_str() == Some("full")
                        && !v["url"].as_str().unwrap_or("").is_empty()
                })
                .collect();
            full_videos.sort_by(|a, b| {
                let a_tau = a["url"].as_str().unwrap_or("").contains("tau-video.xyz");
                let b_tau = b["url"].as_str().unwrap_or("").contains("tau-video.xyz");
                b_tau.cmp(&a_tau).then_with(|| {
                    let a_votes = a["positive_votes"].as_i64().unwrap_or(0);
                    let b_votes = b["positive_votes"].as_i64().unwrap_or(0);
                    b_votes.cmp(&a_votes)
                })
            });
            candidates = full_videos.into_iter().take(8).cloned().collect();
        }
        if candidates.is_empty() {
            return Err("film kaynağı bulunamadı".to_string());
        }

        let found: Option<(u64, String)> = std::thread::scope(|scope| {
            let (tx, rx) = std::sync::mpsc::channel();
            for v in candidates {
                let tx = tx.clone();
                let http = self.http.clone();
                scope.spawn(move || {
                    let url = v["url"].as_str().unwrap_or("");
                    if let Ok(mp4) = self.resolve_embed(url) {
                        let size = http
                            .head(&mp4)
                            .send()
                            .ok()
                            .and_then(|r| r.content_length())
                            .unwrap_or(0);
                        let _ = tx.send((size, mp4));
                    }
                });
            }
            drop(tx);
            let mut best: Option<(u64, String)> = None;
            for (size, url) in rx.iter() {
                if let Some((ref mut best_size, _)) = best {
                    if size > *best_size {
                        *best_size = size;
                        best = Some((size, url));
                    }
                } else {
                    best = Some((size, url));
                }
            }
            best
        });

        match found {
            Some((_, mp4)) => Ok(mp4),
            None => Err("film kaynağı çözülemedi".to_string()),
        }
    }

    fn resolve_embed(&self, url: &str) -> Result<String, String> {
        // VeilzonSubs doğrudan MKV yönlendiricisidir; embed host gibi
        // çözülmeye çalışılmamalı. 302 hedefi mpv/indirme katmanında izlenir.
        if crate::veilzonsubs::is_direct_url(url) {
            return Ok(url.to_string());
        }
        if let Some(link) = crate::mega::parse_link(url) {
            let proxy = crate::mega::start_proxy(link)?;
            let local = proxy.url.clone();
            self.mega_proxies.lock().unwrap().push(proxy);
            return Ok(local);
        }
        if let Some((embed_id, vid)) = parse_tau_embed(url) {
            return self.tau_resolve(&embed_id, &vid);
        }
        if url.contains("sibnet.ru") {
            return self.sibnet_resolve(url);
        }
        if url.contains("streamtape.com") {
            return self.streamtape_resolve(url);
        }
        let host = url
            .split("//")
            .nth(1)
            .unwrap_or(url)
            .split('/')
            .next()
            .unwrap_or(url)
            .to_string();
        Err(format!("{host} kaynağı şu an çözülemiyor"))
    }

    fn sibnet_resolve(&self, url: &str) -> Result<String, String> {
        let html = self
            .http
            .get(url)
            .timeout(4)
            .send()
            .map_err(|e| format!("sibnet: {e}"))?
            .error_for_status()
            .map_err(|e| format!("sibnet: {e}"))?
            .text()
            .map_err(|e| format!("sibnet: {e}"))?;
        if let Some(pos) = html.find("/v/") {
            let start = html[pos..].find(".mp4").map(|p| pos + p + 4);
            if let Some(end) = start {
                let path = &html[pos..end];
                return Ok(format!("https://video.sibnet.ru{path}"));
            }
        }
        Err("sibnet mp4 bulunamadı".to_string())
    }

    fn streamtape_resolve(&self, url: &str) -> Result<String, String> {
        let html = self
            .http
            .get(url)
            .timeout(4)
            .send()
            .map_err(|e| format!("streamtape: {e}"))?
            .error_for_status()
            .map_err(|e| format!("streamtape: {e}"))?
            .text()
            .map_err(|e| format!("streamtape: {e}"))?;
        if html.contains("\"nofile\"") {
            return Err("streamtape videosu kaldırılmış".to_string());
        }
        if let Some(start) = html.find("get_video?id=") {
            let mut end = start + 13;
            while end < html.len() {
                let c = html.as_bytes()[end] as char;
                if c == '"' || c == '\'' || c == '<' || c == ' ' || c == ')' {
                    break;
                }
                end += 1;
            }
            let id = &html[start..end];
            if id.len() > 30 {
                return Ok(format!("https://streamtape.com/{id}"));
            }
        }
        Err("streamtape çözülemedi".to_string())
    }

    fn tau_resolve(&self, embed_id: &str, vid: &str) -> Result<String, String> {
        self.tau_resolve_full(embed_id, vid).map(|(u, _)| u)
    }

    /// tau çözümleme + video metası (most-sought malzemesi).
    /// Meta çıkarılamazsa URL yine döner, meta None olur.
    fn tau_resolve_full(
        &self,
        embed_id: &str,
        vid: &str,
    ) -> Result<(String, Option<TauVideoMeta>), String> {
        let mut url = format!("{TAU}/api/video/{embed_id}");
        if !vid.is_empty() {
            url.push_str(&format!("?vid={vid}"));
        }
        let d = self
            .http
            .get(&url)
            .header("Accept", "application/json")
            .timeout(4)
            .send()
            .map_err(|e| format!("tau api: {e}"))?
            .error_for_status()
            .map_err(|e| format!("tau api: {e}"))?
            .json::<serde_json::Value>()
            .map_err(|e| format!("tau json: {e}"))?;
        let meta = parse_tau_video_meta(&d);
        let mut best: Option<(String, String)> = None;
        if let Some(urls) = d["urls"].as_array() {
            for u in urls {
                if let Some(uu) = u["url"].as_str() {
                    let label = u["label"].as_str().unwrap_or("").to_string();
                    if label == "1080p" {
                        best = Some((label, uu.to_string()));
                        break;
                    }
                    if best.is_none() {
                        best = Some((label, uu.to_string()));
                    }
                }
            }
        }
        match best {
            Some((_, u)) => Ok((u, meta)),
            None => Err("tau-video url bulunamadı".to_string()),
        }
    }

    /// İstenen kalite, bulunan etiketi kabul ediyor mu? `best` serbesttir;
    /// `1080p` asla 720p/480p'ye sessizce düşmez.
    pub fn quality_accepts(requested: &str, found: &str) -> bool {
        match requested {
            "1080p" => found == "1080p",
            "720p" => found == "720p" || found == "480p",
            "480p" => found == "480p",
            _ => true,
        }
    }

    /// Kalite tercihi → etiket öncelik sırası. "best" hepsinin üst kümesidir.
    pub fn quality_preference(quality: &str) -> Vec<&'static str> {
        match quality {
            "720p" => vec!["720p", "480p"],
            "480p" => vec!["480p"],
            _ => vec!["1080p", "720p", "480p"],
        }
    }

    /// Etiket listesinden tercihe uyan ilk (etiket, url) çifti. Yoksa ilk girdi.
    pub fn pick_quality_url(
        urls: &[(String, String)],
        prefer: &[&str],
    ) -> Option<(String, String)> {
        for p in prefer {
            if let Some((l, u)) = urls.iter().find(|(l, _)| l == p) {
                return Some((l.clone(), u.clone()));
            }
        }
        urls.first().cloned()
    }

    /// Katı seçim: istenen kalite listede yoksa None (sessiz üst-kaliteye düşmez).
    /// "best" her zaman serbesttir; "720p" 480p'ye inebilir; "480p" yalnızca 480p'dir.
    #[allow(dead_code)] // İndirme kalite politikası testlerle korunuyor.
    pub fn pick_strict(urls: &[(String, String)], quality: &str) -> Option<(String, String)> {
        match quality {
            "1080p" => urls.iter().find(|(l, _)| l == "1080p").cloned(),
            "480p" => urls.iter().find(|(l, _)| l == "480p").cloned(),
            "720p" => urls
                .iter()
                .find(|(l, _)| l == "720p" || l == "480p")
                .cloned(),
            _ => Self::pick_quality_url(urls, &Self::quality_preference(quality)),
        }
    }

    /// tau mirror'ının kalite JSON'unu (bellek/disk cache'li) getirir.
    fn tau_quality_json(&self, mirror_url: &str) -> Result<serde_json::Value, String> {
        let (embed_id, vid) =
            parse_tau_embed(mirror_url).ok_or_else(|| "tau embed değil".to_string())?;
        let key = format!("tauq:{embed_id}:{vid}");
        self.cache_get(&key, 600, |http| {
            let mut url = format!("{TAU}/api/video/{embed_id}");
            if !vid.is_empty() {
                url.push_str(&format!("?vid={vid}"));
            }
            http.get(&url)
                .header("Accept", "application/json")
                .timeout(6)
                .send()
                .map_err(|e| format!("tau api: {e}"))?
                .error_for_status()
                .map_err(|e| format!("tau api: {e}"))?
                .json::<serde_json::Value>()
                .map_err(|e| format!("tau json: {e}"))
        })
    }

    fn best_tau_label(d: &serde_json::Value) -> Option<String> {
        let labels = d["urls"]
            .as_array()?
            .iter()
            .filter_map(|u| u["label"].as_str().map(str::to_string));
        let mut best: Option<String> = None;
        for label in labels {
            if best
                .as_deref()
                .is_none_or(|b| Self::quality_rank(&label) < Self::quality_rank(b))
            {
                best = Some(label);
            }
        }
        best
    }

    fn quality_rank(label: &str) -> u8 {
        match label {
            "1080p" => 0,
            "720p" => 1,
            "480p" => 2,
            _ => 3,
        }
    }

    pub(crate) fn resolution_from_quality(q: Option<&str>) -> Option<String> {
        let q = q?;
        let lower = q.to_ascii_lowercase();
        ["1080p", "720p", "480p"]
            .into_iter()
            .find(|l| lower.contains(l))
            .map(str::to_string)
    }

    /// Fansub seçim kartında gösterilecek en iyi kalite etiketi.
    /// tau için tek API isteği; diğer hostlarda mirror kalite alanı varsa.
    pub fn probe_fansub_quality(&self, fs: &FansubInfo) -> Option<String> {
        if crate::veilzonsubs::is_client_source(fs) {
            return Some(crate::veilzonsubs::STATIC_QUALITY.to_string());
        }
        for m in &fs.mirrors {
            if let Some(q) = Self::resolution_from_quality(m.quality.as_deref()) {
                return Some(q);
            }
            if parse_tau_embed(&m.url).is_some() {
                if let Ok(d) = self.tau_quality_json(&m.url) {
                    if let Some(label) = Self::best_tau_label(&d) {
                        return Some(label);
                    }
                }
            }
        }
        None
    }

    /// Aynalar içinden en iyi kaliteli tau kaynağını seçer; tau yoksa
    /// hızlı `resolve_first` yoluna düşer. Dönüş: (mp4, embed, etiket).
    pub fn resolve_best_quality(
        self: &Arc<Self>,
        urls: &[String],
        preferred_host: Option<&str>,
    ) -> Result<(String, String, String), String> {
        let tau: Vec<String> = urls
            .iter()
            .filter(|u| parse_tau_embed(u).is_some())
            .take(4)
            .cloned()
            .collect();
        if !tau.is_empty() {
            let (tx, rx) = std::sync::mpsc::channel::<(String, String, String)>();
            for url in tau {
                let client = self.clone();
                let tx = tx.clone();
                std::thread::spawn(move || {
                    if let Ok((label, mp4)) = client.resolve_mirror_quality(&url, "best") {
                        let _ = tx.send((mp4, url, label));
                    }
                });
            }
            drop(tx);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
            let mut best: Option<(u8, String, String, String)> = None;
            while let Some(remain) = deadline.checked_duration_since(std::time::Instant::now()) {
                match rx.recv_timeout(remain) {
                    Ok((mp4, embed, label)) => {
                        let rank = Self::quality_rank(&label);
                        if best.as_ref().is_none_or(|(r, _, _, _)| rank < *r) {
                            best = Some((rank, mp4, embed, label));
                        }
                        if rank == 0 {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            if let Some((_, mp4, embed, label)) = best {
                eprintln!(
                    "[RESOLVE] en iyi kaynak: {label} ({})",
                    Self::source_host_hint(&embed)
                );
                return Ok((mp4, embed, label));
            }
        }
        self.resolve_first(urls, preferred_host)
            .map(|(mp4, embed)| (mp4, embed, String::new()))
    }

    /// Ayna URL'sinden kalite-sınırlı doğrudan video URL'si çözer.
    /// tau'da tercih uygulanır; diğer hostlarda mevcut tek kalite döner.
    /// Dönüş SIRASI: (etiket, mp4_url). Etiket boşsa çağıran yedeğe düşer.
    pub fn resolve_mirror_quality(
        &self,
        mirror_url: &str,
        quality: &str,
    ) -> Result<(String, String), String> {
        if parse_tau_embed(mirror_url).is_some() {
            let d = self.tau_quality_json(mirror_url)?;
            let urls: Vec<(String, String)> = d["urls"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|u| {
                            Some((
                                u["label"].as_str().unwrap_or("").to_string(),
                                u["url"].as_str()?.to_string(),
                            ))
                        })
                        .collect()
                })
                .unwrap_or_default();
            return Self::pick_quality_url(&urls, &Self::quality_preference(quality))
                .ok_or_else(|| "tau-video url bulunamadı".to_string());
        }
        self.resolve_embed(mirror_url).map(|u| (String::new(), u))
    }

    /// İndirme için katı çözüm: istenen kalite aynada yoksa Err (sessiz upgrade yok).
    /// tau dışı hostlarda tek kalite döner (doğrulanamaz, aynen geçer).
    pub fn resolve_mirror_quality_strict(
        &self,
        mirror_url: &str,
        quality: &str,
    ) -> Result<(String, String), String> {
        if parse_tau_embed(mirror_url).is_some() {
            let (label, url) = self.resolve_mirror_quality(mirror_url, quality)?;
            let ok = Self::quality_accepts(quality, &label);
            return if ok {
                Ok((label, url))
            } else {
                Err(format!("{quality} bu aynada yok (bulunan: {label})"))
            };
        }
        self.resolve_embed(mirror_url).map(|u| (String::new(), u))
    }

    /// Oynatılan aynaların gömülü adreslerinden ilk tau metasını çeker.
    /// best-video ucuna dokunmaz (dalgada 403 yer). Meta yoksa None.
    pub fn tau_meta_from_embeds(&self, embeds: &[String]) -> Option<TauVideoMeta> {
        for e in embeds {
            let (id, vid) = match parse_tau_embed(e) {
                Some(p) => p,
                None => continue,
            };
            match self.tau_resolve_full(&id, &vid) {
                Ok((_, meta)) => {
                    if meta.is_some() {
                        return meta;
                    }
                }
                Err(e) => eprintln!("[SKIP-RESMI] tau meta: {e}"),
            }
        }
        None
    }

    /// Kullanılabilir intro sırrını çözer: önce Ayarlar'daki el girdisi,
    /// sonra derleme anahtarıyla sunucudaki şifreli kasa (1sa önbellekli),
    /// en son gömülü varsayılan oynatıcı sırrı. Kaynağıyla döner
    /// ("manuel"/"kasa"/"varsayılan"); değer log'a yazılmaz.
    /// Varsayılan sayesinde kullanıcı hiçbir şey girmeden imzalı istek
    /// atılır (küratör satır + müzik alanları gelir).
    pub fn resolve_skip_secret(&self, manual: &str) -> Option<(String, &'static str)> {
        let m = manual.trim();
        if !m.is_empty() {
            return Some((m.to_string(), "manuel"));
        }
        if let Ok(g) = self.vault.lock() {
            if !g.1.is_empty() && now_secs().saturating_sub(g.0) < 3600 {
                return Some((g.1.clone(), "kasa"));
            }
        }
        if vault_key_hex().is_some() {
            let res: Option<String> = (|| {
                let key = vault_key_hex()?;
                let body: serde_json::Value = self
                    .http
                    .get(vault_url())
                    .header("Accept", "application/json")
                    .timeout(5)
                    .send()
                    .ok()?
                    .error_for_status()
                    .ok()?
                    .json()
                    .ok()?;
                decrypt_vault_secret(&key, &body)
            })();
            if let Some(s) = res {
                if let Ok(mut g) = self.vault.lock() {
                    *g = (now_secs(), s.clone());
                }
                return Some((s, "kasa"));
            }
            eprintln!("[SKIP-RESMI] kasa çözülemedi, varsayılan sırra düşülüyor");
        }
        Some((DEFAULT_PLAYER_SECRET.to_string(), "varsayılan"))
    }

    /// slug → önbellek planı (6sa). Dalgalarda tekrar izleme anında açılır.
    pub fn skip_cache_get(&self, slug: &str) -> Option<CachedSkip> {
        let map = self.skip_plans.lock().ok()?;
        let (t, cs) = map.get(slug)?;
        if now_secs().saturating_sub(*t) < 6 * 3600 {
            Some(cs.clone())
        } else {
            None
        }
    }

    pub fn skip_cache_put(&self, slug: &str, cs: &CachedSkip) {
        if let Ok(mut map) = self.skip_plans.lock() {
            let now = now_secs();
            map.retain(|_, (t, _)| now.saturating_sub(*t) < 6 * 3600);
            if map.len() >= 64 {
                if let Some(oldest) = map
                    .iter()
                    .min_by_key(|(_, (t, _))| *t)
                    .map(|(k, _)| k.clone())
                {
                    map.remove(&oldest);
                }
            }
            map.insert(slug.to_string(), (now, cs.clone()));
        }
    }

    /// Resmi intro/outro + müzik bilgisini çeker (most-sought), 3 denemeli.
    /// Ok(içi boş) = DB'de yok; Err = ağ-hatası (çağıran ayırt eder).
    /// Sır opsiyonel: varsa imzalı denenir (müzik alanları imzada
    /// gelebilir), yoksa imzasız devam edilir (intro/outro herkese açık).
    pub fn fetch_official_skip(
        &self,
        meta: &TauVideoMeta,
        secret: Option<&str>,
    ) -> Result<SkipMeta, FetchSkipError> {
        if meta.id.is_empty() {
            return Err(FetchSkipError::NoMeta);
        }
        let slug = meta.most_sought_slug();
        let sig = secret
            .filter(|s| !s.is_empty())
            .map(|s| sign_most_sought_slug(s, &slug));
        if sig.is_none() {
            eprintln!("[SKIP-RESMI] sır yok, imzasız deneniyor (slug={slug})");
        }
        let url = most_sought_url(&slug, &meta.id);
        let mut last_err = String::new();
        for attempt in 0..3 {
            let mut req = self
                .http
                .get(&url)
                .header("Accept", "application/json")
                .timeout(5);
            if let Some(s) = &sig {
                req = req.header("x-player-sig", s);
            }
            let r: Result<serde_json::Value, String> = req
                .send()
                .map_err(|e| e.to_string())
                .and_then(|r| r.error_for_status().map_err(|e| e.to_string()))
                .and_then(|r| r.json().map_err(|e| e.to_string()));
            match r {
                Ok(v) => {
                    // Müzik teşhisi: sunucunun döndüğü ham anahtarlar loglanır
                    // (müzik gelirse parser zaten akıtır).
                    if let Some(o) = v.as_object() {
                        let keys: Vec<&str> = o.keys().map(String::as_str).collect();
                        eprintln!("[SKIP-RESMI] slug={slug} anahtarlar={keys:?}");
                    }
                    return Ok(parse_skip_meta(&v));
                }
                Err(e) => {
                    last_err = e;
                    if attempt + 1 < 3 {
                        std::thread::sleep(std::time::Duration::from_millis(800));
                    }
                }
            }
        }
        eprintln!("[SKIP-RESMI] most-sought alınamadı (3 deneme): {last_err}");
        Err(FetchSkipError::Network(last_err))
    }

    fn find_embed(
        &self,
        title_id: u64,
        episode: u64,
        season: u64,
    ) -> Result<(String, String), String> {
        let url = format!(
            "{BASE}/secure/best-video?titleId={title_id}&episode={episode}&season={season}"
        );
        let resp = self
            .http
            .get(&url)
            .header("Accept", "application/json")
            .send()
            .map_err(|e| format!("best-video: {e}"))?;
        let final_url = resp.url().to_string();
        if let Some(pos) = final_url.find("/embed/") {
            let rest = &final_url[pos + 7..];
            let id: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
            if id.len() >= 24 {
                let vid = final_url.split("vid=").nth(1).unwrap_or("").to_string();
                return Ok((id[..24].to_string(), vid));
            }
        }
        if let Some(qpos) = final_url.find("?") {
            if final_url.contains("tau-video") && final_url.contains("/embed/") {
                let rest = &final_url[..qpos];
                let id: String = rest.rsplit('/').next().unwrap_or("").to_string();
                let vid = final_url.split("vid=").nth(1).unwrap_or("").to_string();
                if id.len() == 24 {
                    return Ok((id, vid));
                }
            }
        }
        Err(format!("embed bulunamadı: {final_url}"))
    }

    /// Bölüm puan ham verisi (aynı `evp:` önbelleği; ek istek atmaz).
    /// `put-title` ilk videosu buradan alınır.
    pub fn episode_points_raw(
        &self,
        title_id: u64,
        episode: u64,
        season: u64,
    ) -> Result<serde_json::Value, String> {
        let key = format!("evp:{title_id}:{season}:{episode}");
        self.cache_get(&key, 1800, |http| {
            http.get(format!("{BASE}/secure/episode-videos-points"))
                .header("Accept", "application/json")
                .query(&[
                    ("titleId", &title_id.to_string()),
                    ("episode", &episode.to_string()),
                    ("season", &season.to_string()),
                ])
                .send()
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json()
                .map_err(|e| e.to_string())
        })
    }

    pub fn episode_candidates(
        &self,
        title_id: u64,
        episode: u64,
        season: u64,
    ) -> Result<Vec<String>, String> {
        let d = self.episode_points_raw(title_id, episode, season)?;
        let videos = d["videos"].as_array().cloned().unwrap_or_default();
        if videos.is_empty() {
            return Ok(Vec::new());
        }
        let points = &d["translatorPoints"];

        let mut groups: Vec<(i64, f64, i64, Vec<serde_json::Value>)> = Vec::new();
        for v in &videos {
            let tpl = v["template"].as_i64().unwrap_or(0);
            let point = points[tpl.to_string()].as_f64().unwrap_or(0.0);
            let votes = v["positive_votes"].as_i64().unwrap_or(0);
            if let Some(g) = groups.iter_mut().find(|g| g.0 == tpl) {
                g.2 += votes;
                g.3.push(v.clone());
            } else {
                groups.push((tpl, point, votes, vec![v.clone()]));
            }
        }
        groups.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.2.cmp(&a.2))
        });

        let mut candidates = Vec::new();
        for g in groups.iter() {
            let mut mirrors = g.3.clone();
            mirrors.sort_by(|a, b| {
                let ta = a["url"].as_str().unwrap_or("").contains("tau-video.xyz");
                let tb = b["url"].as_str().unwrap_or("").contains("tau-video.xyz");
                ta.cmp(&tb).then_with(|| {
                    let va = a["positive_votes"].as_i64().unwrap_or(0);
                    let vb = b["positive_votes"].as_i64().unwrap_or(0);
                    vb.cmp(&va)
                })
            });
            for v in mirrors {
                let u = v["url"].as_str().unwrap_or("").to_string();
                if !u.is_empty() && !candidates.contains(&u) {
                    candidates.push(u);
                }
                if candidates.len() >= 8 {
                    break;
                }
            }
            if candidates.len() >= 8 {
                break;
            }
        }
        Ok(candidates)
    }

    pub fn list_fansubs(
        &self,
        title_id: u64,
        episode: u64,
        season: u64,
    ) -> Result<Vec<FansubInfo>, String> {
        let _ = self.load_translators();
        let key = format!("evp:fansubs:{title_id}:{season}:{episode}");
        let d = self.cache_get(&key, 1800, |http| {
            http.get(format!("{BASE}/secure/episode-videos-points"))
                .header("Accept", "application/json")
                .query(&[
                    ("titleId", &title_id.to_string()),
                    ("episode", &episode.to_string()),
                    ("season", &season.to_string()),
                ])
                .send()
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json()
                .map_err(|e| e.to_string())
        })?;
        let videos = d["videos"].as_array().cloned().unwrap_or_default();
        let points = &d["translatorPoints"];

        let mut groups: std::collections::BTreeMap<
            i64,
            (String, f64, i64, bool, Vec<serde_json::Value>),
        > = std::collections::BTreeMap::new();
        for v in &videos {
            let tpl = v["template"].as_i64().unwrap_or(0);
            let translator_name = self
                .translator_name(tpl)
                .unwrap_or_else(|| clean_fansub_name(v["extra"].as_str().unwrap_or("")));
            let approved = v["approved"].as_bool().unwrap_or(false);
            let point = points[tpl.to_string()].as_f64().unwrap_or(0.0);
            let votes = v["positive_votes"].as_i64().unwrap_or(0);
            let g = groups
                .entry(tpl)
                .or_insert((translator_name, 0.0, 0, true, Vec::new()));
            if point > g.1 {
                g.1 = point;
            }
            g.2 += votes;
            if !approved {
                g.3 = false;
            }
            g.4.push(v.clone());
        }

        let mut out: Vec<FansubInfo> = groups
            .into_iter()
            .map(
                |(tpl, (name, rating, total_votes, approved_only, mut vids))| {
                    vids.sort_by(|a, b| {
                        let aa = a["approved"].as_bool().unwrap_or(false);
                        let ab = b["approved"].as_bool().unwrap_or(false);
                        ab.cmp(&aa)
                            .then_with(|| {
                                let ta = a["url"].as_str().unwrap_or("").contains("tau-video.xyz");
                                let tb = b["url"].as_str().unwrap_or("").contains("tau-video.xyz");
                                tb.cmp(&ta)
                            })
                            .then_with(|| {
                                let va = a["positive_votes"].as_i64().unwrap_or(0);
                                let vb = b["positive_votes"].as_i64().unwrap_or(0);
                                vb.cmp(&va)
                            })
                    });
                    let language = vids
                        .first()
                        .and_then(|v| v["language"].as_str())
                        .unwrap_or("tr")
                        .to_string();
                    let mirrors: Vec<FansubMirror> = vids
                        .iter()
                        .map(|v| {
                            let url = v["url"].as_str().unwrap_or("").to_string();
                            FansubMirror {
                                id: v["id"].as_u64().unwrap_or(0),
                                host: Self::source_host_hint(&url).to_string(),
                                url,
                                quality: v["quality"].as_str().map(|s| s.to_string()),
                                approved: v["approved"].as_bool().unwrap_or(false),
                            }
                        })
                        .collect();
                    let hosts: Vec<String> = mirrors.iter().map(|m| m.host.clone()).collect();
                    FansubInfo {
                        template_id: tpl,
                        name,
                        rating,
                        total_votes,
                        language,
                        approved_only,
                        mirror_count: mirrors.len(),
                        hosts,
                        mirrors,
                    }
                },
            )
            .collect();

        out.sort_by(|a, b| {
            b.approved_only
                .cmp(&a.approved_only)
                .then_with(|| {
                    b.rating
                        .partial_cmp(&a.rating)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| b.total_votes.cmp(&a.total_votes))
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(out)
    }

    pub fn resolve_top(
        &self,
        title_id: u64,
        episode: u64,
        season: u64,
        k: usize,
        preferred_host: Option<&str>,
    ) -> Result<Vec<(String, String)>, String> {
        let candidates = match self.episode_candidates(title_id, episode, season) {
            Ok(c) if !c.is_empty() => c,
            _ => {
                let all = self.resolve_all(title_id, episode, season)?;
                return Ok(all.into_iter().map(|u| (u, String::new())).collect());
            }
        };
        self.resolve_urls_from(candidates, k, preferred_host)
    }

    /// İlk çalışan kaynağı döndürür; diğer mirror'lar arka planda denenir.
    /// Oynatma kritik yolunda tüm mirror'ları/HEAD boyutlarını beklemeyi önler.
    /// Host grupları sırayla denenir: önce tercih edilen/tau-video, sonra
    /// sibnet, en son diğerleri. Böylece ilk dönen ölü dood/uqload kaynağı
    /// 20 sn timeout'a kadar videoyu kilitlemez.
    pub fn resolve_first(
        self: &Arc<Self>,
        urls: &[String],
        preferred_host: Option<&str>,
    ) -> Result<(String, String), String> {
        let mut groups: BTreeMap<u8, Vec<String>> = BTreeMap::new();
        for url in urls.iter().take(8) {
            let host = Self::source_host_hint(url);
            let rank = if preferred_host == Some(host) {
                0
            } else if preferred_host.is_none() && host == "tau-video" {
                0
            } else if host == "tau-video" {
                1
            } else if host == "sibnet.ru" {
                2
            } else {
                3
            };
            groups.entry(rank).or_default().push(url.clone());
        }
        if groups.is_empty() {
            return Err("Bölüm videosu çözülemedi".to_string());
        }

        for (rank, tier) in groups {
            let (tx, rx) = std::sync::mpsc::channel::<(String, String)>();
            for url in tier {
                let client = self.clone();
                let tx = tx.clone();
                std::thread::spawn(move || {
                    if let Ok(mp4) = client.resolve_embed(&url) {
                        let _ = tx.send((mp4, url));
                    }
                });
            }
            drop(tx);
            let wait = if rank <= 1 {
                std::time::Duration::from_secs(4)
            } else {
                std::time::Duration::from_secs(3)
            };
            match rx.recv_timeout(wait) {
                Ok((mp4, embed)) => {
                    eprintln!(
                        "[RESOLVE] ilk kaynak: {} ({})",
                        Self::source_host_hint(&embed),
                        embed
                    );
                    return Ok((mp4, embed));
                }
                Err(_) => {
                    eprintln!("[RESOLVE] host sınıfı {rank} zaman aşımı, sonraki sınıf");
                }
            }
        }
        Err("Bölüm videosu çözülemedi".to_string())
    }

    fn resolve_urls_from(
        &self,
        mut candidates: Vec<String>,
        k: usize,
        preferred_host: Option<&str>,
    ) -> Result<Vec<(String, String)>, String> {
        let t0 = std::time::Instant::now();
        if let Some(pref) = preferred_host.filter(|p| !p.is_empty()) {
            candidates.sort_by_key(|u| {
                if Self::source_host_hint(u) == pref {
                    0u8
                } else {
                    1u8
                }
            });
        }
        let tier: Vec<String> = candidates.into_iter().take(k.max(1)).collect();

        let found: Vec<(u64, String, String)> = std::thread::scope(|scope| {
            let (tx, rx) = std::sync::mpsc::channel();
            for u in &tier {
                let tx = tx.clone();
                let http = self.http.clone();
                let u = u.clone();
                scope.spawn(move || {
                    if let Ok(mp4) = self.resolve_embed(&u) {
                        let size = if mp4.contains("video.sibnet.ru") {
                            0
                        } else {
                            http.head(&mp4)
                                .timeout(3)
                                .send()
                                .ok()
                                .and_then(|r| r.content_length())
                                .unwrap_or(0)
                        };
                        let _ = tx.send((size, mp4, u));
                    }
                });
            }
            drop(tx);
            rx.iter().collect()
        });

        if found.is_empty() {
            return Err("Bölüm videosu çözülemedi".to_string());
        }
        let mut found = found;
        found.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some(pref) = preferred_host.filter(|p| !p.is_empty()) {
            found.sort_by_key(|(_, _, emb)| {
                if Self::source_host_hint(emb) == pref {
                    0u8
                } else {
                    1u8
                }
            });
        }
        eprintln!(
            "[RESOLVE] hızlı kademe: {} aday / {} hazır, {:.2}s{}",
            tier.len(),
            found.len(),
            t0.elapsed().as_secs_f64(),
            preferred_host
                .map(|p| format!(" (tercih: {})", p))
                .unwrap_or_default()
        );
        Ok(found.into_iter().map(|(_, mp4, emb)| (mp4, emb)).collect())
    }

    fn resolve_ranked(
        &self,
        title_id: u64,
        episode: u64,
        season: u64,
    ) -> Result<Vec<(u64, String)>, String> {
        let key = format!("evp:{title_id}:{season}:{episode}");
        let d = self.cache_get(&key, 1800, |http| {
            http.get(format!("{BASE}/secure/episode-videos-points"))
                .header("Accept", "application/json")
                .query(&[
                    ("titleId", &title_id.to_string()),
                    ("episode", &episode.to_string()),
                    ("season", &season.to_string()),
                ])
                .send()
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json()
                .map_err(|e| e.to_string())
        })?;
        let videos = d["videos"].as_array().cloned().unwrap_or_default();
        if videos.is_empty() {
            let (embed_id, vid) = self.find_embed(title_id, episode, season)?;
            let url = self.tau_resolve(&embed_id, &vid)?;
            return Ok(vec![(0, url)]);
        }
        let points = &d["translatorPoints"];

        let mut groups: Vec<(i64, f64, i64, Vec<serde_json::Value>)> = Vec::new();
        for v in &videos {
            let tpl = v["template"].as_i64().unwrap_or(0);
            let point = points[tpl.to_string()].as_f64().unwrap_or(0.0);
            let votes = v["positive_votes"].as_i64().unwrap_or(0);
            if let Some(g) = groups.iter_mut().find(|g| g.0 == tpl) {
                g.2 += votes;
                g.3.push(v.clone());
            } else {
                groups.push((tpl, point, votes, vec![v.clone()]));
            }
        }
        groups.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.2.cmp(&a.2))
        });

        let mut candidates = Vec::new();
        for g in groups.iter() {
            let mut mirrors = g.3.clone();
            mirrors.sort_by(|a, b| {
                let ta = a["url"].as_str().unwrap_or("").contains("tau-video.xyz");
                let tb = b["url"].as_str().unwrap_or("").contains("tau-video.xyz");
                ta.cmp(&tb).then_with(|| {
                    let va = a["positive_votes"].as_i64().unwrap_or(0);
                    let vb = b["positive_votes"].as_i64().unwrap_or(0);
                    vb.cmp(&va)
                })
            });
            for v in mirrors {
                let u = v["url"].as_str().unwrap_or("").to_string();
                if !u.is_empty() && !candidates.contains(&u) {
                    candidates.push(u);
                }
                if candidates.len() >= 8 {
                    break;
                }
            }
            if candidates.len() >= 8 {
                break;
            }
        }

        let found: Vec<(u64, String)> = std::thread::scope(|scope| {
            let (tx, rx) = std::sync::mpsc::channel();
            for u in candidates {
                let tx = tx.clone();
                let http = self.http.clone();
                scope.spawn(move || {
                    if let Ok(mp4) = self.resolve_embed(&u) {
                        let size = if mp4.contains("video.sibnet.ru") {
                            0
                        } else {
                            http.head(&mp4)
                                .send()
                                .ok()
                                .and_then(|r| r.content_length())
                                .unwrap_or(0)
                        };
                        let _ = tx.send((size, mp4));
                    }
                });
            }
            drop(tx);
            rx.iter().collect()
        });

        if found.is_empty() {
            Err("Bölüm videosu çözülemedi".to_string())
        } else {
            Ok(found)
        }
    }

    // NOT: ana ürün aday-akışa geçti; yalnız `probe` kullanır.
    // Ölü-kod kapısından muaf (kaldırma: probe ile birlikte).
    #[allow(dead_code)]
    pub fn resolve(&self, title_id: u64, episode: u64, season: u64) -> Result<String, String> {
        let mut found = self.resolve_ranked(title_id, episode, season)?;
        found.sort_by(|a, b| b.0.cmp(&a.0));
        found
            .into_iter()
            .next()
            .map(|(_, url)| url)
            .ok_or_else(|| "Bölüm videosu çözülemedi".to_string())
    }

    pub fn resolve_all(
        &self,
        title_id: u64,
        episode: u64,
        season: u64,
    ) -> Result<Vec<String>, String> {
        let mut found = self.resolve_ranked(title_id, episode, season)?;
        found.sort_by(|a, b| b.0.cmp(&a.0));
        Ok(found.into_iter().map(|(_, url)| url).collect())
    }

    pub fn resolve_single(&self, embed_url: &str) -> Result<String, String> {
        self.resolve_embed(embed_url)
    }

    /// Çeviri listesi alınamadığında yedek: best-video ucundan tek mp4 çözer.
    /// Bulunamazsa/çözülemezse Err döner (çağıran dürüst hataya çevirir).
    pub fn resolve_best_video(
        &self,
        title_id: u64,
        episode: u64,
        season: u64,
    ) -> Result<String, String> {
        self.resolve_best_video_full(title_id, episode, season)
            .map(|(u, _)| u)
    }

    /// best-video + tau meta (most-sought slug malzemesi). Canlı provada kullanılır.
    pub fn resolve_best_video_full(
        &self,
        title_id: u64,
        episode: u64,
        season: u64,
    ) -> Result<(String, Option<TauVideoMeta>), String> {
        let (embed_id, vid) = self.find_embed(title_id, episode, season)?;
        self.tau_resolve_full(&embed_id, &vid)
    }

    /// Kapak baytı: disk (zstd) → ağ. RAM'de ham bayt tutulmaz;
    /// gösterim için L1 texture önbelleği (covers.rs) yeterlidir.
    pub fn get_bytes(&self, url: &str) -> Option<Vec<u8>> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        let disk_path = self.img_cache_path(url);
        if let Ok(meta) = std::fs::metadata(&disk_path) {
            let disk_ts = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if now.saturating_sub(disk_ts) < IMG_TTL_SECS {
                if let Ok(stored) = std::fs::read(&disk_path) {
                    if let Some(raw) = decode_stored_image(&stored) {
                        // Sıcak ve geçerli dosyayı süpürmeden koru (mtime = LRU).
                        if let Ok(f) = std::fs::File::options().write(true).open(&disk_path) {
                            let _ = f.set_modified(SystemTime::now());
                        }
                        return Some(raw);
                    }
                    // Bozuk/HTML eski cache dosyası kalıcı olmasın.
                    let _ = std::fs::remove_file(&disk_path);
                }
            }
        }

        let t0 = std::time::Instant::now();
        let out = self
            .img_http
            .get(url)
            .timeout(12)
            .send()
            .ok()
            .and_then(|r| r.error_for_status().ok())
            .and_then(|r| r.bytes().ok())
            .filter(|b| looks_like_image(b));
        if std::env::var_os("ANIMECIX_BENCH").is_some() {
            let host = url.split('/').nth(2).unwrap_or(url);
            eprintln!("[bench] img {} -> {:.1?}ms", host, t0.elapsed());
        }
        if let Some(ref data) = out {
            if let Some(parent) = disk_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = write_file_atomic(&disk_path, encode_stored_image(data).as_slice());
        }
        out
    }

    /// İndirilen bayt sonradan çözülemezse (yarım/bozuk dosya) disk cache'ini düşür.
    pub fn invalidate_cached_image(&self, url: &str) {
        let _ = std::fs::remove_file(self.img_cache_path(url));
    }

    pub fn warmup(&self) {
        let _ = self
            .http
            .get(BASE)
            .header("Accept", "application/json")
            .timeout(5)
            .send();
        let _ = self
            .http
            .get("https://image.tmdb.org/t/p/w185/")
            .timeout(5)
            .send();
    }

    pub fn cover_palette(&self, url: &str) -> Option<[(u8, u8, u8); 3]> {
        use gdk_pixbuf::prelude::PixbufLoaderExt;
        use std::collections::HashMap;
        // NOT: crate::covers'a dokunma; bu dosya src/bin/* tarafindan tek basina include ediliyor.
        let sized = tmdb_sized_url(url, &self.current_cover_quality());
        let bytes = self.get_bytes(&sized)?;
        let loader = gdk_pixbuf::PixbufLoader::new();
        loader.write(&bytes).ok()?;
        loader.close().ok()?;
        let small = loader
            .pixbuf()?
            .scale_simple(24, 24, gdk_pixbuf::InterpType::Bilinear)?;
        let px = small.pixel_bytes()?;
        let data: &[u8] = px.as_ref();
        let ch = small.n_channels().max(3) as usize;
        let rs = small.rowstride().max(1) as usize;
        let (w, h) = (
            small.width().max(1) as usize,
            small.height().max(1) as usize,
        );
        // 5 bit/kanal kuantalama ile histogram; saf siyah/beyaz (bant/yazı) hariç.
        let mut hist: HashMap<u32, (u64, u64, u64, u64)> = HashMap::new();
        for y in 0..h {
            for x in 0..w {
                let o = y * rs + x * ch;
                if o + 2 >= data.len() {
                    continue;
                }
                let (r, g, b) = (data[o], data[o + 1], data[o + 2]);
                if (r < 14 && g < 14 && b < 14) || (r > 242 && g > 242 && b > 242) {
                    continue;
                }
                let key = ((r as u32 >> 3) << 10) | ((g as u32 >> 3) << 5) | (b as u32 >> 3);
                let e = hist.entry(key).or_insert((0, 0, 0, 0));
                e.0 += 1;
                e.1 += r as u64;
                e.2 += g as u64;
                e.3 += b as u64;
            }
        }
        if hist.is_empty() {
            return None;
        }
        let mut bins: Vec<(u64, u8, u8, u8)> = hist
            .values()
            .map(|&(n, r, g, b)| (n, (r / n) as u8, (g / n) as u8, (b / n) as u8))
            .collect();
        bins.sort_by(|a, b| b.0.cmp(&a.0));
        // Birbirinden yeterince uzak 3 baskın renk seç.
        let dist2 = |a: (u8, u8, u8), b: (u8, u8, u8)| {
            let (dr, dg, db) = (
                a.0 as i32 - b.0 as i32,
                a.1 as i32 - b.1 as i32,
                a.2 as i32 - b.2 as i32,
            );
            dr * dr + dg * dg + db * db
        };
        let mut picks: Vec<(u8, u8, u8)> = Vec::with_capacity(3);
        for &(_, r, g, b) in &bins {
            if picks.iter().all(|&p| dist2(p, (r, g, b)) >= 90 * 90) {
                picks.push((r, g, b));
            }
            if picks.len() == 3 {
                break;
            }
        }
        // Yeterli çeşitlilik yoksa son rengin koyusuyla tamamla.
        while picks.len() < 3 {
            let (r, g, b) = *picks.last().unwrap_or(&(122, 162, 247));
            picks.push((
                (r as u16 * 45 / 100) as u8,
                (g as u16 * 45 / 100) as u8,
                (b as u16 * 45 / 100) as u8,
            ));
        }
        Some([picks[0], picks[1], picks[2]])
    }

    pub fn state_path() -> PathBuf {
        let mut p = if let Ok(d) = std::env::var("ANIMECIX_STATE_DIR") {
            PathBuf::from(d)
        } else {
            dirs_cache_or_home()
        };
        p.push("state.json");
        p
    }

    pub fn load_state(&self) -> State {
        let p = Self::state_path();
        let mut st = std::fs::read_to_string(&p)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .map(|v| Self::migrate_state(&v))
            .unwrap_or_default();
        let mut changed = false;
        let mut known: HashMap<u64, Title> = HashMap::new();
        {
            let titles = st
                .marathon
                .iter()
                .map(|m| &m.title)
                .chain(st.saved.iter())
                .chain(st.history.iter().map(|h| &h.title));
            for t in titles {
                if t.id == 0 {
                    continue;
                }
                match known.get_mut(&t.id) {
                    Some(cur) => {
                        // known yalnız hidrasyon ipucu; kalıcı değişiklik
                        // aşağıdaki asıl kayıtlarda işaretlenir.
                        let _ = Self::merge_title_from_source(cur, t);
                    }
                    None => {
                        known.insert(t.id, t.clone());
                    }
                }
            }
        }
        for m in &mut st.marathon {
            if let Some(src) = known.get(&m.title.id) {
                if Self::merge_title_from_source(&mut m.title, src) {
                    changed = true;
                }
            }
            if self.hydrate_title(&mut m.title) {
                changed = true;
            }
        }
        for s in &mut st.saved {
            if let Some(src) = known.get(&s.id) {
                if Self::merge_title_from_source(s, src) {
                    changed = true;
                }
            }
            if self.hydrate_title(s) {
                changed = true;
            }
        }
        for h in &mut st.history {
            if let Some(src) = known.get(&h.title.id) {
                if Self::merge_title_from_source(&mut h.title, src) {
                    changed = true;
                }
            }
            if self.hydrate_title(&mut h.title) {
                changed = true;
            }
        }
        if changed {
            self.save_state(&st);
        }
        st
    }

    fn val_to_title(v: &serde_json::Value) -> Option<Title> {
        match v {
            serde_json::Value::Object(_) => {
                let id = v
                    .get("id")
                    .and_then(|x| x.as_u64())
                    .or_else(|| v.get("title_id").and_then(|x| x.as_u64()))
                    .unwrap_or(0);
                let name = v
                    .get("name")
                    .and_then(|x| x.as_str())
                    .or_else(|| v.get("title").and_then(|x| x.as_str()))
                    .unwrap_or("")
                    .to_string();
                let title_type = v
                    .get("title_type")
                    .and_then(|x| x.as_str())
                    .or_else(|| v.get("type").and_then(|x| x.as_str()))
                    .map(|s| s.to_string());
                let poster = v
                    .get("poster")
                    .and_then(|x| x.as_str())
                    .or_else(|| v.get("image").and_then(|x| x.as_str()))
                    .or_else(|| v.get("poster_url").and_then(|x| x.as_str()))
                    .map(|s| s.to_string());
                let year = v.get("year").and_then(|x| x.as_i64());
                let season_count = v
                    .get("season_count")
                    .and_then(|x| x.as_i64())
                    .or_else(|| v.get("seasons").and_then(|x| x.as_i64()));
                let description = v
                    .get("description")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string());
                Some(Title {
                    id,
                    name,
                    year,
                    title_type,
                    poster,
                    description,
                    season_count,
                    ..Default::default()
                })
            }
            serde_json::Value::Number(n) => Some(Title {
                id: n.as_u64().unwrap_or(0),
                ..Default::default()
            }),
            serde_json::Value::String(s) => Some(Title {
                name: s.clone(),
                ..Default::default()
            }),
            _ => None,
        }
    }

    fn migrate_state(v: &serde_json::Value) -> State {
        let obj = match v.as_object() {
            Some(o) => o,
            None => return State::default(),
        };
        let mut st = State::default();
        if let Some(c) = obj.get("current") {
            if let Ok(w) = serde_json::from_value::<Watched>(c.clone()) {
                st.current = Some(w);
            }
        }
        if let Some(w) = obj.get("watched") {
            if let Ok(m) = serde_json::from_value::<HashMap<String, Vec<Watched>>>(w.clone()) {
                st.watched = m;
            }
        }
        if let Some(s) = obj.get("saved") {
            if let Some(arr) = s.as_array() {
                for it in arr {
                    if let Some(t) = Self::val_to_title(it) {
                        st.saved.push(t);
                    }
                }
            }
        }
        if let Some(h) = obj.get("history") {
            if let Some(arr) = h.as_array() {
                for it in arr {
                    let title = it.get("title").and_then(Self::val_to_title);
                    let episode = it
                        .get("episode")
                        .and_then(|x| serde_json::from_value::<Episode>(x.clone()).ok());
                    let ts = it.get("ts").and_then(|x| x.as_u64()).unwrap_or(0);
                    if let (Some(title), Some(episode)) = (title, episode) {
                        st.history.push(HistoryEntry { title, episode, ts });
                    }
                }
            }
        }
        if let Some(m) = obj.get("marathon") {
            if let Some(arr) = m.as_array() {
                for it in arr {
                    let title = it.get("title").and_then(Self::val_to_title);
                    let completed = it
                        .get("completed")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false);
                    let added_at = it.get("added_at").and_then(|x| x.as_u64()).unwrap_or(0);
                    if let Some(title) = title {
                        st.marathon.push(MarathonItem {
                            title,
                            completed,
                            added_at,
                        });
                    }
                }
            }
        }
        st.welcome_seen = obj
            .get("welcome_seen")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        if let Some(m) = obj.get("preferred_source") {
            if let Some(o) = m.as_object() {
                for (k, v) in o {
                    if let Some(s) = v.as_str() {
                        st.preferred_source.insert(k.clone(), s.to_string());
                    }
                }
            }
        }
        if let Some(p) = obj.get("progress") {
            if let Ok(m) = serde_json::from_value::<HashMap<String, (f64, f64)>>(p.clone()) {
                st.progress = m;
            }
        }
        st.quick_search_tip_seen = obj
            .get("quick_search_tip_seen")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        st.search_tip_seen = obj
            .get("search_tip_seen")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        st.right_click_tip_seen = obj
            .get("right_click_tip_seen")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        st.tools_tip_seen = obj
            .get("tools_tip_seen")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        st.player_drawer_tip_seen = obj
            .get("player_drawer_tip_seen")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        st
    }

    fn title_incomplete(t: &Title) -> bool {
        t.name.trim().is_empty()
            || t.poster.as_deref().is_none_or(|p| p.trim().is_empty())
            || t.title_type.is_none()
            || t.year.is_none()
            || t.season_count.is_none()
    }

    /// Kaynak başlıktan eksik alanları doldurur; indirme klasörü adının
    /// sanitize edilmiş hali (`K-On__`) gerçek adla (`K-On!!`) değiştirilir.
    fn merge_title_from_source(t: &mut Title, src: &Title) -> bool {
        let mut merged = merge_missing_title(t, src);
        let current = t.name.trim();
        let src_name = src.name.trim();
        if !src_name.is_empty() && merged.name == t.name {
            if current.is_empty()
                || (crate::download::sanitize_filename(src_name) == current && src_name != current)
            {
                merged.name = src.name.clone();
            }
        }
        if merged != *t {
            *t = merged;
            true
        } else {
            false
        }
    }

    pub(crate) fn hydrate_title(&self, t: &mut Title) -> bool {
        if !Self::title_incomplete(t) {
            return false;
        }
        let mut changed = false;
        if let Some(src) = self.cached_title_by_id(t.id) {
            changed |= Self::merge_title_from_source(t, &src);
        }
        if Self::title_incomplete(t) && t.id != 0 {
            if let Some(results) = self.search_cached(&t.id.to_string()) {
                if let Some(src) = results.into_iter().find(|x| x.id == t.id) {
                    changed |= Self::merge_title_from_source(t, &src);
                }
            }
        }
        // Eski davranış: adı tamamen boş kayıtlar için ağ araması.
        if Self::title_incomplete(t) && t.name.trim().is_empty() && t.id != 0 {
            if let Ok(results) = self.search(&t.id.to_string()) {
                if let Some(src) = results.into_iter().find(|x| x.id == t.id) {
                    changed |= Self::merge_title_from_source(t, &src);
                }
            }
        }
        changed
    }

    fn cached_title_by_id(&self, id: u64) -> Option<Title> {
        let value = {
            let mem = self.cache.lock().unwrap();
            if let Some((_, v)) = mem.get("lists") {
                Some(v.clone())
            } else {
                self.disk_api_load("lists").map(|(_, v)| v)
            }
        }?;
        let mut found = None;
        if let Some(lists) = value.get("lists").and_then(|l| l.as_array()) {
            for lst in lists {
                if let Some(items) = lst.get("items").and_then(|i| i.as_array()) {
                    for it in items {
                        let tid = it
                            .get("id")
                            .and_then(|x| x.as_u64())
                            .or_else(|| it.get("title_id").and_then(|x| x.as_u64()));
                        if tid == Some(id) {
                            found = Some(Title {
                                id,
                                name: it
                                    .get("name")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                year: it.get("year").and_then(|x| x.as_i64()),
                                title_type: it
                                    .get("title_type")
                                    .and_then(|x| x.as_str())
                                    .map(|s| s.to_string()),
                                poster: it
                                    .get("poster")
                                    .and_then(|x| x.as_str())
                                    .map(|s| s.to_string()),
                                description: it
                                    .get("description")
                                    .and_then(|x| x.as_str())
                                    .map(|s| s.to_string()),
                                season_count: it.get("season_count").and_then(|x| x.as_i64()),
                                ..Default::default()
                            });
                            break;
                        }
                    }
                }
                if found.is_some() {
                    break;
                }
            }
        }
        found
    }

    pub fn save_watched(&self, w: &Watched, name: &str) {
        let mut st = self.load_state();
        let mut entry = w.clone();
        if entry.watched_at == 0 {
            entry.watched_at = now_secs();
        }
        if !name.is_empty() {
            entry.title_name = Some(name.to_string());
        }
        st.current = Some(entry.clone());
        let key = w.title_id.to_string();
        let list = st.watched.entry(key).or_default();
        if let Some(existing) = list
            .iter_mut()
            .find(|x| x.episode == w.episode && x.season == w.season)
        {
            if existing.watched_at == 0 {
                existing.watched_at = entry.watched_at;
            }
            if existing.title_name.is_none() {
                existing.title_name = entry.title_name.clone();
            }
            if existing.title_type.is_none() {
                existing.title_type = entry.title_type.clone();
            }
        } else {
            list.push(entry);
        }
        st.watched
            .get_mut(&w.title_id.to_string())
            .unwrap()
            .sort_by_key(|x| x.season * 10000 + x.episode);
        let p = Self::state_path();
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let _ = std::fs::write(&p, serde_json::to_string_pretty(&st).unwrap_or_default());
    }

    pub fn is_watched(&self, title_id: u64, season: u64, episode: u64) -> bool {
        let st = self.load_state();
        st.watched
            .get(&title_id.to_string())
            .map(|l| l.iter().any(|x| x.episode == episode && x.season == season))
            .unwrap_or(false)
    }

    pub fn set_current(&self, w: &Watched) {
        let mut st = self.load_state();
        st.current = Some(w.clone());
        self.save_state(&st);
    }

    pub fn played_enough(pos: f64, dur: f64) -> bool {
        dur > 0.0 && (pos / dur) >= 0.9
    }

    pub fn remove_watched(&self, title_id: u64, season: u64, episode: u64) {
        let mut st = self.load_state();
        let key = title_id.to_string();
        if let Some(list) = st.watched.get_mut(&key) {
            list.retain(|x| !(x.episode == episode && x.season == season));
        }
        self.save_state(&st);
    }

    /// Tek bölümün izlendi kaydını + ilerlemesini atomik siler.
    pub fn clear_episode(&self, title_id: u64, season: u64, episode: u64) {
        let mut st = self.load_state();
        let key = title_id.to_string();
        if let Some(list) = st.watched.get_mut(&key) {
            list.retain(|x| !(x.episode == episode && x.season == season));
        }
        st.progress
            .remove(&format!("{title_id}:{season}:{episode}"));
        self.save_state(&st);
    }

    pub fn save_state(&self, st: &State) {
        let p = Self::state_path();
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let _ = crate::follow_store::write_json_atomic(&p, st);
    }

    pub fn is_saved(&self, id: u64) -> bool {
        self.load_state().saved.iter().any(|t| t.id == id)
    }

    pub fn toggle_saved(&self, t: &Title) -> bool {
        let mut st = self.load_state();
        if let Some(pos) = st.saved.iter().position(|x| x.id == t.id) {
            st.saved.remove(pos);
            self.save_state(&st);
            false
        } else {
            st.saved.insert(0, t.clone());
            self.save_state(&st);
            true
        }
    }

    pub fn get_marathon(&self) -> Vec<MarathonItem> {
        self.load_state().marathon
    }

    pub fn is_in_marathon(&self, id: u64) -> bool {
        self.load_state().marathon.iter().any(|m| m.title.id == id)
    }

    pub fn toggle_marathon(&self, t: &Title) -> bool {
        let mut st = self.load_state();
        if let Some(pos) = st.marathon.iter().position(|m| m.title.id == t.id) {
            st.marathon.remove(pos);
            self.save_state(&st);
            false
        } else {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            st.marathon.push(MarathonItem {
                title: t.clone(),
                completed: false,
                added_at: now,
            });
            self.save_state(&st);
            true
        }
    }

    pub fn set_marathon_completed(&self, id: u64, done: bool) {
        let mut st = self.load_state();
        if let Some(item) = st.marathon.iter_mut().find(|m| m.title.id == id) {
            item.completed = done;
        }
        self.save_state(&st);
    }

    #[allow(dead_code)] // Test/API yüzeyi; mark_title_watched isimli varyantı kullanıyor.
    pub fn apply_watched_list(&self, tid: u64, eps: &[Episode]) {
        self.apply_watched_list_named(tid, "", None, eps);
    }

    fn apply_watched_list_named(
        &self,
        tid: u64,
        name: &str,
        title_type: Option<&str>,
        eps: &[Episode],
    ) {
        let mut st = self.load_state();
        let list = st.watched.entry(tid.to_string()).or_default();
        let watched_at = now_secs();
        for e in eps {
            if let Some(existing) = list
                .iter_mut()
                .find(|x| x.episode == e.episode && x.season == e.season)
            {
                if existing.title_name.is_none() && !name.is_empty() {
                    existing.title_name = Some(name.to_string());
                }
                if existing.title_type.is_none() {
                    existing.title_type = title_type.map(str::to_string);
                }
                continue;
            }
            list.push(Watched {
                title_id: tid,
                episode: e.episode,
                season: e.season,
                title_name: if name.is_empty() {
                    None
                } else {
                    Some(name.to_string())
                },
                title_type: title_type.map(str::to_string),
                watched_at,
                ..Default::default()
            });
        }
        list.sort_by_key(|x| x.season * 10000 + x.episode);
        self.save_state(&st);
    }

    pub fn mark_title_watched(&self, t: &Title) -> Result<usize, String> {
        let eps = self.episodes(t)?;
        if eps.is_empty() {
            return Err("bölüm listesi alınamadı".into());
        }
        self.apply_watched_list_named(t.id, &t.name, t.title_type.as_deref(), &eps);
        Ok(eps.len())
    }

    pub fn mark_title_unwatched(&self, tid: u64) {
        let mut st = self.load_state();
        st.watched.remove(&tid.to_string());
        let prefix = format!("{tid}:");
        st.progress.retain(|k, _| !k.starts_with(&prefix));
        self.save_state(&st);
    }

    pub fn remove_from_marathon(&self, id: u64) {
        let mut st = self.load_state();
        st.marathon.retain(|m| m.title.id != id);
        self.save_state(&st);
    }

    pub fn clear_marathon(&self) {
        let mut st = self.load_state();
        st.marathon.clear();
        self.save_state(&st);
    }

    pub fn reorder_marathon(&self, id: u64, new_index: usize) {
        let mut st = self.load_state();
        if let Some(pos) = st.marathon.iter().position(|m| m.title.id == id) {
            if pos == new_index {
                return;
            }
            let item = st.marathon.remove(pos);
            let idx = new_index.min(st.marathon.len());
            st.marathon.insert(idx, item);
            self.save_state(&st);
        }
    }

    pub fn episode_count(&self, t: &Title) -> Option<u64> {
        self.episodes(t).ok().map(|e| e.len() as u64)
    }

    pub fn watched_episode_count(&self, tid: u64) -> u64 {
        let st = self.load_state();
        let mut seen: HashSet<(u64, u64)> = HashSet::new();
        if let Some(list) = st.watched.get(&tid.to_string()) {
            for w in list {
                seen.insert((w.season, w.episode));
            }
        }
        let prefix = format!("{tid}:");
        for (key, (pos, dur)) in &st.progress {
            if !Self::played_enough(*pos, *dur) {
                continue;
            }
            if let Some(rest) = key.strip_prefix(&prefix) {
                let mut it = rest.split(':');
                if let (Some(s), Some(e)) = (it.next(), it.next()) {
                    if let (Ok(s), Ok(e)) = (s.parse::<u64>(), e.parse::<u64>()) {
                        seen.insert((s, e));
                    }
                }
            }
        }
        seen.len() as u64
    }

    pub fn title_progress_frac(&self, t: &Title) -> f64 {
        if t.is_movie() {
            if self.is_watched(t.id, 1, 1) {
                return 1.0;
            }
            if let Some((pos, dur)) = self.get_progress(t.id, 1, 1) {
                if dur > 0.0 {
                    return (pos / dur).clamp(0.0, 1.0);
                }
            }
            return 0.0;
        }
        let total = self.episode_count(t).unwrap_or(0);
        if total == 0 {
            return 0.0;
        }
        let watched = self.watched_episode_count(t.id);
        (watched as f64 / total as f64).clamp(0.0, 1.0)
    }

    pub fn clear_history(&self) {
        let mut st = self.load_state();
        st.history.clear();
        self.save_state(&st);
    }

    pub fn remove_history_items(&self, title_ids: &[u64]) {
        let mut st = self.load_state();
        st.history.retain(|h| !title_ids.contains(&h.title.id));
        self.save_state(&st);
    }

    pub fn add_history(&self, t: &Title, e: &Episode) {
        let mut st = self.load_state();
        let existing = st
            .history
            .iter()
            .find(|h| h.title.id == t.id)
            .map(|h| h.title.clone())
            .or_else(|| st.saved.iter().find(|x| x.id == t.id).cloned())
            .or_else(|| {
                st.marathon
                    .iter()
                    .find(|m| m.title.id == t.id)
                    .map(|m| m.title.clone())
            });
        let mut title = t.clone();
        if let Some(old) = existing {
            let incoming_weak = title.name.trim().is_empty()
                || title.poster.as_deref().is_none_or(|p| p.trim().is_empty())
                || title.title_type.is_none();
            title = if incoming_weak {
                merge_missing_title(&old, &title)
            } else {
                merge_missing_title(&title, &old)
            };
        }
        let _ = self.hydrate_title(&mut title);
        st.history.retain(|h| h.title.id != title.id);
        st.history.insert(
            0,
            HistoryEntry {
                title,
                episode: e.clone(),
                ts: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
            },
        );
        if st.history.len() > 200 {
            st.history.truncate(200);
        }
        self.save_state(&st);
    }

    pub fn settings_path() -> PathBuf {
        let mut p = dirs_cache_or_home();
        p.push(".local/share/animecix/settings.json");
        p
    }

    pub fn source_host_hint(url: &str) -> &'static str {
        if url.contains("tau-video") {
            "tau-video"
        } else if url.contains("sibnet.ru") {
            "sibnet.ru"
        } else if url.contains("streamtape") {
            "streamtape"
        } else if url.contains("vudeo") {
            "vudeo"
        } else if url.contains("streamsb") || url.contains("sbplay") {
            "streamsb"
        } else if url.contains("dood") {
            "dood"
        } else if url.contains("ok.ru") || url.contains("odnoklassniki") {
            "ok.ru"
        } else if url.contains("drive.google") {
            "gdrive"
        } else {
            ""
        }
    }

    pub fn get_preferred_host(&self, title_id: u64) -> Option<String> {
        let st = self.load_state();
        st.preferred_source.get(&title_id.to_string()).cloned()
    }

    pub fn set_preferred_host(&self, title_id: u64, host_hint: &str) {
        if host_hint.is_empty() {
            return;
        }
        let mut st = self.load_state();
        st.preferred_source
            .insert(title_id.to_string(), host_hint.to_string());
        self.save_state(&st);
        eprintln!(
            "[PREF] tid={} tercih edilen kaynak kaydedildi: {}",
            title_id, host_hint
        );
    }

    pub fn load_settings(&self) -> Settings {
        let p = Self::settings_path();
        let mut s: Settings = std::fs::read_to_string(&p)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self::normalize_settings(&mut s);
        s
    }

    /// Ayar aralığı bekçisi: ölçek 100-125'e kelepçelenir (eski %150
    /// kayıtları tavana çekilir), haber fontu bilinen değere düşer.
    pub fn normalize_settings(s: &mut Settings) {
        s.ui_scale = s.ui_scale.clamp(1.0, 1.25);
        if !matches!(s.news_font_size.as_str(), "small" | "normal" | "large") {
            s.news_font_size = default_news_font();
        }
        if !matches!(s.calendar_watch_interval, 15 | 30 | 60) {
            s.calendar_watch_interval = default_calendar_watch_interval();
        }
        if !matches!(s.hwdec.as_str(), "off" | "auto") {
            s.hwdec = default_hwdec();
        }
    }

    pub fn save_settings(&self, s: &Settings) {
        let p = Self::settings_path();
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let _ = crate::follow_store::write_json_atomic(&p, s);
        self.remember_cover_quality(&s.cover_quality);
    }

    fn remember_cover_quality(&self, q: &str) {
        let q = COVER_QUALITIES
            .iter()
            .find(|(id, _)| *id == q)
            .map(|(id, _)| id.to_string())
            .unwrap_or_else(|| DEFAULT_COVER_QUALITY.to_string());
        if let Ok(mut g) = self.cover_quality_mem.lock() {
            *g = q;
        }
    }

    /// Kapak indiricilerin o anki kalite ayarı (hot-path; disk okumaz).
    pub fn current_cover_quality(&self) -> String {
        self.cover_quality_mem
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| DEFAULT_COVER_QUALITY.to_string())
    }

    /// Kapak wipe'ı ister: bayrak dosyası yazar, silme işini yeni proses
    /// açılışta yapar (havadaki indirmelerle yarışmaz).
    pub fn request_covers_wipe(&self) {
        let _ = std::fs::write(self.cache_dir.join(WIPE_FLAG_FILE), "");
    }

    pub fn wipe_all_data(&self) -> Result<(), String> {
        if let Ok(mut c) = self.cache.lock() {
            c.clear();
        }

        // Takipçiyi veri silinmeden önce durdur; aksi halde daemon.json
        // silindiği için stop isteği kaybolur.
        crate::follow_store::stop_daemon_and_wait(std::time::Duration::from_secs(6));

        let paths = crate::data_management::DataPaths::system();
        crate::data_management::reset_live_data(&paths)?;
        let default = Settings::default();
        self.remember_cover_quality(&default.cover_quality);

        if let Ok(entries) = std::fs::read_dir("/tmp") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if name.to_string_lossy().starts_with("animecix-") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }

        crate::follow_store::remove_autostart();
        Ok(())
    }

    pub fn set_welcome_seen(&self, seen: bool) {
        let mut st = self.load_state();
        st.welcome_seen = seen;
        self.save_state(&st);
    }

    pub fn is_quick_search_tip_seen(&self) -> bool {
        self.load_state().quick_search_tip_seen
    }

    pub fn set_quick_search_tip_seen(&self, seen: bool) {
        let mut st = self.load_state();
        st.quick_search_tip_seen = seen;
        self.save_state(&st);
    }

    pub fn is_right_click_tip_seen(&self) -> bool {
        self.load_state().right_click_tip_seen
    }

    pub fn set_right_click_tip_seen(&self, seen: bool) {
        let mut st = self.load_state();
        st.right_click_tip_seen = seen;
        self.save_state(&st);
    }

    pub fn is_player_drawer_tip_seen(&self) -> bool {
        self.load_state().player_drawer_tip_seen
    }

    pub fn set_player_drawer_tip_seen(&self, seen: bool) {
        let mut st = self.load_state();
        st.player_drawer_tip_seen = seen;
        self.save_state(&st);
    }

    /// Oynatma sonrası geçici bellek önbelleklerini bırakır.
    pub(crate) fn trim_transient_caches(&self) {
        if let Ok(mut c) = self.cache.lock() {
            c.clear();
        }
        if let Ok(mut s) = self.skip_plans.lock() {
            s.clear();
        }
    }

    pub fn save_progress(&self, tid: u64, season: u64, episode: u64, pos: f64, dur: f64) {
        let key = format!("{tid}:{season}:{episode}");
        let mut st = self.load_state();
        st.progress.insert(key, (pos, dur));
        self.save_state(&st);
    }

    pub fn get_progress(&self, tid: u64, season: u64, episode: u64) -> Option<(f64, f64)> {
        let key = format!("{tid}:{season}:{episode}");
        self.load_state().progress.get(&key).copied()
    }
}

fn dirs_cache_or_home() -> PathBuf {
    std::env::var("HOME").map(PathBuf::from).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    static STATE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn clip_feed_parses_shared_clip_items() {
        let v = serde_json::json!({
            "updated_at": "2026-12-11T20:48:04.908Z",
            "items": [{
                "id": "G9i277ONCWRt",
                "clip_key": "key",
                "video_url": "https://example.test/clip.mp4",
                "still_url": "https://example.test/clip.webp",
                "caption": null,
                "spoiler": true,
                "start": 1141,
                "end": 1167,
                "duration": 26,
                "season": 1,
                "episode": 21,
                "likes": 0,
                "views": 26,
                "score": 65.17,
                "created_at": "2026-12-11T20:23:14.193Z",
                "title": {"id": 133, "name": "Darling in the FranXX", "poster": "p", "backdrop": "b"},
                "user": {"id": 885054, "name": "forget me not", "avatar": "a"}
            }]
        });
        let feed: ClipFeed = serde_json::from_value(v).unwrap();
        assert_eq!(feed.items.len(), 1);
        let clip = &feed.items[0];
        assert_eq!(clip.id, "G9i277ONCWRt");
        assert_eq!(clip.title.name, "Darling in the FranXX");
        assert_eq!(clip.user.name, "forget me not");
        assert!(clip.spoiler);
        assert_eq!(clip.start, 1141.0);
        assert_eq!(clip.end, 1167.0);
        assert_eq!(clip.views, 26);
    }

    #[test]
    fn clip_feed_parses_fractional_episode() {
        let v = serde_json::json!({
            "items": [{
                "id": "half",
                "video_url": "https://example.test/half.mp4",
                "episode": 4.5,
                "season": 1
            }]
        });
        let feed: ClipFeed = serde_json::from_value(v).unwrap();
        assert_eq!(feed.items.len(), 1);
        assert_eq!(feed.items[0].episode, 4.5);
    }

    fn use_isolated_state() {
        use std::sync::Once;
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let dir = std::env::temp_dir().join(format!("animecix-test-{}", std::process::id()));
            let _ = std::fs::create_dir_all(&dir);
            std::env::set_var("ANIMECIX_STATE_DIR", &dir);
        });
    }

    fn sample(tt: &str, year: Option<i64>, seasons: Option<i64>) -> Title {
        Title {
            id: 1,
            name: "X".into(),
            year,
            title_type: Some(tt.into()),
            poster: None,
            description: None,
            season_count: seasons,
            ..Default::default()
        }
    }

    #[test]
    fn episode_name_prefers_description_when_name_is_generic() {
        assert_eq!(
            episode_display_name("1. Bölüm", "Yalnız Yuvarlanan Bocchi", 1),
            "Yalnız Yuvarlanan Bocchi"
        );
        assert_eq!(
            episode_display_name("Episode 2", "Gerçek Ad", 2),
            "Gerçek Ad"
        );
    }

    #[test]
    fn season_prefixed_generic_name_uses_description() {
        assert_eq!(
            episode_display_name(
                "2. Sezon 1. Bölüm",
                "Bekleyen, Bekleyen Demektir, Kesin Değildir",
                1
            ),
            "Bekleyen, Bekleyen Demektir, Kesin Değildir"
        );
        assert_eq!(
            episode_display_name("Sezon 2 Bölüm 3", "Gerçek Ad", 3),
            "Gerçek Ad"
        );
        assert_eq!(episode_display_name("S02E04", "Gerçek Ad", 4), "Gerçek Ad");
        assert_eq!(episode_display_name("2x04", "Gerçek Ad", 4), "Gerçek Ad");
    }

    #[test]
    fn season_prefixed_generic_check_keeps_real_titles() {
        assert_eq!(
            episode_display_name("2. Sezon 1. Bölüm: Yeni Başlangıç", "özet", 1),
            "2. Sezon 1. Bölüm: Yeni Başlangıç"
        );
        assert_eq!(
            episode_display_name("Sezon Finali", "özet", 12),
            "Sezon Finali"
        );
    }

    #[test]
    fn episode_name_keeps_real_name() {
        assert_eq!(
            episode_display_name("Yalnız Yuvarlanan Bocchi", "özet", 1),
            "Yalnız Yuvarlanan Bocchi"
        );
    }

    #[test]
    fn episode_name_falls_back_to_number() {
        assert_eq!(episode_display_name("", "", 3), "Bölüm 3");
        assert_eq!(episode_display_name("Bölüm 4", "", 4), "Bölüm 4");
    }

    #[test]
    fn episode_name_decodes_html_entities() {
        assert_eq!(episode_display_name("A &amp; B", "", 1), "A & B");
        assert_eq!(decode_html_entities("&#39;"), "'");
        assert_eq!(decode_html_entities("&#x27;"), "'");
        assert_eq!(decode_html_entities("&#38;amp;"), "&amp;");
        assert_eq!(decode_html_entities("&amp;lt;"), "&lt;");
    }

    #[test]
    fn episode_name_decodes_then_trims() {
        assert_eq!(episode_display_name("&#32;", "", 2), "Bölüm 2");
        assert_eq!(episode_display_name("&#32;Ad ", "", 2), "Ad");
    }

    #[test]
    fn dedup_prefers_real_episode_name() {
        let eps = vec![
            Episode {
                season: 1,
                episode: 1,
                name: "1. Bölüm".into(),
            },
            Episode {
                season: 1,
                episode: 1,
                name: "Gerçek Ad".into(),
            },
        ];
        let out = dedup_episodes(eps);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].name, "Gerçek Ad");
    }

    #[test]
    fn season_merge_distinguishes_errors_from_empty() {
        let all_failed: Vec<Result<Vec<Episode>, String>> =
            vec![Err("ağ yok".into()), Err("ikinci hata".into())];
        let (eps, ok, first_err) = merge_season_results(all_failed);
        assert!(eps.is_empty());
        assert_eq!(ok, 0);
        assert_eq!(first_err.as_deref(), Some("ağ yok"));

        let ok_but_empty: Vec<Result<Vec<Episode>, String>> = vec![Ok(Vec::new())];
        let (eps, ok, first_err) = merge_season_results(ok_but_empty);
        assert!(eps.is_empty());
        assert_eq!(ok, 1);
        assert!(first_err.is_none());
    }

    #[test]
    fn season_merge_dedups_and_keeps_first_error() {
        let results: Vec<Result<Vec<Episode>, String>> = vec![
            Ok(vec![Episode {
                season: 1,
                episode: 1,
                name: "1. Bölüm".into(),
            }]),
            Ok(vec![Episode {
                season: 1,
                episode: 1,
                name: "Gerçek Ad".into(),
            }]),
            Err("kısmi hata".into()),
        ];
        let (eps, ok, first_err) = merge_season_results(results);
        assert_eq!(ok, 2);
        assert_eq!(first_err.as_deref(), Some("kısmi hata"));
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].name, "Gerçek Ad");
    }

    #[test]
    fn merge_missing_title_fills_only_gaps() {
        let mut base = sample("anime", Some(2020), Some(0));
        base.name = "X".into();
        base.poster = Some("base-poster".into());
        base.genres = Some(Vec::new());
        let mut extra = sample("anime", Some(2021), Some(3));
        extra.name = "Y".into();
        extra.poster = Some("extra-poster".into());
        extra.genres = Some(vec!["Dram".into()]);
        extra.runtime = Some(24);
        extra.release_date = Some("2020-01-01".into());

        let out = merge_missing_title(&base, &extra);
        assert_eq!(out.name, "X");
        assert_eq!(out.poster.as_deref(), Some("base-poster"));
        assert_eq!(out.year, Some(2020));
        assert_eq!(out.season_count, Some(3));
        assert_eq!(out.genres, Some(vec!["Dram".to_string()]));
        assert_eq!(out.runtime, Some(24));
        assert_eq!(out.release_date.as_deref(), Some("2020-01-01"));

        // Eski kayıttaki daha küçük sezon sayısı daha fazlasını ezmesin.
        base.season_count = Some(2);
        let out = merge_missing_title(&base, &extra);
        assert_eq!(out.season_count, Some(3));
    }

    #[test]
    fn warmup_is_safe_offline() {
        let c = Client::new();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            c.warmup();
        }));
        assert!(r.is_ok(), "warmup panic etmemeli");
    }

    #[test]
    fn cache_get_caches_and_reuses() {
        let c = Client::new();
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let key = format!("test:cache_reuse:{}:{}", std::process::id(), n);
        let v1 = c
            .cache_get(&key, 60, |_h| Ok(serde_json::json!({"n": n})))
            .unwrap();
        let v2 = c
            .cache_get(&key, 60, |_h| {
                panic!("loader tekrar çağrılmamalı (cache miss)")
            })
            .unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn cache_get_single_flight_avoids_duplicate_load() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Barrier;

        let c = std::sync::Arc::new(Client::new());
        let key = format!(
            "test:singleflight:{}:{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let calls = Arc::new(AtomicUsize::new(0));
        let start = Arc::new(Barrier::new(2));
        std::thread::scope(|scope| {
            for _ in 0..2 {
                let c = c.clone();
                let key = key.clone();
                let calls = calls.clone();
                let start = start.clone();
                scope.spawn(move || {
                    start.wait();
                    let v = c
                        .cache_get(&key, 60, |_| {
                            calls.fetch_add(1, Ordering::SeqCst);
                            std::thread::sleep(std::time::Duration::from_millis(150));
                            Ok(serde_json::json!({"ok": true}))
                        })
                        .expect("cache_get");
                    assert_eq!(v["ok"], true);
                });
            }
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    #[ignore = "canlı ağ erişimi gerektirir"]
    fn live_homepage_json_is_decompressed() {
        let c = Client::new();
        let key = format!("test:live:{}:{}", std::process::id(), now_secs());
        let v = c
            .cache_get(&key, 0, |http| {
                http.get(format!("{BASE}/secure/homepage/lists-guests"))
                    .header("Accept", "application/json")
                    .send()
                    .map_err(|e| e.to_string())?
                    .error_for_status()
                    .map_err(|e| e.to_string())?
                    .json()
                    .map_err(|e| e.to_string())
            })
            .expect("canlı JSON ayrıştırılmalı");
        assert!(v["lists"].as_array().is_some_and(|a| !a.is_empty()));
    }

    #[test]
    fn upscale_mpv_args_modes() {
        // video_height None = bilinmiyor, eski davranış (shader'lar yüklenir)
        assert!(super::upscale_mpv_args("off", None, None).is_empty());
        assert!(super::upscale_mpv_args("kapali", None, None).is_empty());
        let sharp = super::upscale_mpv_args("sharp", None, None);
        assert!(sharp.iter().any(|a| a == "--scale=ewa_lanczossharp"));
        assert!(sharp.iter().any(|a| a == "--cscale=ewa_lanczossharp"));
        assert!(!sharp.iter().any(|a| a.contains("dsharpen")));
        assert!(super::upscale_mpv_args("hafif", None, None).is_empty());
        assert!(super::upscale_mpv_args("ultra", None, None).is_empty());
        let hk_none = super::upscale_mpv_args("hafif_keskin", None, None);
        assert!(hk_none.iter().any(|a| a.starts_with("--vf=unsharp")));
        let ak = super::upscale_mpv_args("ultra", Some("/p/Anime4K.glsl"), None);
        assert_eq!(ak, vec!["--glsl-shaders=/p/Anime4K.glsl".to_string()]);
        let ak2 = super::upscale_mpv_args("hafif", Some("/p/Anime4K.glsl"), None);
        assert_eq!(ak2, vec!["--glsl-shaders=/p/Anime4K.glsl".to_string()]);
        let ak3 = super::upscale_mpv_args("hafif_keskin", Some("/p/Anime4K.glsl"), None);
        assert!(ak3.iter().any(|a| a == "--glsl-shaders=/p/Anime4K.glsl"));
        assert!(ak3.iter().any(|a| a.starts_with("--vf=unsharp")));
    }

    #[test]
    fn upscale_smart_skip_for_1080p_source() {
        // 1080p+ kaynakta shader atlanır, hafif_keskin yine de unsharp uygular
        let h = 1080u32;
        // hafif: shader atlanır, hiç arg üretilmez
        let r = super::upscale_mpv_args("hafif", Some("/p/A4K.glsl"), Some(h));
        assert!(r.is_empty(), "1080p hafif upscale no-op olmalı: {r:?}");
        // ultra: shader atlanır
        let r = super::upscale_mpv_args("ultra", Some("/p/A4K.glsl"), Some(h));
        assert!(r.is_empty(), "1080p ultra upscale no-op olmalı: {r:?}");
        // hafif_keskin: shader atlanır AMA unsharp korunur
        let r = super::upscale_mpv_args("hafif_keskin", Some("/p/A4K.glsl"), Some(h));
        assert_eq!(r.len(), 1, "1080p hafif_keskin sadece unsharp üretmeli");
        assert!(
            r[0].starts_with("--vf=unsharp="),
            "beklenen unsharp: {}",
            r[0]
        );
        assert!(
            !r.iter().any(|a| a.contains("glsl-shaders")),
            "shader 1080p'te atlanmalı"
        );
        // sharp: çözünürlükten bağımsız, ewa_lanczossharp uygulanır (zaten upscale değil, scale algoritması)
        let r = super::upscale_mpv_args("sharp", None, Some(h));
        assert!(r.iter().any(|a| a == "--scale=ewa_lanczossharp"));
    }

    #[test]
    fn upscale_smart_skip_below_1080p_loads_shader() {
        // 720p kaynakta shader yüklenir
        let h = 720u32;
        let r = super::upscale_mpv_args("hafif", Some("/p/A4K.glsl"), Some(h));
        assert_eq!(r, vec!["--glsl-shaders=/p/A4K.glsl".to_string()]);
        let r = super::upscale_mpv_args("ultra", Some("/p/A4K.glsl"), Some(h));
        assert_eq!(r, vec!["--glsl-shaders=/p/A4K.glsl".to_string()]);
        let r = super::upscale_mpv_args("hafif_keskin", Some("/p/A4K.glsl"), Some(h));
        assert_eq!(r.len(), 2);
        assert!(r.iter().any(|a| a == "--glsl-shaders=/p/A4K.glsl"));
        assert!(r.iter().any(|a| a.starts_with("--vf=unsharp=")));
    }

    #[test]
    fn upscale_smart_skip_4k_same_as_1080p() {
        // 4K = 2160p, 1080p+ kategorisinde
        let r = super::upscale_mpv_args("hafif", Some("/p/A4K.glsl"), Some(2160));
        assert!(r.is_empty());
        let r = super::upscale_mpv_args("hafif_keskin", Some("/p/A4K.glsl"), Some(2160));
        assert_eq!(r.len(), 1);
        assert!(r[0].starts_with("--vf=unsharp="));
    }

    #[test]
    fn check_internet_returns_status() {
        // Gerçek ağda çalışır; loopback'te offline olarak değerlendirilebilir.
        // Burada sadece doğru enum döndüğünü ve Online/Offline varyantlarından biri
        // olduğunu doğrulayız.
        use super::InternetStatus;
        let status = super::check_internet();
        match status {
            InternetStatus::Online | InternetStatus::Offline { .. } => {}
        }
    }

    #[test]
    fn check_internet_default_hosts_nonempty() {
        // Sabit host listesi boş olmamalı
        assert!(!super::DEFAULT_PING_HOSTS.is_empty());
        for h in super::DEFAULT_PING_HOSTS {
            assert!(!h.is_empty());
            // IPv4 veya hostname kabul ediyoruz; en az biri parse edilebilir olmalı
        }
        // probe URL dolu
        assert!(super::DEFAULT_PROBE_URL.starts_with("http"));
    }

    #[test]
    fn meta_line_anime_with_seasons() {
        let t = sample("anime", Some(2021), Some(2));
        assert_eq!(t.meta_line(), "2021  •  Anime Serisi  •  2 Sezon");
    }

    #[test]
    fn detail_meta_parses_real_shape() {
        let v = serde_json::json!({
            "id": 11130,
            "name": "Sousou no Frieren",
            "year": 2023,
            "title_type": "anime",
            "runtime": 24,
            "episode_count": 38,
            "release_date": "2023-09-29",
            "genres": [
                {"name": "drama", "display_name": "Dram"},
                {"name": "animation", "display_name": "Animasyon"},
                {"name": "sci-fi-fantasy", "display_name": "Sci-Fi & Fantasy"},
                {"name": "action-adventure", "display_name": "Action & Adventure"}
            ]
        });
        let t = Title::from_value(&v).unwrap();
        assert_eq!(t.display_name(), "Sousou no Frieren (2023)");
        assert_eq!(t.backdrop, None, "fixture'da backdrop yok");
        assert_eq!(
            t.genre_line(),
            Some("Dram  •  Bilim Kurgu & Fantezi  •  Aksiyon & Macera".to_string())
        );
        assert_eq!(
            t.detail_facts(),
            vec![
                "24 dakika".to_string(),
                "38 bölüm".to_string(),
                "Yayın: 29/9/2023".to_string()
            ]
        );
    }

    #[test]
    fn wipe_flag_cycle() {
        // Sahte cache dizini: bayrak + eski kapak dosyası.
        let dir = std::env::temp_dir().join(format!("animecix-wipe-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("covers")).unwrap();
        std::fs::write(dir.join("covers").join("eski.bin"), b"eski").unwrap();
        assert!(!super::consume_wipe_flag(&dir), "bayrak yoksa false");
        std::fs::write(dir.join("covers_wipe_pending"), b"").unwrap();
        assert!(super::consume_wipe_flag(&dir), "bayrak varsa true");
        assert!(
            !dir.join("covers").join("eski.bin").exists(),
            "eski dosya gitmeli"
        );
        assert!(dir.join("covers").is_dir(), "dizin yeniden açılmalı");
        assert!(!dir.join("covers_wipe_pending").exists(), "bayrak kalkmalı");
        assert!(!super::consume_wipe_flag(&dir), "ikinci çağrı false");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sign_roundtrip_decrypts() {
        use base64::Engine as _;
        let query = "genre=drama,action&onlyStreamable=true&page=1&perPage=16";
        let v = super::Client::sign_query(query).unwrap();
        let mut it = v.split('.');
        let ct_b64 = it.next().unwrap();
        let iv_b64 = it.next().unwrap();
        assert!(it.next().is_none(), "iki parçalı olmalı");
        let eng = base64::engine::general_purpose::STANDARD;
        let iv: [u8; 12] = eng.decode(iv_b64).unwrap().try_into().expect("12 bayt IV");
        let key = ring::aead::LessSafeKey::new(
            ring::aead::UnboundKey::new(
                &ring::aead::AES_256_GCM,
                b"i4C7R2fXGocdYgFLzCbDlsJjukf8G58b",
            )
            .unwrap(),
        );
        let mut data = eng.decode(ct_b64).unwrap();
        let pt = key
            .open_in_place(
                ring::aead::Nonce::assume_unique_for_key(iv),
                ring::aead::Aad::empty(),
                &mut data,
            )
            .unwrap();
        assert_eq!(pt, format!("{{version}}{query}").as_bytes());
    }

    #[test]
    fn news_shape_parses() {
        let n = serde_json::json!({
            "id": 401, "title": "T", "body": "B",
            "created_at": "2026-09-30T00:00:00.000Z",
            "meta": {"image": "https://x/i.png", "backdrop": ""}
        });
        assert_eq!(super::Client::u64_field(&n, "id"), 401);
        assert_eq!(super::Client::str_field(&n, "title"), "T");
        assert!(n["meta"]["backdrop"].as_str().unwrap().is_empty());
    }

    #[test]
    fn split_iso_parses_and_adds_3h() {
        assert_eq!(
            super::split_iso("2026-09-07T17:00:00.000Z"),
            Some((2026, 9, 7, 20, 0))
        );
        assert!(super::split_iso("bozuk").is_none());
        assert!(super::split_iso("2026-09-07").is_none());
    }

    #[test]
    fn parse_calendar_days_dedups_and_keeps_aliases() {
        let raw = serde_json::json!({
            "data": [{
                "date": "2026-11-20T00:00:00.000Z",
                "episodes": [
                    {
                        "title": {
                            "id": 13445,
                            "name": "Firefly Wedding",
                            "name_romanji": "Hotaru no Yomeiri",
                            "mal_id": 63293,
                            "is_ready": false
                        },
                        "season_number": 1,
                        "episode_number": 7,
                        "release_date": "2026-11-20T00:00:00.000Z"
                    },
                    {
                        "title": {
                            "id": 13562,
                            "name": "Hotaru no Yomeiri",
                            "upload_slot": { "source": "history" }
                        },
                        "season_number": 1,
                        "episode_number": 7,
                        "estimated": true,
                        "release_date": "2026-11-20T19:00:00.000Z"
                    }
                ]
            }]
        });

        let days = super::parse_calendar_days(&raw);
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].episodes.len(), 1);
        let ep = &days[0].episodes[0];
        assert_eq!(ep.title.id, 13562);
        assert_eq!(ep.release_date, "2026-11-20T00:00:00.000Z");
        assert_eq!(ep.alt_title_ids, vec![13445]);
        assert!(ep.aliases.iter().any(|a| a == "Firefly Wedding"));
        assert!(ep.aliases.iter().any(|a| a == "Hotaru no Yomeiri"));
    }

    #[test]
    fn last_episode_ref_title() {
        let e = super::LastEpisode {
            title_id: 5,
            title_name: "".to_string(),
            ..Default::default()
        };
        assert_eq!(e.ref_title().name, "Anime #5");
        // LastEpisode Default ile kurulabilmeli (serde default'ları).
        let e2 = super::LastEpisode::default();
        assert_eq!(e2.season, 0);
    }

    #[test]
    fn display_genre_skips_technical() {
        let t = |gs: &[&str]| Title {
            genres: Some(gs.iter().map(|s| s.to_string()).collect()),
            ..Default::default()
        };
        assert_eq!(
            t(&["animation", "action"]).display_genre().as_deref(),
            Some("Aksiyon")
        );
        assert_eq!(t(&["animation"]).display_genre(), None);
        assert_eq!(t(&[]).display_genre(), None);
        let none = Title {
            genres: None,
            ..Default::default()
        };
        assert_eq!(none.display_genre(), None);
    }

    #[test]
    fn card_subtitle_falls_back() {
        let t = |gs: &[&str], year: Option<i64>, tt: Option<&str>| Title {
            genres: Some(gs.iter().map(|s| s.to_string()).collect()),
            year,
            title_type: tt.map(|s| s.to_string()),
            ..Default::default()
        };
        assert_eq!(t(&["action"], None, None).card_subtitle(), "Aksiyon");
        assert_eq!(t(&["animation"], Some(2023), None).card_subtitle(), "2023");
        assert_eq!(t(&[], None, Some("movie")).card_subtitle(), "Film");
        assert_eq!(t(&[], None, None).card_subtitle(), " ");
    }

    #[test]
    fn from_value_reads_backdrop() {
        let v = serde_json::json!({
            "id": 7,
            "name": "X",
            "poster": "https://img/p.jpg",
            "backdrop": "https://img/b.jpg"
        });
        let t = Title::from_value(&v).unwrap();
        assert_eq!(t.backdrop.as_deref(), Some("https://img/b.jpg"));
        assert_eq!(t.poster.as_deref(), Some("https://img/p.jpg"));
        assert_eq!(t.rating, None, "puan yoksa None");
        let v2 = serde_json::json!({"id": 8, "name": "Y", "tmdb_vote_average": 8.43});
        assert_eq!(
            Title::from_value(&v2).unwrap().rating,
            Some(8.43),
            "tmdb puanı okunmalı"
        );
        let v3 = serde_json::json!({"id": 9, "name": "Z", "local_vote_average": 7.0});
        assert_eq!(
            Title::from_value(&v3).unwrap().rating,
            Some(7.0),
            "yedek yerel puan okunmalı"
        );
    }

    #[test]
    fn enrich_title_short_circuits_when_populated() {
        let c = Client::new();
        let mut t = sample("anime", Some(2021), Some(2));
        t.genres = Some(vec!["Dram".to_string()]);
        t.runtime = Some(24);
        t.release_date = Some("2021-01-01".to_string());
        let e = c.enrich_title(&t);
        assert_eq!(e.id, t.id);
        assert_eq!(e.genres, Some(vec!["Dram".to_string()]));
    }

    #[test]
    fn movie_type_variants_are_recognized() {
        for kind in ["movie", "movies", "film", " Movie "] {
            assert!(super::is_movie_type(Some(kind)), "{kind}");
        }
        assert!(!super::is_movie_type(Some("anime")));
        assert!(!super::is_movie_type(None));

        let mut t = sample("movies", None, None);
        assert!(t.is_movie());
        assert_eq!(t.card_subtitle(), "Film");
        t.title_type = Some("film".into());
        assert!(t.is_movie());
    }

    #[test]
    fn meta_line_movie_hides_season_count() {
        let mut t = sample("movie", Some(2020), Some(0));
        assert_eq!(t.meta_line(), "2020  •  Film", "filmde 0 Sezon görünmemeli");
        t.season_count = Some(1);
        assert_eq!(
            t.meta_line(),
            "2020  •  Film",
            "filmde sezon etiketi olmamalı"
        );
    }

    #[test]
    fn meta_line_movie_no_seasons() {
        let t = sample("movie", Some(2019), None);
        assert_eq!(t.meta_line(), "2019  •  Film");
    }

    #[test]
    fn meta_line_other_type_seasons() {
        let t = sample("something", Some(2020), Some(5));
        assert_eq!(t.meta_line(), "2020  •  Dizi  •  5 Sezon");
    }

    #[test]
    fn meta_line_matches_between_marathon_and_favs() {
        let a = sample("anime", Some(2022), Some(3));
        let b = sample("anime", Some(2022), Some(3));
        assert_eq!(a.meta_line(), b.meta_line());
    }

    #[test]
    fn marathon_persists_full_title_and_meta() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let before = c.get_marathon().len();
        let t = Title {
            id: 4242,
            name: "Deneme Anime".into(),
            year: Some(2023),
            title_type: Some("anime".into()),
            poster: Some("http://x/p.png".into()),
            description: None,
            season_count: Some(3),
            ..Default::default()
        };
        assert!(c.toggle_marathon(&t));
        let items = c.get_marathon();
        assert_eq!(items.len(), before + 1, "maraton öğesi eklenmeli");
        let mine = items
            .iter()
            .find(|m| m.title.id == 4242)
            .expect("eklenen öğe bulunmalı");
        assert_eq!(mine.title.name, "Deneme Anime", "isim korunmalı");
        assert!(!mine.title.meta_line().is_empty(), "meta korunmalı");
        c.toggle_marathon(&t); // temizlik
    }

    #[test]
    fn marathon_item_serde_roundtrip_keeps_name() {
        let item = MarathonItem {
            title: Title {
                id: 7,
                name: "Foo".into(),
                year: Some(2000),
                title_type: Some("movie".into()),
                poster: None,
                description: None,
                season_count: None,
                ..Default::default()
            },
            completed: true,
            added_at: 123,
        };
        let json = serde_json::to_string(&item).unwrap();
        let back: MarathonItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back.title.name, "Foo");
        assert_eq!(back.title.meta_line(), "2000  •  Film");
    }

    #[test]
    fn settings_source_patience_roundtrips() {
        let mut s = Settings::default();
        assert_eq!(s.source_patience_secs, 20);
        assert!(!s.auto_next, "otomatik geçiş varsayılan kapalı");
        s.source_patience_secs = 40;
        s.auto_next = true;
        let json = serde_json::to_string_pretty(&s).expect("serialize");
        assert!(json.contains("source_patience_secs"), "alan JSON'da olmalı");
        assert!(json.contains("auto_next"), "alan JSON'da olmalı");
        let back: Settings = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.source_patience_secs, 40, "sabır korunmalı");
        assert!(back.auto_next, "otomatik geçiş korunmalı");
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(!old.auto_next, "eski ayar dosyası kapalıya düşmeli");
    }

    #[test]
    fn neighbor_episode_finds_sorted_neighbors() {
        let eps = vec![
            Episode {
                episode: 3,
                season: 1,
                name: "c".into(),
            },
            Episode {
                episode: 1,
                season: 1,
                name: "a".into(),
            },
            Episode {
                episode: 2,
                season: 1,
                name: "b".into(),
            },
        ];
        let next = super::neighbor_episode(&eps, 1, 1, 1).expect("sonraki olmalı");
        assert_eq!(next.episode, 2);
        let prev = super::neighbor_episode(&eps, 1, 2, -1).expect("önceki olmalı");
        assert_eq!(prev.episode, 1);
        assert!(
            super::neighbor_episode(&eps, 1, 3, 1).is_none(),
            "son bölümde sonraki yok"
        );
        assert!(
            super::neighbor_episode(&eps, 1, 1, -1).is_none(),
            "ilk bölümde önceki yok"
        );
        assert!(super::neighbor_episode(&[], 1, 1, 1).is_none(), "boş liste");
        assert!(
            super::neighbor_episode(&eps, 9, 9, 1).is_none(),
            "bilinmeyen bölüm"
        );
        assert!(
            super::neighbor_episode(&eps, 1, 1, 0).is_none(),
            "geçersiz yön"
        );
        // Yinelenen kayıt teklenir: sonraki aynı bölüme takılmaz.
        let mut dup = eps.clone();
        dup.push(Episode {
            episode: 1,
            season: 1,
            name: "a-kopya".into(),
        });
        let next = super::neighbor_episode(&dup, 1, 1, 1).expect("sonraki olmalı");
        assert_eq!(next.episode, 2);
    }

    #[test]
    fn settings_max_parallel_roundtrips() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(
            old.max_parallel_downloads, 1,
            "eski ayar dosyası 1'e düşmeli"
        );
        let mut s = Settings::default();
        assert_eq!(s.max_parallel_downloads, 1);
        s.max_parallel_downloads = 4;
        let json = serde_json::to_string_pretty(&s).expect("serialize");
        assert!(
            json.contains("max_parallel_downloads"),
            "alan JSON'da olmalı"
        );
        let back: Settings = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.max_parallel_downloads, 4, "paralellik korunmalı");
    }

    #[test]
    fn settings_mpv_cache_defaults_and_roundtrip() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.mpv_cache_forward_mb, 64, "eski ayar 64 MB almalı");
        assert_eq!(old.mpv_cache_back_mb, 16, "eski ayar 16 MB almalı");

        let mut s = Settings::default();
        assert_eq!(s.mpv_cache_forward_mb, 64);
        assert_eq!(s.mpv_cache_back_mb, 16);
        s.mpv_cache_forward_mb = 96;
        s.mpv_cache_back_mb = 24;
        let json = serde_json::to_string_pretty(&s).expect("serialize");
        assert!(json.contains("mpv_cache_forward_mb"), "alan JSON'da olmalı");
        let back: Settings = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.mpv_cache_forward_mb, 96);
        assert_eq!(back.mpv_cache_back_mb, 24);
    }

    #[test]
    fn settings_discord_defaults_on_and_auto_socket() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(
            old.discord_rpc_enabled,
            "Discord RPC varsayılan açık olmalı"
        );
        assert_eq!(old.discord_rpc_socket, None);
        let s = Settings::default();
        assert!(s.discord_rpc_enabled);
        assert_eq!(s.discord_rpc_socket, None);
    }

    #[test]
    fn settings_discord_roundtrip() {
        let s = Settings {
            discord_rpc_enabled: false,
            discord_rpc_socket: Some("/tmp/discord-ipc-0".into()),
            ..Settings::default()
        };
        let json = serde_json::to_string(&s).expect("serialize");
        let back: Settings = serde_json::from_str(&json).expect("deserialize");
        assert!(!back.discord_rpc_enabled);
        assert_eq!(
            back.discord_rpc_socket.as_deref(),
            Some("/tmp/discord-ipc-0")
        );
    }

    #[test]
    fn skip_cache_stays_bounded() {
        use_isolated_state();
        let c = Client::new();
        for i in 0..80 {
            c.skip_cache_put(&format!("s{i}"), &CachedSkip::default());
        }
        assert!(
            c.skip_plans.lock().unwrap().len() <= 64,
            "skip cache 64 kayıtla sınırlı olmalı"
        );
    }

    #[test]
    fn settings_remove_hint_once_by_default() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(
            !old.seen_remove_hint,
            "eski ayar dosyasında ipucu görülmemiş sayılır"
        );
        assert!(!Settings::default().seen_remove_hint);
    }

    #[test]
    fn settings_assistant_defaults_and_roundtrip() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.assistant_enabled);
        assert!(old.assistant_api_key.is_empty());
        assert_eq!(old.assistant_shortcut, "Ctrl+K");
        let mut s = Settings::default();
        s.assistant_enabled = false;
        s.assistant_api_key = "sk-test".into();
        s.assistant_shortcut = "F4".into();
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert!(!back.assistant_enabled);
        assert_eq!(back.assistant_api_key, "sk-test");
        assert_eq!(back.assistant_shortcut, "F4");
    }

    // NOT: eksik #[test] özniteliği yakalandı (ölü-kod kapısı).
    #[test]
    fn migrate_state_recovers_bare_id_and_alias_fields() {
        let value: serde_json::Value = serde_json::json!({
            "marathon": [
                { "title": 777, "completed": false, "added_at": 1 }
            ],
            "saved": [
                { "title": "Eski Favori", "id": 999 }
            ]
        });
        let st = Client::migrate_state(&value);
        assert_eq!(st.marathon.len(), 1, "bozuk kayıt state'i çökertmemeli");
        assert_eq!(
            st.marathon[0].title.id, 777,
            "düz id'den Title.id çıkarılmalı"
        );
        assert_eq!(st.saved.len(), 1);
        assert_eq!(
            st.saved[0].name, "Eski Favori",
            "eski `title` alanı isim olarak okunmalı"
        );
        assert_eq!(st.saved[0].id, 999);
    }

    #[test]
    fn marathon_hydrates_missing_name_from_disk_cache() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let mut dir = dirs_cache_or_home();
        dir.push(".cache/animecix/api");
        std::fs::create_dir_all(&dir).ok();
        let lists_path = dir.join("lists.json");
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let json = r#"{"lists":[{"name":"Popüler","items":[{"id":777,"name":"Hidratasyon Testi","title_type":"anime","year":2021,"season_count":2,"poster":null}]}]}"#;
        std::fs::write(&lists_path, format!("{ts}\n{json}")).ok();

        let mut st = c.load_state();
        st.marathon.push(MarathonItem {
            title: Title {
                id: 777,
                name: String::new(),
                year: None,
                title_type: None,
                poster: None,
                description: None,
                season_count: None,
                ..Default::default()
            },
            completed: false,
            added_at: 0,
        });
        c.save_state(&st);

        let items = c.get_marathon();
        let m = items
            .iter()
            .find(|x| x.title.id == 777)
            .expect("öğe olmalı");
        assert_eq!(
            m.title.name, "Hidratasyon Testi",
            "isim önbellekten doldurulmalı"
        );
        assert_eq!(m.title.title_type.as_deref(), Some("anime"));

        let mut st2 = c.load_state();
        st2.marathon.retain(|x| x.title.id != 777);
        c.save_state(&st2);
        let _ = std::fs::remove_file(&lists_path);
    }

    #[test]
    fn history_hydrates_kon_from_cached_search_and_fixes_name() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let id: u64 = 999_988;
        let mut dir = dirs_cache_or_home();
        dir.push(".cache/animecix/api");
        std::fs::create_dir_all(&dir).ok();
        let search_path = dir.join(format!("search_{id}.json"));
        let ts = now_secs();
        let json = format!(
            r#"{{"results":[{{"id":{id},"name":"K-On!!","title_type":"anime","year":2009,"season_count":2,"poster":"https://image.tmdb.org/t/p/original/kon.jpg"}}]}}"#
        );
        std::fs::write(&search_path, format!("{ts}\n{json}")).ok();

        let mut st = c.load_state();
        st.history.push(HistoryEntry {
            title: Title {
                id,
                name: "K-On__".into(),
                ..Default::default()
            },
            episode: Episode {
                season: 2,
                episode: 3,
                name: "Davulcu!".into(),
            },
            ts,
        });
        c.save_state(&st);

        let loaded = c.load_state();
        let h = loaded
            .history
            .iter()
            .find(|h| h.title.id == id)
            .expect("geçmiş kaydı");
        assert_eq!(
            h.title.name, "K-On!!",
            "sanitize klasör adı gerçek adla dönmeli"
        );
        assert_eq!(
            h.title.poster.as_deref(),
            Some("https://image.tmdb.org/t/p/original/kon.jpg")
        );
        assert_eq!(h.title.title_type.as_deref(), Some("anime"));
        assert_eq!(h.title.year, Some(2009));

        c.remove_history_items(&[id]);
        let _ = std::fs::remove_file(&search_path);
    }

    #[test]
    fn history_hydrates_from_rich_marathon_entry() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let id: u64 = 999_986;
        let ts = now_secs();
        let rich = Title {
            id,
            name: "K-On!!".into(),
            year: Some(2009),
            title_type: Some("anime".into()),
            poster: Some("https://image.tmdb.org/t/p/original/kon.jpg".into()),
            season_count: Some(2),
            ..Default::default()
        };
        let mut st = c.load_state();
        st.marathon.push(MarathonItem {
            title: rich,
            completed: false,
            added_at: ts,
        });
        st.history.push(HistoryEntry {
            title: Title {
                id,
                name: "K-On__".into(),
                ..Default::default()
            },
            episode: Episode {
                season: 2,
                episode: 3,
                name: "Davulcu!".into(),
            },
            ts,
        });
        c.save_state(&st);

        let loaded = c.load_state();
        let h = loaded
            .history
            .iter()
            .find(|h| h.title.id == id)
            .expect("geçmiş kaydı");
        assert_eq!(h.title.name, "K-On!!");
        assert_eq!(
            h.title.poster.as_deref(),
            Some("https://image.tmdb.org/t/p/original/kon.jpg")
        );

        let mut st2 = c.load_state();
        st2.history.retain(|h| h.title.id != id);
        st2.marathon.retain(|m| m.title.id != id);
        c.save_state(&st2);
    }

    #[test]
    fn add_history_preserves_rich_title_on_skeleton_update() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let id: u64 = 999_987;
        let ep = Episode {
            season: 2,
            episode: 3,
            name: "Davulcu!".into(),
        };
        let rich = Title {
            id,
            name: "K-On!!".into(),
            year: Some(2009),
            title_type: Some("anime".into()),
            poster: Some("https://image.tmdb.org/t/p/original/kon.jpg".into()),
            season_count: Some(2),
            ..Default::default()
        };
        c.add_history(&rich, &ep);
        let skeleton = Title {
            id,
            name: "K-On__".into(),
            ..Default::default()
        };
        c.add_history(&skeleton, &ep);

        let st = c.load_state();
        let h = st
            .history
            .iter()
            .find(|h| h.title.id == id)
            .expect("geçmiş kaydı");
        assert_eq!(h.title.name, "K-On!!");
        assert_eq!(
            h.title.poster.as_deref(),
            Some("https://image.tmdb.org/t/p/original/kon.jpg")
        );
        assert_eq!(h.title.title_type.as_deref(), Some("anime"));

        c.remove_history_items(&[id]);
    }

    #[test]
    fn watched_legacy_json_defaults_new_fields() {
        let w: Watched = serde_json::from_str(r#"{"title_id":1,"episode":2,"season":3}"#).unwrap();
        assert_eq!(w.title_name, None);
        assert_eq!(w.title_type, None);
        assert_eq!(w.watched_at, 0);
    }

    #[test]
    fn save_watched_records_name_and_timestamp() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let tid: u64 = 999_990;
        c.save_watched(
            &Watched {
                title_id: tid,
                episode: 1,
                season: 1,
                ..Default::default()
            },
            "Test Anime",
        );
        let st = c.load_state();
        let entry = st
            .watched
            .get(&tid.to_string())
            .and_then(|l| l.iter().find(|w| w.episode == 1 && w.season == 1))
            .expect("watched kaydı");
        assert_eq!(entry.title_name.as_deref(), Some("Test Anime"));
        assert!(entry.watched_at > 0, "izlenme zamanı yazılmalı");
        c.mark_title_unwatched(tid);
    }

    #[test]
    fn next_episode_not_marked_watched_before_playing() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let tid: u64 = 999_991;
        let w1 = Watched {
            title_id: tid,
            episode: 1,
            season: 0,
            ..Default::default()
        };
        let w2 = Watched {
            title_id: tid,
            episode: 2,
            season: 0,
            ..Default::default()
        };

        c.set_current(&w1);
        assert!(
            !c.is_watched(tid, 0, 1),
            "açılan bölüm henüz izlenmedi sayılmamalı"
        );

        assert!(
            Client::played_enough(95.0, 100.0),
            ">=%90 izlendi sayılmalı"
        );
        assert!(
            !Client::played_enough(45.0, 100.0),
            "<%90 izlenmedi sayılmalı"
        );
        assert!(
            !Client::played_enough(0.0, 0.0),
            "süresiz içerik izlenmiş sayılmaz"
        );

        c.save_watched(&w1, "");
        assert!(c.is_watched(tid, 0, 1), "eşik aşılınca izlendi sayılmalı");

        c.set_current(&w2);
        assert!(
            !c.is_watched(tid, 0, 2),
            "sonraki bölüm geçişte izlenmeden tamamlanmamalı"
        );

        c.save_watched(&w2, "");
        assert!(
            c.is_watched(tid, 0, 2),
            "sonraki bölüm izlenince işaretlenmeli"
        );

        c.remove_watched(tid, 0, 1);
        c.remove_watched(tid, 0, 2);
        let mut st = c.load_state();
        st.current = None;
        c.save_state(&st);
    }

    #[test]
    fn watched_count_reflects_manual_marks() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let tid: u64 = 999_992;

        c.remove_watched(tid, 0, 1);
        c.remove_watched(tid, 0, 2);
        c.remove_watched(tid, 0, 3);
        assert_eq!(
            c.watched_episode_count(tid),
            0,
            "başlangıçta sayaç sıfır olmalı"
        );

        c.save_watched(
            &Watched {
                title_id: tid,
                episode: 1,
                season: 0,
                ..Default::default()
            },
            "",
        );
        assert_eq!(
            c.watched_episode_count(tid),
            1,
            "manuel izlendi işareti progress olmadan sayılmalı (maraton barı)"
        );

        c.save_progress(tid, 0, 2, 5.0, 100.0);
        assert_eq!(
            c.watched_episode_count(tid),
            1,
            "kısmi oynatma (<%90) sayaçı şişirmemeli"
        );

        c.save_progress(tid, 0, 3, 95.0, 100.0);
        assert_eq!(
            c.watched_episode_count(tid),
            2,
            "%90+ oynatma watched kaydı olmadan da sayılmalı"
        );

        c.remove_watched(tid, 0, 1);
        assert_eq!(
            c.watched_episode_count(tid),
            1,
            "izlenmedi işareti sayaçı düşürmeli"
        );

        c.remove_watched(tid, 0, 2);
        c.remove_watched(tid, 0, 3);
        let mut st = c.load_state();
        st.progress
            .retain(|k, _| !k.starts_with(&format!("{tid}:")));
        if st.current.as_ref().map(|w| w.title_id) == Some(tid) {
            st.current = None;
        }
        c.save_state(&st);
        assert_eq!(
            c.watched_episode_count(tid),
            0,
            "temizlik sonrası sayaç sıfır olmalı"
        );
    }

    #[test]
    fn movie_progress_frac_counts_manual_watched_mark() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let tid: u64 = 999_992;
        let mut t = sample("movie", None, None);
        t.id = tid;

        c.save_watched(
            &Watched {
                title_id: tid,
                episode: 1,
                season: 1,
                title_name: Some("Film".into()),
                title_type: Some("movie".into()),
                ..Default::default()
            },
            "Film",
        );
        assert_eq!(
            c.title_progress_frac(&t),
            1.0,
            "elle izlendi işaretlenen film tamamlanmış sayılmalı"
        );
        c.mark_title_unwatched(tid);
    }

    #[test]
    fn movie_progress_frac_reflects_playback() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let tid: u64 = 999_993;
        let mut t = sample("movie", None, None);
        t.id = tid;

        assert_eq!(
            c.title_progress_frac(&t),
            0.0,
            "oynatılmamış filmde oran sıfır olmalı"
        );
        c.save_progress(tid, 1, 1, 30.0, 100.0);
        assert!(
            (c.title_progress_frac(&t) - 0.3).abs() < 1e-9,
            "film oranı oynatma konumunu yansıtmalı"
        );

        let mut st = c.load_state();
        st.progress
            .retain(|k, _| !k.starts_with(&format!("{tid}:")));
        c.save_state(&st);
    }

    #[test]
    fn cover_palette_missing_file_is_none() {
        let c = Client::new();
        assert!(c
            .cover_palette("https://image.tmdb.org/t/p/w185/olmayan.jpg")
            .is_none());
    }

    #[test]
    fn stored_image_raw_roundtrip() {
        // zstd kaldırıldı: kapak baytları ham tutulur.
        let mut raw = vec![0xFF, 0xD8, 0xFF, 0xE0];
        raw.extend_from_slice(&[0xAB; 4092]);
        let enc = encode_stored_image(&raw);
        assert_eq!(enc, raw, "ham bayt aynen yazılmalı");
        assert_eq!(decode_stored_image(&enc).as_deref(), Some(raw.as_slice()));
    }

    #[test]
    fn stored_image_legacy_raw_passthrough() {
        // Disk dosyaları ham okunur; HTML/boş gövde görsel sayılmaz.
        let raw = vec![1, 2, 3, 4, 5];
        assert!(decode_stored_image(&raw).is_none());
        assert!(decode_stored_image(&[]).is_none());
        assert!(decode_stored_image(b"<html>301 Moved Permanently</html>").is_none());
        assert!(decode_stored_image(b"\x89PNG\r\n\x1a\n").is_some());
        assert!(decode_stored_image(b"RIFF0000WEBP").is_some());
    }

    #[test]
    fn looks_like_image_rejects_non_images() {
        assert!(!looks_like_image(b""));
        assert!(!looks_like_image(b"<html>403 Forbidden</html>"));
        assert!(looks_like_image(&[0xFF, 0xD8, 0xFF, 0xDB]));
        assert!(looks_like_image(b"GIF89a"));
        assert!(looks_like_image(b"0000ftypavif"));
    }

    #[test]
    fn json_cache_caps_and_skips_search() {
        let mut m: HashMap<String, (u64, serde_json::Value)> = HashMap::new();
        for i in 0..40 {
            mem_cache_insert(
                &mut m,
                &format!("lists:{i}"),
                i as u64,
                serde_json::Value::Null,
            );
        }
        assert_eq!(m.len(), MAX_JSON_CACHE_ENTRIES, "tavan aşılmamalı");
        assert!(!m.contains_key("lists:0"), "en eski atılmalı");
        mem_cache_insert(&mut m, "search:naruto", 999, serde_json::Value::Null);
        assert!(!m.contains_key("search:naruto"), "arama cache'lenmemeli");
    }

    #[test]
    fn settings_ui_scale_defaults_to_100() {
        let s = Settings::default();
        assert!((s.ui_scale - 1.0).abs() < f32::EPSILON);
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!((old.ui_scale - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn settings_scale_clamps_to_100_125_and_news_font_roundtrips() {
        // Eski %150 kaydı tavana çekilir (normalize load'da olur; burada
        // sınır davranışı belgelenir).
        assert_eq!(1.5f32.clamp(1.0, 1.25), 1.25);
        assert_eq!(0.5f32.clamp(1.0, 1.25), 1.0);
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(
            old.news_font_size, "normal",
            "eski ayar dosyasına normal düşmeli"
        );
        let mut s = Settings::default();
        assert_eq!(s.news_font_size, "normal");
        s.news_font_size = "large".into();
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.news_font_size, "large");
        // Bozuk değer normalize edilir.
        let mut bad = Settings::default();
        bad.news_font_size = "devasa".into();
        bad.ui_scale = 9.0;
        Client::normalize_settings(&mut bad);
        assert_eq!(bad.ui_scale, 1.25);
        assert_eq!(bad.news_font_size, "normal");
    }

    #[test]
    fn settings_cf_clearance_defaults_empty_and_roundtrips() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.cf_clearance.is_empty());
        let mut s = Settings::default();
        s.cf_clearance = "BILET123".into();
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.cf_clearance, "BILET123");
    }

    #[test]
    fn settings_auto_skip_outro_defaults_off_and_roundtrips() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(!old.auto_skip_outro);
        let mut s = Settings::default();
        s.auto_skip_outro = true;
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert!(back.auto_skip_outro);
    }

    #[test]
    fn settings_hwdec_defaults_off_and_roundtrips() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.hwdec, "off", "mevcut akıcı davranış korunmalı");
        let mut s = Settings::default();
        s.hwdec = "auto".into();
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.hwdec, "auto");
        assert_eq!(super::hwdec_mpv_value("auto"), "auto-safe");
        assert_eq!(super::hwdec_mpv_value("off"), "no");
        assert_eq!(super::hwdec_mpv_value("bozuk"), "no");

        let mut bad = Settings::default();
        bad.hwdec = "bozuk".into();
        Client::normalize_settings(&mut bad);
        assert_eq!(bad.hwdec, "off", "geçersiz ayar güvenli varsayılana döner");
    }

    #[test]
    fn settings_embedded_player_flags_default_and_roundtrip() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.embedded_skip_button, "atla düğmesi varsayılan açık");
        assert!(old.embedded_song_card, "şarkı kartı varsayılan açık");
        assert!(old.embedded_music_hint, "şarkı ipucu varsayılan açık");

        let mut s = Settings::default();
        s.embedded_skip_button = false;
        s.embedded_song_card = false;
        s.embedded_music_hint = false;
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert!(!back.embedded_skip_button);
        assert!(!back.embedded_song_card);
        assert!(!back.embedded_music_hint);
    }

    #[test]
    fn settings_theme_defaults_dark_and_roundtrips() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.theme, "koyu", "eski ayar dosyası koyuya düşmeli");
        assert!(
            old.show_music_hint && old.show_intro_hint,
            "ipucular varsayılan açık"
        );
        assert!(
            !old.play_ask_quality,
            "oynatma kalite sorusu varsayılan kapalı"
        );
        assert!(!old.veilzonsubs_vvc, "VVC varsayılan kapalı");
        assert!(!old.keyboard_focus_ring, "odak halkası varsayılan kapalı");
        assert!(
            old.theme_animation,
            "animasyonlu tema arka planı varsayılan açık"
        );
        let mut s = Settings::default();
        s.theme = "bordo".into();
        s.show_music_hint = false;
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.theme, "bordo");
        assert!(!back.show_music_hint);
        assert!(back.show_intro_hint);
    }

    #[test]
    fn settings_cover_quality_defaults_to_middle_and_roundtrips() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(
            old.cover_quality, "orta",
            "eski ayar dosyası ortaya düşmeli"
        );
        let mut s = Settings::default();
        assert_eq!(s.cover_quality, "orta");
        s.cover_quality = "dusuk".into();
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.cover_quality, "dusuk");
    }

    #[test]
    fn tmdb_sized_url_maps_quality() {
        let o = "https://image.tmdb.org/t/p/original/x.jpg";
        let w500 = "https://image.tmdb.org/t/p/w500/x.jpg";
        assert_eq!(tmdb_sized_url(o, "yuksek"), o, "yüksek aynen geçer");
        assert_eq!(
            tmdb_sized_url(o, "orta"),
            "https://image.tmdb.org/t/p/w342/x.jpg"
        );
        assert_eq!(
            tmdb_sized_url(w500, "dusuk"),
            "https://image.tmdb.org/t/p/w185/x.jpg"
        );
        assert_eq!(
            tmdb_sized_url(o, "bilinmeyen"),
            "https://image.tmdb.org/t/p/w342/x.jpg",
            "bilinmeyen ortaya düşer"
        );
        let other = "https://ornek.com/a.png";
        assert_eq!(
            tmdb_sized_url(other, "dusuk"),
            other,
            "TMDB dışı aynen geçer"
        );
    }

    #[test]
    fn settings_skip_secret_defaults_empty_and_roundtrips() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(
            old.official_skip_secret.is_empty(),
            "eski ayar dosyası bozulmamalı"
        );
        let mut s = Settings::default();
        assert!(s.official_skip_secret.is_empty());
        s.official_skip_secret = "SIR".into();
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.official_skip_secret, "SIR");
    }

    #[test]
    fn server_error_classification() {
        assert!(super::is_server_error("HTTP 403"));
        assert!(super::is_server_error("tau api: ... HTTP 403 ..."));
        assert!(super::is_server_error("HTTP 429"));
        assert!(super::is_server_error("HTTP 503"));
        assert!(!super::is_server_error("Bölüm videosu çözülemedi"));
        assert!(!super::is_server_error(
            "error sending request for uri (x): client error (SendRequest)"
        ));
        assert!(!super::is_server_error(""));
    }

    #[test]
    fn pick_strict_never_upgrades_silently() {
        let only1080 = vec![("1080p".to_string(), "u1080".to_string())];
        assert_eq!(super::Client::pick_strict(&only1080, "480p"), None);
        assert_eq!(super::Client::pick_strict(&only1080, "720p"), None);
        assert!(super::Client::pick_strict(&only1080, "best").is_some());
        let mixed = vec![
            ("1080p".to_string(), "u1080".to_string()),
            ("480p".to_string(), "u480".to_string()),
        ];
        assert_eq!(
            super::Client::pick_strict(&mixed, "720p"),
            Some(("480p".to_string(), "u480".to_string()))
        );
        assert_eq!(
            super::Client::pick_strict(&mixed, "480p"),
            Some(("480p".to_string(), "u480".to_string()))
        );
    }

    #[test]
    fn explicit_1080p_never_accepts_720p() {
        assert!(super::Client::quality_accepts("1080p", "1080p"));
        assert!(!super::Client::quality_accepts("1080p", "720p"));
        assert!(!super::Client::quality_accepts("1080p", "480p"));
        assert!(super::Client::quality_accepts("720p", "480p"));
        assert!(!super::Client::quality_accepts("720p", "1080p"));
        assert!(super::Client::quality_accepts("best", "720p"));
        let only720 = vec![("720p".to_string(), "u720".to_string())];
        assert_eq!(super::Client::pick_strict(&only720, "1080p"), None);
    }

    #[test]
    fn direct_veilzon_url_passes_through_resolver() {
        let client = super::Client::new();
        for url in [
            format!("{}S2-01.mkv", crate::veilzonsubs::BASE_URL),
            "https://veilzonsubs-con.serveousercontent.com/S2-01.mkv".to_string(),
        ] {
            let (label, resolved) = client
                .resolve_mirror_quality_strict(&url, "1080p")
                .expect("doğrudan URL çözülmeli");
            assert!(label.is_empty());
            assert_eq!(resolved, url);
        }
    }

    #[test]
    fn client_source_quality_is_static_1080() {
        let fs = super::FansubInfo {
            template_id: crate::veilzonsubs::TEMPLATE_ID,
            name: "VeilzonSubs".into(),
            rating: 5.0,
            total_votes: 0,
            language: "tr".into(),
            approved_only: true,
            mirror_count: 1,
            hosts: vec!["veilzonsubs".into()],
            mirrors: vec![],
        };
        assert_eq!(
            super::Client::new().probe_fansub_quality(&fs),
            Some("1080p".to_string())
        );
    }

    #[test]
    fn quality_preference_and_pick() {
        assert_eq!(
            super::Client::quality_preference("best"),
            vec!["1080p", "720p", "480p"]
        );
        assert_eq!(
            super::Client::quality_preference("720p"),
            vec!["720p", "480p"]
        );
        assert_eq!(super::Client::quality_preference("480p"), vec!["480p"]);
        let urls = vec![
            ("480p".to_string(), "u480".to_string()),
            ("720p".to_string(), "u720".to_string()),
            ("1080p".to_string(), "u1080".to_string()),
        ];
        assert_eq!(
            super::Client::pick_quality_url(&urls, &["1080p", "720p", "480p"]),
            Some(("1080p".to_string(), "u1080".to_string()))
        );
        assert_eq!(
            super::Client::pick_quality_url(&urls, &["720p", "480p"]),
            Some(("720p".to_string(), "u720".to_string()))
        );
        assert_eq!(
            super::Client::pick_quality_url(&urls, &["480p"]),
            Some(("480p".to_string(), "u480".to_string()))
        );
        let thin = vec![("720p".to_string(), "u720".to_string())];
        assert_eq!(
            super::Client::pick_quality_url(&thin, &["1080p", "720p"]),
            Some(("720p".to_string(), "u720".to_string())),
            "tercih yoksa ilk girdi"
        );
        let empty: Vec<(String, String)> = Vec::new();
        assert!(super::Client::pick_quality_url(&empty, &["1080p"]).is_none());
    }

    #[test]
    fn parse_tau_embed_shapes() {
        assert_eq!(
            super::parse_tau_embed(
                "https://tau-video.xyz/embed/6335c9e6d03cb090cb4c58c1?vid=389615"
            ),
            Some(("6335c9e6d03cb090cb4c58c1".into(), "389615".into()))
        );
        assert_eq!(
            super::parse_tau_embed("https://tau-video.xyz/embed/6335c9e6d03cb090cb4c58c1"),
            Some(("6335c9e6d03cb090cb4c58c1".into(), String::new()))
        );
        assert!(
            super::parse_tau_embed("https://video.sibnet.ru/shell.php?videoid=1").is_none(),
            "tau dışı"
        );
        assert!(
            super::parse_tau_embed("https://tau-video.xyz/embed/kisa?vid=1").is_none(),
            "kısa id"
        );
        assert!(
            super::parse_tau_embed("https://tau-video.xyz/izle/123").is_none(),
            "embed yolu yok"
        );
    }

    fn sample_video_json() -> serde_json::Value {
        serde_json::json!({
            "_id": "6a4d5c73a4f5f9e71074dccf",
            "title_id": "13463",
            "season_number": "1",
            "episode_number": "1",
            "translator": "47",
            "duration": 1436.0,
            "urls": [{"label": "1080p", "url": "https://cdn.example/v.mp4", "size": 1}]
        })
    }

    #[test]
    fn parse_tau_video_meta_ok_and_slug() {
        let m = super::parse_tau_video_meta(&sample_video_json()).expect("meta çıkmalı");
        assert_eq!(m.id, "6a4d5c73a4f5f9e71074dccf");
        assert_eq!(m.most_sought_slug(), "13463_1_1_47");
        assert_eq!(m.duration, 1436.0);
    }

    #[test]
    fn parse_tau_video_meta_missing_identity_none() {
        assert!(super::parse_tau_video_meta(&serde_json::json!({})).is_none());
        assert!(super::parse_tau_video_meta(&serde_json::json!({"_id": "x"})).is_none());
        assert!(
            super::parse_tau_video_meta(&serde_json::json!({"_id": "x", "title_id": "1"}))
                .is_none()
        );
    }

    #[test]
    fn most_sought_url_shape() {
        assert_eq!(
            super::most_sought_url("13463_1_1_47", "6a4d5c73a4f5f9e71074dccf"),
            "https://tau-video.xyz/api/most-sought/13463_1_1_47?tauId=6a4d5c73a4f5f9e71074dccf"
        );
    }

    #[test]
    fn sign_slug_matches_rfc4231_vector() {
        // RFC 4231 Test 1: key = 0x0b * 20, data = "Hi There".
        let key = "\u{000b}".repeat(20);
        assert_eq!(
            super::sign_most_sought_slug(&key, "Hi There"),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        // Aynı girdi aynı imza, farklı slug farklı imza.
        let a = super::sign_most_sought_slug("secret", "13463_1_1_47");
        assert_eq!(a, super::sign_most_sought_slug("secret", "13463_1_1_47"));
        assert_ne!(a, super::sign_most_sought_slug("secret", "13463_1_2_47"));
        assert_eq!(a.len(), 64, "hex SHA-256 64 hanedir");
    }

    #[test]
    fn parse_skip_meta_real_sample() {
        // Kullanıcının yakaladığı gerçek cevap (müziksiz bölüm).
        let v = serde_json::json!({
            "intro": {"from": 330, "to": 421, "count": 11},
            "outro": {"from": 1345, "to": 1436, "count": 11}
        });
        let m = super::parse_skip_meta(&v);
        assert_eq!(
            m.intro,
            Some(super::SkipSegment {
                from: 330.0,
                to: 421.0
            })
        );
        assert_eq!(
            m.outro,
            Some(super::SkipSegment {
                from: 1345.0,
                to: 1436.0
            })
        );
        assert!(m.music.is_none());
        assert!(m.music_line().is_none());
        let t = m.sanitized_times();
        assert_eq!((t.op_start, t.op_end), (Some(330.0), Some(421.0)));
        assert_eq!((t.ed_start, t.ed_end), (Some(1345.0), Some(1436.0)));
    }

    #[test]
    fn parse_skip_meta_with_music() {
        let v = serde_json::json!({
            "intro": {"from": 90, "to": 180},
            "music": {
                "title": "Kaibutsu",
                "artist": "YOASOBI",
                "spotify_url": "https://open.spotify.com/track/x",
                "apple_music_url": null
            },
            "outro_music": {"title": "Yasashii Suisei", "artist": "YOASOBI"}
        });
        let m = super::parse_skip_meta(&v);
        assert!(m.outro.is_none());
        let line = m.music_line().expect("açılış satırı");
        assert!(
            line.contains("Kaibutsu") && line.contains("YOASOBI"),
            "satır: {line}"
        );
        assert!(line.contains('▶'), "dinleme bağlantısı işareti: {line}");
        let ol = m.outro_music_line().expect("kapanış satırı");
        assert!(ol.contains("Yasashii Suisei"), "satır: {ol}");
        let t = m.sanitized_times();
        assert_eq!((t.op_start, t.op_end), (Some(90.0), Some(180.0)));
        assert!(t.ed_start.is_none() && t.ed_end.is_none());
    }

    #[test]
    fn parse_skip_meta_empty_is_default() {
        let m = super::parse_skip_meta(&serde_json::json!({}));
        assert_eq!(m, super::SkipMeta::default());
        assert_eq!(m.sanitized_times(), super::SkipTimes::default());
    }

    #[test]
    fn default_player_secret_signs_stable_hex() {
        let a = super::sign_most_sought_slug(super::DEFAULT_PLAYER_SECRET, "11884_1_1_355");
        let b = super::sign_most_sought_slug(super::DEFAULT_PLAYER_SECRET, "11884_1_1_355");
        assert_eq!(a.len(), 64, "HMAC-SHA256 hex 64 olmalı");
        assert!(a
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_eq!(a, b, "aynı girdiye aynı imza");
        let c = super::sign_most_sought_slug(super::DEFAULT_PLAYER_SECRET, "11884_1_2_355");
        assert_ne!(a, c, "slug değişince imza değişmeli");
    }

    #[test]
    fn resolve_skip_secret_prefers_manual_then_default() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = super::Client::new();
        let (m, msrc) = c.resolve_skip_secret("  el-sırrı ").expect("el girdisi");
        assert_eq!(m.as_str(), "el-sırrı");
        assert_eq!(msrc, "manuel");
        // Derleme anahtarı yoksa gömülü oynatıcı sırrına düşer (kullanıcı
        // hiçbir şey girmeden imzalı istek atılır).
        let (s, src) = c.resolve_skip_secret("").expect("varsayılan sır olmalı");
        assert!(src == "varsayılan" || src == "kasa", "kaynak: {src}");
        if src == "varsayılan" {
            assert_eq!(s, super::DEFAULT_PLAYER_SECRET);
        }
    }

    #[test]
    fn parse_skip_meta_full_music_payload() {
        // Canlı most-sought yanıtı (Chainsaw Man S1E1, imzalı): bilinmeyen
        // alanlar (album/cover_art) yoksayılır, outro 0-0 elenir.
        let v = serde_json::json!({
            "intro": {"from": 134, "to": 225, "count": 11},
            "outro": {"from": 0, "to": 0, "count": 0},
            "music": {
                "title": "KICK BACK",
                "artist": "Kenshi Yonezu",
                "album": "KICK BACK",
                "spotify_url": "https://open.spotify.com/track/3khEEPRyBeOUabbmOPJzAG",
                "apple_music_url": "https://music.apple.com/us/album/kick-back/1759899363?app=music&at=1000l33QU&i=1759899365&mt=1",
                "cover_art": "https://i.scdn.co/image/ab67616d0000b273173fe2bb0d2a222613d80d86",
                "song_link": "https://lis.tn/vxTbeD"
            }
        });
        let m = super::parse_skip_meta(&v);
        let line = m.music_line().expect("açılış satırı");
        assert!(line.contains("KICK BACK") && line.contains("Kenshi Yonezu"));
        assert!(line.contains('▶'), "spotify varken işaret: {line}");
        assert!(m.outro_music_line().is_none());
        let t = m.sanitized_times();
        assert_eq!((t.op_start, t.op_end), (Some(134.0), Some(225.0)));
        assert!(
            t.ed_start.is_none() && t.ed_end.is_none(),
            "0-0 outro elenir"
        );
        assert_eq!(
            m.music.as_ref().and_then(|d| d.spotify_url.as_deref()),
            Some("https://open.spotify.com/track/3khEEPRyBeOUabbmOPJzAG")
        );
    }

    /// SAHTE test anahtarı — gerçek kasa anahtarıyla ilgisi yok.
    const TEST_VAULT_KEY: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const TEST_VAULT_NONCE: &str = "222222222222222222222222";

    fn test_vault_blob(key_hex: &str, plaintext: &str) -> serde_json::Value {
        use aes_gcm::aead::{Aead, KeyInit};
        use aes_gcm::{Aes256Gcm, Key, Nonce};
        let key_bytes = super::hex_decode(key_hex).expect("test anahtarı");
        let nonce_bytes = super::hex_decode(TEST_VAULT_NONCE).expect("test nonce");
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key_bytes));
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_bytes())
            .expect("şifreleme");
        serde_json::json!({
            "v": 1,
            "nonce": TEST_VAULT_NONCE,
            "ct": ct.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        })
    }

    #[test]
    fn decrypt_vault_roundtrip() {
        let blob = test_vault_blob(TEST_VAULT_KEY, "sahte-sır-123");
        assert_eq!(
            super::decrypt_vault_secret(TEST_VAULT_KEY, &blob).as_deref(),
            Some("sahte-sır-123")
        );
    }

    #[test]
    fn decrypt_vault_rejects_bad_input() {
        let blob = test_vault_blob(TEST_VAULT_KEY, "sahte-sır-123");
        let wrong_key = "3333333333333333333333333333333333333333333333333333333333333333";
        assert!(
            super::decrypt_vault_secret(wrong_key, &blob).is_none(),
            "yanlış anahtar"
        );
        assert!(
            super::decrypt_vault_secret("kısa", &blob).is_none(),
            "kısa anahtar"
        );
        assert!(
            super::decrypt_vault_secret("zz", &blob).is_none(),
            "bozuk hex"
        );
        assert!(
            super::decrypt_vault_secret(TEST_VAULT_KEY, &serde_json::json!({})).is_none(),
            "boş blob"
        );
        let mut tampered = blob.clone();
        tampered["ct"] = serde_json::json!("00");
        assert!(
            super::decrypt_vault_secret(TEST_VAULT_KEY, &tampered).is_none(),
            "kurcalanmış şifreli metin"
        );
        let mut empty_ct = blob.clone();
        empty_ct["ct"] = serde_json::json!("");
        assert!(
            super::decrypt_vault_secret(TEST_VAULT_KEY, &empty_ct).is_none(),
            "boş şifreli metin"
        );
    }

    #[test]
    fn sanitized_drops_garbage_keeps_real() {
        // Canlı vaka: JJK veritabanı intro'yu kabaca, outro'yu ters vermişti.
        let v =
            serde_json::json!({"intro": {"from": 63, "to": 147}, "outro": {"from": 8, "to": 4}});
        let t = super::parse_skip_meta(&v).sanitized_times();
        assert_eq!((t.op_start, t.op_end), (Some(63.0), Some(147.0)));
        assert!(
            t.ed_start.is_none() && t.ed_end.is_none(),
            "ters aralık elenmeli: {t:?}"
        );
        // Gerçek sayılar (JJK E1) filtreden geçmeli.
        let v2 = serde_json::json!({"intro": {"from": 491.709, "to": 581.709}, "outro": {"from": 1435.923, "to": 1492.0}});
        let t2 = super::parse_skip_meta(&v2).sanitized_times();
        assert_eq!((t2.op_start, t2.op_end), (Some(491.709), Some(581.709)));
        assert_eq!((t2.ed_start, t2.ed_end), (Some(1435.923), Some(1492.0)));
    }

    #[test]
    fn sanitized_rejects_degenerate() {
        for (from, to) in [
            (-5.0, 100.0),
            (100.0, 100.0),
            (200.0, 100.0),
            (0.0, 3.0),
            (0.0, 100_000.0),
        ] {
            let v = serde_json::json!({"intro": {"from": from, "to": to}});
            let t = super::parse_skip_meta(&v).sanitized_times();
            assert!(
                t.op_start.is_none() && t.op_end.is_none(),
                "elenmeli: {from}->{to}"
            );
        }
    }

    #[test]
    fn friendly_errors() {
        assert!(super::friendly_play_error("HTTP 403").contains("koruması"));
        assert!(super::friendly_play_error("HTTP 429").contains("429"));
        assert!(super::friendly_play_error("HTTP 503").contains("Sunucu hatası"));
        assert!(super::friendly_play_error(
            "error sending request for uri (x): client error (SendRequest)"
        )
        .contains("Bağlantı"));
        assert_eq!(
            super::friendly_play_error("Bölüm videosu çözülemedi"),
            "Bölüm videosu çözülemedi"
        );
    }

    fn test_fansub(tpl: i64, name: &str) -> super::FansubInfo {
        super::FansubInfo {
            template_id: tpl,
            name: name.into(),
            rating: 0.0,
            total_votes: 0,
            language: "tr".into(),
            approved_only: true,
            mirror_count: 0,
            hosts: Vec::new(),
            mirrors: Vec::new(),
        }
    }

    #[test]
    fn fansub_fallback_order_chosen_first_no_dupes() {
        let a = test_fansub(1, "A");
        let b = test_fansub(2, "B");
        let c = test_fansub(3, "C");
        let q = super::fansub_fallback_order(&b, &[a.clone(), b.clone(), c]);
        let ids: Vec<i64> = q.iter().map(|f| f.template_id).collect();
        assert_eq!(ids, vec![2, 1, 3]);
        let q2 = super::fansub_fallback_order(&a, &[]);
        assert_eq!(q2.len(), 1);
    }

    #[test]
    fn marathon_summary_math() {
        assert_eq!(super::marathon_summary(&[]), (0, 0), "boş maratonda sıfır");
        assert_eq!(
            super::marathon_summary(&[1.0, 0.5, 0.0]),
            (1, 50),
            "ortalama ve %100 sayımı"
        );
        assert_eq!(
            super::marathon_summary(&[1.0, 1.0]),
            (2, 100),
            "hepsi bitmişse %100"
        );
        assert_eq!(
            super::marathon_summary(&[0.2]),
            (0, 20),
            "tek yapımda yuvarlama"
        );
    }

    #[test]
    fn mark_title_unwatched_clears_all_traces() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let tid: u64 = 999_990;
        let other: u64 = 999_989;

        let eps = vec![
            Episode {
                episode: 1,
                season: 1,
                name: "B1".into(),
            },
            Episode {
                episode: 2,
                season: 1,
                name: "B2".into(),
            },
        ];
        c.apply_watched_list(tid, &eps);
        c.save_progress(tid, 1, 1, 95.0, 100.0);
        c.save_watched(
            &Watched {
                title_id: other,
                episode: 1,
                season: 1,
                ..Default::default()
            },
            "",
        );
        c.save_progress(other, 1, 1, 50.0, 100.0);
        assert_eq!(c.watched_episode_count(tid), 2);

        c.mark_title_unwatched(tid);
        assert_eq!(
            c.watched_episode_count(tid),
            0,
            "işaretler ve konumlar silinmeli"
        );
        assert!(!c.is_watched(tid, 1, 1), "watched kaydı kalmamalı");
        assert!(
            c.get_progress(tid, 1, 1).is_none(),
            "progress kaydı kalmamalı"
        );
        assert!(c.is_watched(other, 1, 1), "komşu yapım etkilenmemeli");
        assert!(
            c.get_progress(other, 1, 1).is_some(),
            "komşu konum etkilenmemeli"
        );

        c.mark_title_unwatched(other);
    }

    #[test]
    fn clear_episode_removes_only_target() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let tid: u64 = 999_986;
        let other: u64 = 999_985;

        c.save_watched(
            &Watched {
                title_id: tid,
                episode: 1,
                season: 1,
                ..Default::default()
            },
            "",
        );
        c.save_progress(tid, 1, 1, 95.0, 100.0);
        c.save_watched(
            &Watched {
                title_id: tid,
                episode: 2,
                season: 1,
                ..Default::default()
            },
            "",
        );
        c.save_progress(tid, 1, 2, 50.0, 100.0);
        c.save_watched(
            &Watched {
                title_id: other,
                episode: 1,
                season: 1,
                ..Default::default()
            },
            "",
        );
        c.save_progress(other, 1, 1, 50.0, 100.0);

        c.clear_episode(tid, 1, 1);
        assert!(!c.is_watched(tid, 1, 1), "hedef watched silinmeli");
        assert!(
            c.get_progress(tid, 1, 1).is_none(),
            "hedef progress silinmeli"
        );
        assert!(c.is_watched(tid, 1, 2), "komşu bölüm korunmalı");
        assert!(c.get_progress(tid, 1, 2).is_some(), "komşu konum korunmalı");
        assert!(c.is_watched(other, 1, 1), "komşu yapım etkilenmemeli");
        assert!(
            c.get_progress(other, 1, 1).is_some(),
            "komşu konum etkilenmemeli"
        );
        assert_eq!(c.watched_episode_count(tid), 1, "sayaç 1 düşmeli");

        c.mark_title_unwatched(tid);
        c.mark_title_unwatched(other);
    }

    #[test]
    fn apply_watched_list_fills_progress_count() {
        use_isolated_state();
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Client::new();
        let tid: u64 = 999_988;

        let eps = vec![
            Episode {
                episode: 1,
                season: 1,
                name: "B1".into(),
            },
            Episode {
                episode: 2,
                season: 1,
                name: "B2".into(),
            },
            Episode {
                episode: 3,
                season: 1,
                name: "B3".into(),
            },
        ];
        c.apply_watched_list(tid, &eps);
        assert_eq!(
            c.watched_episode_count(tid),
            3,
            "tümü işaretlenince sayaç dolmalı"
        );
        c.apply_watched_list(tid, &eps);
        assert_eq!(
            c.watched_episode_count(tid),
            3,
            "tekrar işaretleme çift saymamalı"
        );

        c.mark_title_unwatched(tid);
        assert_eq!(c.watched_episode_count(tid), 0);
    }

    #[test]
    fn resolve_embed_drops_unknown_hosts() {
        let c = Client::new();
        assert!(
            c.resolve_embed("https://odnoklassniki.ru/videoembed/2099802475096")
                .is_err(),
            "ok.ru elenmeli"
        );
        assert!(
            c.resolve_embed("https://drive.google.com/file/d/x/preview")
                .is_err(),
            "gdrive elenmeli"
        );
    }

    #[test]
    #[ignore] // canlı ağ testi: bazı ağlarda hedef hostlar engelli olabilir.
    fn resolve_all_live_returns_playable_sibnet() {
        let _g = STATE_LOCK.lock().unwrap();
        let c = Client::new();
        let mut urls = None;
        for _ in 0..3 {
            if let Ok(u) = c.resolve_all(7354, 7, 1) {
                urls = Some(u);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(700));
        }
        let urls = urls.expect("resolve_all 3 denemede de başarısız (ağ?)");
        eprintln!("[live] çözülen kaynaklar: {urls:?}");
        assert!(!urls.is_empty(), "en az bir kaynak çözülmeli");
        assert!(
            urls.iter()
                .any(|u| u.contains("video.sibnet.ru/v/") && u.ends_with(".mp4")),
            "ep7 sibnet mp4'ü çözümlenmiş olmalı; gelen: {urls:?}"
        );
    }

    #[test]
    #[ignore]
    fn resolve_top_live_fast_tier() {
        let _g = STATE_LOCK.lock().unwrap();
        let c = Client::new();
        let mut pairs: Option<Vec<(String, String)>> = None;
        for _ in 0..3 {
            let t0 = std::time::Instant::now();
            if let Ok(p) = c.resolve_top(7354, 7, 1, 3, None) {
                eprintln!(
                    "[live] resolve_top: {} kaynak, {:.2}s",
                    p.len(),
                    t0.elapsed().as_secs_f64()
                );
                pairs = Some(p);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(700));
        }
        let pairs = pairs.expect("resolve_top 3 denemede de başarısız (ağ?)");
        assert!(!pairs.is_empty());
    }

    #[test]
    #[ignore]
    fn resolve_top_preferred_host_comes_first() {
        let _g = STATE_LOCK.lock().unwrap();
        let c = Client::new();
        let mut pairs: Option<Vec<(String, String)>> = None;
        for _ in 0..3 {
            if let Ok(p) = c.resolve_top(7354, 11, 1, 3, Some("sibnet.ru")) {
                pairs = Some(p);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(700));
        }
        let pairs = pairs.expect("resolve_top(ep11) 3 denemede de başarısız (ağ?)");
        eprintln!(
            "[live] ep11 tercihli: {:?}",
            pairs
                .iter()
                .map(|(_, e)| Client::source_host_hint(e))
                .collect::<Vec<_>>()
        );
        assert!(!pairs.is_empty());
        let first_hint = Client::source_host_hint(&pairs[0].1);
        assert_eq!(
            first_hint, "sibnet.ru",
            "tercih edilen host ilk sırada olmalı; gelen: {pairs:?}"
        );
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;

    #[test]
    #[ignore]
    fn home_lists_live() {
        let c = Client::new();
        let cats = c.home_lists().expect("home_lists basarisiz");
        println!("kategoriler: {}", cats.len());
        assert!(!cats.is_empty());
    }

    #[test]
    #[ignore]
    fn search_live() {
        let c = Client::new();
        let r = c.search("one piece").expect("search basarisiz");
        println!("sonuc: {}", r.len());
        assert!(!r.is_empty());
    }

    #[test]
    #[ignore] // canlı: imzalı discover şeklini kilitler.
    fn discover_live() {
        let c = Client::new();
        let f = DiscoverFilter {
            page: 1,
            ..Default::default()
        };
        let (items, total, last) = c.discover(&f).expect("discover basarisiz");
        println!("kesfet: {} öğe, toplam {total}, son {last}", items.len());
        assert!(!items.is_empty(), "imzalı discover boş dönmemeli");
    }
}

pub(crate) fn clean_fansub_name(raw: &str) -> String {
    let s = raw.trim().trim_start_matches('|').trim();
    if s.is_empty() {
        return "Bilinmeyen".to_string();
    }

    let lower = s.to_lowercase();

    let known = [
        ("raionsubs", "RaionSubs"),
        ("gachaflex", "GachaFlex Fansub"),
        ("shyphic - surui", "shyphic - Surui"),
        ("shyphic", "shyphic"),
        ("surui", "Surui"),
        ("kirigana", "Kirigana"),
        ("wolwead", "Wolwead"),
        ("ugurmaden", "ugurmaden"),
        ("puzzlefansub", "PuzzleFansub"),
        ("aoisubs", "AoiSubs"),
        ("anikeyf", "AniKeyf"),
        ("xerneas", "xerneas"),
    ];
    for (key, label) in known {
        if lower.contains(key) {
            return label.to_string();
        }
    }

    let stripped = s
        .strip_prefix("Çevirmen:")
        .or_else(|| s.strip_prefix("Çeviri:"))
        .unwrap_or(s)
        .trim();

    let pipe_end = stripped.find('|').unwrap_or(stripped.len());
    let part = &stripped[..pipe_end];

    let lower2 = part.to_lowercase();
    let cut = lower2
        .find("redakte")
        .or_else(|| lower2.find("encode"))
        .unwrap_or(part.len());
    let name = part[..cut].trim();
    if name.is_empty() {
        part.trim().to_string()
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod fansub_tests {
    use super::*;

    #[test]
    fn cleans_wolwead_credit() {
        assert_eq!(
            clean_fansub_name("Çevirmen: zafhy | Encoder: Wolwead"),
            "Wolwead"
        );
    }

    #[test]
    fn cleans_plain_name() {
        assert_eq!(clean_fansub_name("ugurmaden"), "ugurmaden");
        assert_eq!(clean_fansub_name(" PuzzleFansub"), "PuzzleFansub");
    }

    #[test]
    fn handles_empty() {
        assert_eq!(clean_fansub_name(""), "Bilinmeyen");
        assert_eq!(clean_fansub_name("   "), "Bilinmeyen");
    }

    #[test]
    fn cleans_ceviriri_prefix() {
        assert_eq!(clean_fansub_name("Çeviri: xerneas"), "xerneas");
    }

    #[test]
    fn cleans_redakte_suffix() {
        assert_eq!(
            clean_fansub_name("Çeviri: xerneas Redakte: Shauna Encoded: y"),
            "xerneas"
        );
    }

    #[test]
    fn cleans_multiple_prefixes() {
        assert_eq!(clean_fansub_name("Encoder: Wolwead | Sürüm: 2"), "Wolwead");
    }

    #[test]
    fn cleans_raionsubs_full_credit() {
        assert_eq!(
            clean_fansub_name(
                "Çeviri: xerneas Redakte: Shauna Encode: YerliOyuncu919 / www.raionsubs.com"
            ),
            "RaionSubs"
        );
    }

    #[test]
    fn keeps_shyphic_pair() {
        assert_eq!(clean_fansub_name("shyphic - Surui"), "shyphic - Surui");
    }
}
