//! VeilzonSubs HTTP kaynağı.
//!
//! Sabit yönlendirici URL'si her katalog/oynatma isteğinde yeniden takip
//! edilir; 302 hedefi asla koda gömülmez veya cache'lenmez.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use percent_encoding::percent_decode_str;
use regex::Regex;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::RwLock;

use crate::api::{Episode as AppEpisode, FansubInfo, FansubMirror, Title};

pub const BASE_URL: &str = "https://veilzonsubs.yasar-123-sevda.workers.dev/";
pub const USER_AGENT: &str = "veilzonsubs-client/1.0";
pub const EXPECTED_FILES: usize = 28;
/// VeilzonSubs dosyaları her zaman 1080p HEVC; ölçüm gerekmez.
pub const STATIC_QUALITY: &str = "1080p";
/// Kaynak seçicide yıldız yerine gösterilen istemciye özel etiket.
pub const CLIENT_SOURCE_BADGE: &str = "Yeni";
pub const CLIENT_SOURCE_HINT: &str =
    "Bu kaynak yalnızca bu istemcide bulunur; geliştirici tarafından hazırlanmıştır.";
const CATALOG_TTL: Duration = Duration::from_secs(5 * 60);
const DEGRADED_TTL: Duration = Duration::from_secs(60);

pub const SERIES_KON_OVA: &str = "k-on-ova";
pub const SERIES_KON_S2: &str = "k-on-s2";
/// Bucket içindeki seri klasörü; çoklu anime desteği için.
pub const SERIES_DIR: &str = "K-On!";
/// VVC kopyalarının seri klasörü (varsa).
pub const SERIES_DIR_VVC: &str = "K-On-VVC";
/// AnimeciX K-On!! kaydı; aynı kayıt 1. ve 2. sezonu taşır.
pub const KON_ANIMECIX_ID: u64 = 7889;
/// Kaynak seçicide API fansub'larından ayrılan sentetik kimlik.
pub const TEMPLATE_ID: i64 = -7_889_001;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Series {
    pub id: String,
    pub title: String,
    pub season: u32,
    pub episodes: Vec<Episode>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Episode {
    pub id: String,
    pub title: String,
    pub number: Option<u32>,
    pub kind: EpisodeKind,
    /// Sabit yönlendirici + dosya adı. Nihai 302 hedefi değildir.
    pub stream_url: String,
    pub audio: Vec<String>,
    pub subtitles: Vec<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum EpisodeKind {
    Regular,
    Ova,
}

#[derive(Debug, Error)]
pub enum SourceError {
    #[error("HTTP hatası: {0}")]
    Http(#[from] reqwest::Error),
    #[error("HTTP durumu: {0}")]
    Status(u16),
    #[error("katalog okunamadı: {0}")]
    Parse(String),
    #[error("kaynak hatası: {0}")]
    Other(String),
}

impl SourceError {
    fn retryable(&self) -> bool {
        match self {
            SourceError::Http(e) => e.is_timeout() || e.is_connect() || e.is_request(),
            SourceError::Status(code) => *code >= 500 || *code == 408 || *code == 429,
            _ => false,
        }
    }
}

#[async_trait]
pub trait Source {
    async fn catalog(&self) -> Result<Vec<Series>, SourceError>;
    #[allow(dead_code)] // Test/alternatif yol; üretim URL'si url_for_filename kullanır.
    fn stream_url(&self, ep: &Episode) -> Result<Url, SourceError>;
}

struct CachedCatalog {
    at: Instant,
    ttl: Duration,
    series: Vec<Series>,
    degraded: bool,
}

pub struct VeilzonSubs {
    base: Url,
    client: Client,
    cache: RwLock<Option<CachedCatalog>>,
    degraded: AtomicBool,
}

impl VeilzonSubs {
    pub fn new() -> Result<Self, SourceError> {
        let base =
            Url::parse(BASE_URL).map_err(|e| SourceError::Parse(format!("base URL: {e}")))?;
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::limited(10))
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(25))
            .build()?;
        Ok(Self {
            base,
            client,
            cache: RwLock::new(None),
            degraded: AtomicBool::new(false),
        })
    }

    /// Katalog 28 dosyadan az/fazlaysa UI "degraded" gösterebilir.
    pub fn is_degraded(&self) -> bool {
        self.degraded.load(Ordering::Relaxed)
    }

    async fn fetch_html(&self) -> Result<String, SourceError> {
        let mut last = SourceError::Other("katalog isteği yapılamadı".into());
        for attempt in 0..3u32 {
            match self.fetch_once().await {
                Ok(html) => return Ok(html),
                Err(e) => {
                    if !e.retryable() || attempt == 2 {
                        return Err(e);
                    }
                    last = e;
                    let delay = Duration::from_millis(500 * (1u64 << attempt));
                    tokio::time::sleep(delay).await;
                }
            }
        }
        Err(last)
    }

    async fn fetch_once(&self) -> Result<String, SourceError> {
        let resp = self.client.get(self.base.clone()).send().await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(SourceError::Status(status.as_u16()));
        }
        Ok(resp.text().await?)
    }
}

#[async_trait]
impl Source for VeilzonSubs {
    async fn catalog(&self) -> Result<Vec<Series>, SourceError> {
        {
            let cache = self.cache.read().await;
            if let Some(c) = cache.as_ref() {
                if c.at.elapsed() < c.ttl {
                    self.degraded.store(c.degraded, Ordering::Relaxed);
                    return Ok(c.series.clone());
                }
            }
        }

        let html = self.fetch_html().await?;
        let (series, count) = parse_catalog(&html, &self.base)?;
        if count == 0 {
            return Err(SourceError::Parse("katalogda .mkv dosyası yok".into()));
        }
        let degraded = count < EXPECTED_FILES;
        let ttl = if degraded { DEGRADED_TTL } else { CATALOG_TTL };
        self.degraded.store(degraded, Ordering::Relaxed);
        *self.cache.write().await = Some(CachedCatalog {
            at: Instant::now(),
            ttl,
            series: series.clone(),
            degraded,
        });
        Ok(series)
    }

    fn stream_url(&self, ep: &Episode) -> Result<Url, SourceError> {
        // stream_url yalnızca sabit yönlendirici + dosya adıdır. 302 hedefi
        // burada çözülmez; mpv isteği sırasında yeniden takip edilir.
        let raw = if ep.stream_url.is_empty() {
            ep.id.as_str()
        } else {
            ep.stream_url.as_str()
        };
        if let Ok(url) = Url::parse(raw) {
            return Ok(url);
        }
        self.base
            .join(raw)
            .map_err(|e| SourceError::Parse(format!("stream URL: {e}")))
    }
}

/// Worker kataloğundaki tüm `.mkv` bağlantılarını (çözülmüş göreli yol, tam URL)
/// olarak döndürür. Aynı yol ikinci kez sayılmaz; K-On! ve K-On-VVC ayrı yollardır.
fn worker_links(html: &str, base: &Url) -> Result<Vec<(String, String)>, SourceError> {
    let re = mkv_regex();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for cap in re.captures_iter(html) {
        let href = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let decoded = percent_decode_str(href).decode_utf8_lossy();
        let decoded = decoded.split('?').next().unwrap_or(&decoded);
        let path = decoded.trim_start_matches('/').to_string();
        if path.is_empty() || !path.to_ascii_lowercase().ends_with(".mkv") {
            continue;
        }
        if !seen.insert(path.to_ascii_lowercase()) {
            continue;
        }
        let joined = base
            .join(decoded)
            .or_else(|_| base.join(&path))
            .map_err(|e| SourceError::Parse(format!("{path}: {e}")))?;
        out.push((path, joined.to_string()));
    }
    Ok(out)
}

/// K-On eşlemesi: dosya kökünden (S1-OVA / S2-NN / S2-OVA) sezon ve bölüm üretir.
fn kon_episode_parts(stem: &str, url: &str) -> Option<(u32, Episode)> {
    let audio = vec!["ja".to_string()];
    let subtitles = vec!["tr".to_string()];
    if stem.eq_ignore_ascii_case("S1-OVA") {
        return Some((
            1,
            Episode {
                id: "S1-OVA".into(),
                title: "Live House!".into(),
                number: None,
                kind: EpisodeKind::Ova,
                stream_url: url.to_string(),
                audio,
                subtitles,
            },
        ));
    }
    if stem.eq_ignore_ascii_case("S2-OVA") {
        return Some((
            2,
            Episode {
                id: "S2-OVA".into(),
                title: "K-On!! OVA".into(),
                number: None,
                kind: EpisodeKind::Ova,
                stream_url: url.to_string(),
                audio,
                subtitles,
            },
        ));
    }
    let rest = stem.strip_prefix("S2-")?;
    let num = rest.parse::<u32>().ok()?;
    if !(1..=26).contains(&num) {
        return None;
    }
    Some((
        2,
        Episode {
            id: format!("S2-{num:02}"),
            title: format!("K-On!! {num:02}"),
            number: Some(num),
            kind: EpisodeKind::Regular,
            stream_url: url.to_string(),
            audio,
            subtitles,
        },
    ))
}

/// Yeni klasör düzeni: `<animecixId>-<slug>/S01E02.mkv`.
fn generic_episode_parts(stem: &str) -> Option<(u32, u32)> {
    let lower = stem.to_ascii_lowercase();
    let rest = lower.strip_prefix('s')?;
    let (season, ep) = rest.split_once('e')?;
    if season.is_empty()
        || ep.is_empty()
        || !season.bytes().all(|b| b.is_ascii_digit())
        || !ep.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let season = season.parse::<u32>().ok()?;
    let ep = ep.parse::<u32>().ok()?;
    if season == 0 || ep == 0 {
        return None;
    }
    Some((season, ep))
}

/// Katalog HTML'ini ayrıştırır. Dönen sayı, benzersiz `.mkv` dosya sayısıdır.
///
/// - Eski K-On!! kayıtları (`K-On!` tercih, yoksa `K-On-VVC`; klasörsüz eski fixture'lar)
/// - Yeni dinamik klasörler: `<animecixId>-<slug>/SxxEyy.mkv`
pub fn parse_catalog(html: &str, base: &Url) -> Result<(Vec<Series>, usize), SourceError> {
    let links = worker_links(html, base)?;
    let count = links.len();

    let mut kon_primary: (Vec<Episode>, Vec<Episode>) = (Vec::new(), Vec::new());
    let mut kon_vvc: (Vec<Episode>, Vec<Episode>) = (Vec::new(), Vec::new());
    let mut generic: std::collections::BTreeMap<(String, u32), Vec<Episode>> =
        std::collections::BTreeMap::new();

    for (path, url) in &links {
        let (folder, filename) = match path.rsplit_once('/') {
            Some((f, n)) => (f, n),
            None => ("", path.as_str()),
        };
        if filename.len() < 4 {
            continue;
        }
        let stem = &filename[..filename.len() - 4];
        let is_primary = folder.is_empty() || folder.eq_ignore_ascii_case("K-On!");
        let is_vvc = folder.eq_ignore_ascii_case("K-On-VVC");
        if is_primary || is_vvc {
            if let Some((season, ep)) = kon_episode_parts(stem, url) {
                let target = if is_vvc {
                    &mut kon_vvc
                } else {
                    &mut kon_primary
                };
                if season == 1 {
                    target.0.push(ep);
                } else {
                    target.1.push(ep);
                }
                continue;
            }
        }
        let Some((id_part, _slug)) = folder.split_once('-') else {
            continue;
        };
        if id_part.is_empty() || !id_part.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Some((season, ep_num)) = generic_episode_parts(stem) {
            generic
                .entry((folder.to_string(), season))
                .or_default()
                .push(Episode {
                    id: format!("S{season:02}E{ep_num:02}"),
                    title: format!("{folder} {ep_num:02}"),
                    number: Some(ep_num),
                    kind: EpisodeKind::Regular,
                    stream_url: url.clone(),
                    audio: vec!["ja".to_string()],
                    subtitles: vec!["tr".to_string()],
                });
        }
    }

    // K-On: HEVC klasörü (K-On!) doluysa onu kullan; yoksa VVC klasörüne düş.
    let kon = if kon_primary.0.is_empty() && kon_primary.1.is_empty() {
        kon_vvc
    } else {
        kon_primary
    };
    let mut series = Vec::new();
    if !kon.0.is_empty() {
        series.push(Series {
            id: SERIES_KON_OVA.into(),
            title: "K-On! OVA".into(),
            season: 1,
            episodes: kon.0,
        });
    }
    if !kon.1.is_empty() {
        let mut s2 = kon.1;
        s2.sort_by_key(|e| {
            (
                matches!(e.kind, EpisodeKind::Ova),
                e.number.unwrap_or(u32::MAX),
            )
        });
        series.push(Series {
            id: SERIES_KON_S2.into(),
            title: "K-On!!".into(),
            season: 2,
            episodes: s2,
        });
    }
    for ((folder, season), mut eps) in generic {
        eps.sort_by_key(|e| e.number.unwrap_or(u32::MAX));
        series.push(Series {
            id: format!("{folder}#S{season}"),
            title: folder,
            season,
            episodes: eps,
        });
    }
    Ok((series, count))
}

/// Son çekilen worker katalog bağlantıları (5 dk cache, ağ hatasında eski liste).
fn dynamic_links() -> Vec<(String, String)> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Vec<(String, String)>)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, links)) = guard.as_ref() {
            if at.elapsed() < CATALOG_TTL {
                return links.clone();
            }
        }
    }
    let base = Url::parse(BASE_URL).ok();
    if let (Some(base), Ok(client)) = (
        base,
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent(USER_AGENT)
            .build(),
    ) {
        if let Ok(resp) = client.get(base.clone()).send() {
            if resp.status().is_success() {
                if let Ok(html) = resp.text() {
                    if let Ok(links) = worker_links(&html, &base) {
                        if !links.is_empty() {
                            let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
                            *guard = Some((Instant::now(), links.clone()));
                            return links;
                        }
                    }
                }
            }
        }
    }
    let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .as_ref()
        .map(|(_, links)| links.clone())
        .unwrap_or_default()
}

/// Dinamik klasör eşlemesi (saf): `<titleId>-<slug>/SxxEyy.mkv` yolunu bulur.
pub fn dynamic_filename_in_links(
    title: &Title,
    ep: &AppEpisode,
    links: &[(String, String)],
) -> Option<String> {
    if title.is_movie() || ep.episode == 0 {
        return None;
    }
    let prefix = format!("{}-", title.id).to_ascii_lowercase();
    let target = format!("S{:02}E{:02}.mkv", ep.season.max(1), ep.episode);
    links.iter().find_map(|(path, _)| {
        let (folder, file) = path.rsplit_once('/')?;
        (folder.to_ascii_lowercase().starts_with(&prefix) && file.eq_ignore_ascii_case(&target))
            .then(|| path.clone())
    })
}

/// Yeni eklenen VeilzonSubs bölümleri için dinamik dosya adı (worker kataloğu).
pub fn dynamic_filename_for_episode(title: &Title, ep: &AppEpisode) -> Option<String> {
    dynamic_filename_in_links(title, ep, &dynamic_links())
}

fn mkv_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?i)href\s*=\s*["']([^"']+\.mkv)["']"#).expect("mkv regex"))
}

pub fn is_kon_title(title: &Title) -> bool {
    if title.is_movie() {
        return false;
    }
    title.id == KON_ANIMECIX_ID || title.name.trim().to_lowercase().starts_with("k-on")
}

/// AnimeciX K-On bölümünü bu kaynaktaki dosya adına eşler.
/// S1 normal bölümleri bu kaynakta yok; yalnız S1 OVA eşlenir.
pub fn filename_for_episode(title: &Title, ep: &AppEpisode) -> Option<String> {
    filename_for_episode_in(title, ep, SERIES_DIR)
}

/// Aynı eşleme; `dir` HEVC (`K-On!`) veya VVC (`K-On-VVC`) klasörüdür.
pub fn filename_for_episode_in(title: &Title, ep: &AppEpisode, dir: &str) -> Option<String> {
    if !is_kon_title(title) {
        // K-On dışındaki yeni eklenenler: worker kataloğundaki klasör adına göre.
        return dynamic_filename_for_episode(title, ep);
    }
    let name = ep.name.to_lowercase();
    let ova = ep.episode == 0
        || name.contains("ova")
        || name.contains("plan!")
        || name.contains("live house");
    match ep.season {
        1 if ova || ep.episode == 14 => Some(format!("{dir}/S1-OVA.mkv")),
        2 if (1..=26).contains(&ep.episode) && !ova => {
            Some(format!("{dir}/S2-{:02}.mkv", ep.episode))
        }
        2 if ova || ep.episode >= 27 => Some(format!("{dir}/S2-OVA.mkv")),
        _ => None,
    }
}

/// VVC dosyası worker'da var mı? (HEAD; kuyruktaki bölümler 404 döner.)
pub fn vvc_file_available(filename: &str) -> bool {
    let Some(url) = url_for_filename(filename) else {
        return false;
    };
    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    else {
        return false;
    };
    client
        .head(&url)
        .header("User-Agent", USER_AGENT)
        .send()
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

pub fn is_direct_url(url: &str) -> bool {
    if url.starts_with(BASE_URL) {
        return true;
    }
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .is_some_and(|host| {
            host == "veilzonsubs.yasar-123-sevda.workers.dev"
                || host == "serveousercontent.com"
                || host.ends_with(".serveousercontent.com")
        })
}

/// İstemciye özel sentetik kaynak mı? API fansub'ları bu kimliği kullanmaz.
pub fn is_client_source(fs: &FansubInfo) -> bool {
    fs.template_id == TEMPLATE_ID
}

pub fn source_badge(fs: &FansubInfo) -> Option<&'static str> {
    is_client_source(fs).then_some(CLIENT_SOURCE_BADGE)
}

/// Sabit yönlendirici + dosya adı. 302 hedefi çözülmez.
pub fn url_for_filename(filename: &str) -> Option<String> {
    Url::parse(BASE_URL)
        .ok()?
        .join(filename)
        .ok()
        .map(|u| u.to_string())
}

/// K-On bölümü için sentetik kaynağı listeye ekler. `prefer_first`
/// indirmede 1080p doğrudan kaynağın otomatik seçilmesini sağlar.
pub fn attach_for_episode(
    list: &mut Vec<FansubInfo>,
    title: &Title,
    ep: &AppEpisode,
    prefer_first: bool,
) {
    let Some(fs) = fansub_for_episode(title, ep) else {
        return;
    };
    if list.iter().any(|f| f.template_id == fs.template_id) {
        return;
    }
    if prefer_first {
        list.insert(0, fs);
    } else {
        list.push(fs);
    }
}

/// K-On bölümü için kaynak seçicide görünecek sentetik fansub girdisi.
pub fn fansub_for_episode(title: &Title, ep: &AppEpisode) -> Option<FansubInfo> {
    fansub_for_episode_with(title, ep, false)
}

/// `vvc=true` ise oynatma yolu `K-On-VVC/...` olur (dosya varlığı çağıran
/// tarafından HEAD ile doğrulanmalıdır).
pub fn fansub_for_episode_with(title: &Title, ep: &AppEpisode, vvc: bool) -> Option<FansubInfo> {
    let dir = if vvc { SERIES_DIR_VVC } else { SERIES_DIR };
    let filename = filename_for_episode_in(title, ep, dir)?;
    let url = url_for_filename(&filename)?;
    Some(FansubInfo {
        template_id: TEMPLATE_ID,
        name: "VeilzonSubs".into(),
        rating: 5.0,
        total_votes: 0,
        language: "tr".into(),
        approved_only: true,
        mirror_count: 1,
        hosts: vec!["veilzonsubs".into()],
        mirrors: vec![FansubMirror {
            id: 1,
            host: "veilzonsubs".into(),
            url,
            quality: Some(STATIC_QUALITY.into()),
            approved: true,
        }],
    })
}

/// GTK thread'inden async katalog çağrısı için küçük köprü.
pub fn catalog_blocking(source: &VeilzonSubs) -> Result<Vec<Series>, SourceError> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| SourceError::Other(format!("runtime: {e}")))?;
    rt.block_on(source.catalog())
}

/// Uygulama açılışında katalogu arka planda bir kez ısıtır.
pub fn prefetch() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(|| match VeilzonSubs::new() {
        Ok(source) => match catalog_blocking(&source) {
            Ok(series) => {
                let episodes: usize = series.iter().map(|s| s.episodes.len()).sum();
                eprintln!(
                    "[VEILZON] katalog hazır: {} seri, {} bölüm, degraded={}",
                    series.len(),
                    episodes,
                    source.is_degraded()
                );
            }
            Err(e) => eprintln!("[VEILZON] katalog alınamadı: {e}"),
        },
        Err(e) => eprintln!("[VEILZON] kaynak kurulamadı: {e}"),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse(BASE_URL).unwrap()
    }

    fn fixture(count: usize) -> String {
        let mut html = String::from("<html><body>");
        if count >= 1 {
            html.push_str(r#"<a href="/K-On%21/S1-OVA.mkv">S1-OVA.mkv</a>"#);
        }
        for n in 1..=26 {
            if n + 1 > count {
                break;
            }
            html.push_str(&format!(
                r#"<a href="/K-On%21/S2-{n:02}.mkv">S2-{n:02}.mkv</a>"#
            ));
        }
        if count >= 28 {
            html.push_str(r#"<a href="/K-On%21/S2-OVA.mkv">S2-OVA.mkv</a>"#);
        }
        html.push_str("</body></html>");
        html
    }

    #[test]
    fn parses_full_28_file_catalog_and_mapping() {
        let (series, count) = parse_catalog(&fixture(28), &base()).unwrap();
        assert_eq!(count, 28);
        assert_eq!(series.len(), 2);
        assert_eq!(series[0].id, SERIES_KON_OVA);
        assert_eq!(series[0].episodes[0].title, "Live House!");
        assert_eq!(series[0].episodes[0].kind, EpisodeKind::Ova);
        assert_eq!(series[1].id, SERIES_KON_S2);
        assert_eq!(series[1].episodes.len(), 27);
        assert_eq!(series[1].episodes[0].title, "K-On!! 01");
        assert_eq!(series[1].episodes[0].number, Some(1));
        assert_eq!(series[1].episodes[25].title, "K-On!! 26");
        assert!(matches!(series[1].episodes[26].kind, EpisodeKind::Ova));
        assert_eq!(series[1].episodes[26].title, "K-On!! OVA");
        assert_eq!(series[1].episodes[0].audio, vec!["ja"]);
        assert_eq!(series[1].episodes[0].subtitles, vec!["tr"]);
        assert!(series[1].episodes[0].stream_url.starts_with(BASE_URL));
        assert!(
            series[1].episodes[0].stream_url.contains("/K-On!/"),
            "katalog klasörü korunmalı: {}",
            series[1].episodes[0].stream_url
        );
        assert!(series[1].episodes[0].stream_url.ends_with("/S2-01.mkv"));
    }

    #[test]
    fn percent_decodes_href_before_join() {
        let html = r#"<a href="S2%2D01.mkv">S2%2D01.mkv</a>"#;
        let (series, count) = parse_catalog(html, &base()).unwrap();
        assert_eq!(count, 1);
        assert_eq!(series[0].episodes[0].number, Some(1));
        assert_eq!(
            series[0].episodes[0].stream_url,
            format!("{BASE_URL}S2-01.mkv")
        );
    }

    #[test]
    fn absolute_worker_links_join_to_base() {
        let html = r#"<a href="/S2-01.mkv">S2-01.mkv</a>"#;
        let (series, count) = parse_catalog(html, &base()).unwrap();
        assert_eq!(count, 1);
        assert_eq!(
            series[0].episodes[0].stream_url,
            format!("{BASE_URL}S2-01.mkv")
        );
    }

    #[test]
    fn degraded_count_is_visible_to_caller() {
        let (_, count) = parse_catalog(&fixture(10), &base()).unwrap();
        assert_ne!(count, EXPECTED_FILES);
        let source = VeilzonSubs::new().unwrap();
        assert!(!source.is_degraded());
    }

    #[test]
    fn source_appears_only_for_available_kon_episodes() {
        let title = crate::api::Title {
            id: KON_ANIMECIX_ID,
            name: "K-On!!".into(),
            title_type: Some("anime".into()),
            season_count: Some(2),
            ..Default::default()
        };
        let ep = |season, episode, name: &str| crate::api::Episode {
            season,
            episode,
            name: name.into(),
        };
        assert_eq!(
            filename_for_episode(&title, &ep(2, 1, "2. Sezon 1. Bölüm")).as_deref(),
            Some("K-On!/S2-01.mkv")
        );
        assert_eq!(
            filename_for_episode(&title, &ep(2, 26, "2. Sezon 26. Bölüm")).as_deref(),
            Some("K-On!/S2-26.mkv")
        );
        assert_eq!(
            filename_for_episode(&title, &ep(2, 27, "Plan!")).as_deref(),
            Some("K-On!/S2-OVA.mkv")
        );
        assert_eq!(
            filename_for_episode(&title, &ep(1, 14, "Ova Bölüm")).as_deref(),
            Some("K-On!/S1-OVA.mkv")
        );
        assert!(filename_for_episode(&title, &ep(1, 1, "1. Bölüm")).is_none());
        let fs = fansub_for_episode(&title, &ep(2, 5, "5. Bölüm")).unwrap();
        assert!(fs.mirrors[0].url.contains("/K-On!/"));
        assert!(fs.mirrors[0].url.ends_with("/S2-05.mkv"));
        let vvc = fansub_for_episode_with(&title, &ep(2, 5, "5. Bölüm"), true).unwrap();
        assert!(vvc.mirrors[0].url.contains("/K-On-VVC/"));
        assert!(vvc.mirrors[0].url.ends_with("/S2-05.mkv"));
        assert_eq!(
            filename_for_episode_in(&title, &ep(1, 14, "Ova Bölüm"), SERIES_DIR_VVC).as_deref(),
            Some("K-On-VVC/S1-OVA.mkv")
        );
    }

    #[test]
    fn direct_url_and_static_quality_are_explicit() {
        assert!(is_direct_url(&format!("{BASE_URL}S2-01.mkv")));
        assert!(is_direct_url(
            "https://veilzonsubs-con.serveousercontent.com/S2-01.mkv"
        ));
        assert!(!is_direct_url("https://cdn.example/v.mp4"));
        assert!(!is_direct_url(
            "https://example.com/?next=https://veilzonsubs.yasar-123-sevda.workers.dev/"
        ));
        assert_eq!(STATIC_QUALITY, "1080p");
        assert_eq!(
            url_for_filename("K-On!/S2-05.mkv").unwrap(),
            format!("{BASE_URL}K-On!/S2-05.mkv")
        );
    }

    #[test]
    fn client_source_has_new_badge_not_stars() {
        let title = crate::api::Title {
            id: KON_ANIMECIX_ID,
            name: "K-On!!".into(),
            title_type: Some("anime".into()),
            ..Default::default()
        };
        let ep = crate::api::Episode {
            season: 2,
            episode: 5,
            name: "5. Bölüm".into(),
        };
        let fs = fansub_for_episode(&title, &ep).unwrap();
        assert_eq!(source_badge(&fs), Some("Yeni"));
        assert!(CLIENT_SOURCE_HINT.contains("yalnızca bu istemcide"));
        let mut other = fs.clone();
        other.template_id = 42;
        assert_eq!(source_badge(&other), None);
    }

    #[test]
    fn attach_adds_client_source_once() {
        let title = crate::api::Title {
            id: KON_ANIMECIX_ID,
            name: "K-On!!".into(),
            title_type: Some("anime".into()),
            ..Default::default()
        };
        let ep = crate::api::Episode {
            season: 2,
            episode: 5,
            name: "5. Bölüm".into(),
        };
        let mut list = Vec::new();
        attach_for_episode(&mut list, &title, &ep, false);
        assert_eq!(list.len(), 1);
        assert!(is_client_source(&list[0]));
        attach_for_episode(&mut list, &title, &ep, false);
        assert_eq!(list.len(), 1, "aynı sentetik kaynak iki kez eklenmemeli");
    }

    #[test]
    fn dynamic_generic_folders_parse_and_map_by_animecix_id() {
        let html = r#"<html><body>
            <a href="/K-On-VVC/S1-OVA.mkv">S1-OVA</a>
            <a href="/K-On-VVC/S2-05.mkv">S2-05</a>
            <a href="/7980-pokemon-the-origin/S01E02.mkv">S01E02</a>
            <a href="/7980-pokemon-the-origin/S01E01.mkv">S01E01</a>
            <a href="/10846-the-rolling-girls/S01E01.mkv">rolling</a>
        </body></html>"#;
        let (series, count) = parse_catalog(html, &base()).unwrap();
        assert_eq!(count, 5);
        let kon_ova = series.iter().find(|s| s.id == SERIES_KON_OVA).unwrap();
        let kon_s2 = series.iter().find(|s| s.id == SERIES_KON_S2).unwrap();
        assert_eq!(
            kon_ova.episodes[0].stream_url,
            format!("{BASE_URL}K-On-VVC/S1-OVA.mkv")
        );
        assert!(kon_s2.episodes[0].stream_url.contains("/K-On-VVC/"));
        let pokemon = series
            .iter()
            .find(|s| s.id.starts_with("7980-pokemon-the-origin#S"))
            .expect("generic Pokemon series");
        assert_eq!(pokemon.episodes.len(), 2);
        assert_eq!(pokemon.episodes[0].id, "S01E01");
        assert_eq!(pokemon.episodes[1].id, "S01E02");
        assert_eq!(
            pokemon.episodes[1].stream_url,
            format!("{BASE_URL}7980-pokemon-the-origin/S01E02.mkv")
        );
        let rolling = series
            .iter()
            .find(|s| s.id.starts_with("10846-the-rolling-girls#S"))
            .expect("generic Rolling Girls series");
        assert_eq!(rolling.episodes.len(), 1);

        let links = worker_links(html, &base()).unwrap();
        let pokemon_title = crate::api::Title {
            id: 7980,
            name: "Pokemon: The Origin".into(),
            title_type: Some("anime".into()),
            ..Default::default()
        };
        let ep = |episode| crate::api::Episode {
            season: 1,
            episode,
            name: format!("{episode}. Bölüm"),
        };
        assert_eq!(
            dynamic_filename_in_links(&pokemon_title, &ep(2), &links).as_deref(),
            Some("7980-pokemon-the-origin/S01E02.mkv")
        );
        assert!(dynamic_filename_in_links(&pokemon_title, &ep(3), &links).is_none());
        let rolling_title = crate::api::Title {
            id: 10846,
            name: "The Rolling Girls".into(),
            ..Default::default()
        };
        assert_eq!(
            dynamic_filename_in_links(&rolling_title, &ep(1), &links).as_deref(),
            Some("10846-the-rolling-girls/S01E01.mkv")
        );
    }

    #[test]
    #[ignore]
    fn live_worker_dynamic_mapping_for_new_folders() {
        let html = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent(USER_AGENT)
            .build()
            .unwrap()
            .get(BASE_URL)
            .send()
            .unwrap()
            .text()
            .unwrap();
        let (series, count) = parse_catalog(&html, &base()).unwrap();
        assert!(count >= 61, "beklenen dinamik katalog, gelen {count}");
        assert!(series.iter().any(|s| s.id.starts_with("7980-")));
        assert!(series.iter().any(|s| s.id.starts_with("10846-")));

        let pokemon = crate::api::Title {
            id: 7980,
            name: "Pokemon: The Origin".into(),
            title_type: Some("anime".into()),
            ..Default::default()
        };
        let ep1 = crate::api::Episode {
            season: 1,
            episode: 1,
            name: "1. Bölüm".into(),
        };
        let fs = fansub_for_episode(&pokemon, &ep1).expect("dinamik Pokemon kaynağı");
        assert_eq!(fs.name, "VeilzonSubs");
        assert!(is_client_source(&fs));
        assert_eq!(fs.mirrors[0].quality.as_deref(), Some(STATIC_QUALITY));
        assert_eq!(
            fs.mirrors[0].url,
            format!("{BASE_URL}7980-pokemon-the-origin/S01E01.mkv")
        );

        let rolling = crate::api::Title {
            id: 10846,
            name: "The Rolling Girls".into(),
            title_type: Some("anime".into()),
            ..Default::default()
        };
        let fs = fansub_for_episode(&rolling, &ep1).expect("dinamik Rolling Girls kaynağı");
        assert!(fs.mirrors[0]
            .url
            .ends_with("/10846-the-rolling-girls/S01E01.mkv"));
    }

    #[test]
    fn stream_url_follows_base_without_caching_redirect() {
        let src = VeilzonSubs::new().unwrap();
        let ep = Episode {
            id: "S2-05".into(),
            title: "K-On!! 05".into(),
            number: Some(5),
            kind: EpisodeKind::Regular,
            stream_url: "S2-05.mkv".into(),
            audio: vec!["ja".into()],
            subtitles: vec!["tr".into()],
        };
        assert_eq!(
            src.stream_url(&ep).unwrap().as_str(),
            format!("{BASE_URL}S2-05.mkv")
        );
    }
}
