//! Bölüm indirme çekirdeği: streaming indirme, resume, kuyruk kalıcılığı.
//! API çözümleme Http katmanını kullanır; indirme ayrı streaming istemcidir
//! (büyük dosyayı RAM'e almaz). Duraklatma = iptal + `.part` üzerinden devam.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc, Arc,
};
use std::time::Instant;

pub(crate) const UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
pub(crate) const CHUNK: usize = 128 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Done,
    Error(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct DownloadRecord {
    pub id: String,
    /// Yerel oynatmada ilerleme/geçmiş kaydı için başlık kimliği.
    /// Eski kuyruk kayıtlarında 0'dır; izleme sırasında isimle çözülmeye çalışılır.
    pub title_id: u64,
    pub title: String,
    pub season: u64,
    pub episode: u64,
    /// Film indirmelerinde sezon/bölüm kodu gösterilmez.
    pub is_movie: bool,
    /// Bölüm adı (satır başlığı için).
    /// NOT: kalıcılık elde yazılır (save/load_queue); struct'ta `serde`
    /// derive'u olmadığı için `#[serde(default)]` yerine `load_queue`
    /// içindeki `unwrap_or("")` varsayılanı eski kayıtları karşılar.
    pub ep_name: String,
    pub fansub: String,
    pub quality: String,
    pub url: String,
    pub referer: Option<String>,
    pub dest: PathBuf,
    pub total: u64,
    pub have: u64,
    pub status: DownloadStatus,
    /// İndirme sırasında bilinen intro/outro planı (varsa). VeilzonSubs
    /// MKV'lerinde chapter'lar dosyanın içinde olduğu için bu alan boş
    /// kalabilir; oynatıcı chapter'lardan üretir.
    pub skip: Option<crate::skip::SkipPlan>,
}

#[derive(Clone, Debug, Default)]
pub struct RemoveOutcome {
    pub removed: Vec<String>,
    pub file_errors: Vec<String>,
    pub save_error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum DownloadEvent {
    Progress(u64, u64),
    Done,
    Cancelled,
    Error(String),
}

pub struct DownloadHandle {
    cancel: Arc<AtomicBool>,
}

impl DownloadHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub(crate) fn for_cancel(cancel: Arc<AtomicBool>) -> Self {
        Self { cancel }
    }
}

/// Dosya adı temizler: Türkçe korunur, ayırıcılar atılır, 100 karakter kap.
pub fn sanitize_filename(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ' | '(' | ')' | '[' | ']') {
                c
            } else {
                '_'
            }
        })
        .collect();
    out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    out = out.trim_matches(|c| c == '.' || c == ' ').to_string();
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&out.to_uppercase().as_str()) {
        out.push('_');
    }
    if out.is_empty() {
        out.push_str("video");
    }
    // Karakter sınırında UTF-8 bütünlüğünü koru.
    let mut end = out.len().min(100);
    while !out.is_char_boundary(end) {
        end -= 1;
    }
    out.truncate(end);
    out.trim_end_matches(['.', ' ']).to_string()
}

/// Bölüm dosya adı: `S01E02 - Ad [Fansub][1080p].mp4`.
#[allow(dead_code)] // Geriye dönük API; üretim yolu uzantıyı koruyan varyantı kullanır.
pub fn episode_filename(
    season: u64,
    episode: u64,
    ep_name: &str,
    fansub: &str,
    quality: &str,
) -> String {
    episode_filename_ext(season, episode, ep_name, fansub, quality, "mp4")
}

/// Uzantıyı koruyan dosya adı; doğrudan MKV kaynakları `.mkv` kalır.
pub fn episode_filename_ext(
    season: u64,
    episode: u64,
    ep_name: &str,
    fansub: &str,
    quality: &str,
    ext: &str,
) -> String {
    let ep = sanitize_filename(ep_name);
    let fs = sanitize_filename(fansub);
    let q = sanitize_filename(quality);
    format!("S{season:02}E{episode:02} - {ep} [{fs}][{q}].{ext}")
}

pub(crate) fn media_extension(url: &str) -> &'static str {
    let path = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if path.ends_with(".mkv") {
        "mkv"
    } else {
        "mp4"
    }
}

/// İndirme sırasında kullanılan geçici dosya: `video.mkv.part`.
pub fn part_path(dest: &Path) -> PathBuf {
    let ext = dest
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty())
        .unwrap_or("mp4");
    dest.with_extension(format!("{ext}.part"))
}

/// Resume başlığı (kalan bayt varsa).
pub fn range_header(have: u64) -> Option<String> {
    if have > 0 {
        Some(format!("bytes={have}-"))
    } else {
        None
    }
}

/// Hedef dizinde boş alan (bayt). Öğrenilemezse None.
#[allow(dead_code)] // İndirme öncesi disk kontrolü için; testle korunuyor.
pub fn free_space(path: &Path) -> Option<u64> {
    let anchor = if path.exists() {
        path.to_path_buf()
    } else {
        path.parent()?.to_path_buf()
    };
    let c = std::ffi::CString::new(anchor.to_string_lossy().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    (stat.f_bavail as u64).checked_mul(stat.f_frsize as u64)
}

fn build_client_for(_url: &str) -> Result<reqwest::blocking::Client, String> {
    Ok(crate::api::shared_blocking_client())
}

/// İndirmeyi başlatır (arka plan thread). `.part` varsa kaldığı yerden devam.
/// Dönüş: iptal kolu. Olaylar `tx` üzerinden akar.
pub fn start_download(
    url: &str,
    referer: Option<&str>,
    dest_final: &Path,
    tx: mpsc::Sender<DownloadEvent>,
    segs: usize,
) -> DownloadHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_r = cancel.clone();
    let url = url.to_string();
    let referer = referer.map(str::to_string);
    let dest_final = dest_final.to_path_buf();
    std::thread::spawn(move || {
        if let Some(parent) = dest_final.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                let _ = tx.send(DownloadEvent::Error("klasör oluşturulamadı".into()));
                return;
            }
        }
        let part = part_path(&dest_final);
        let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        let client = match build_client_for(&url) {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(DownloadEvent::Error(format!("istemci: {e}")));
                return;
            }
        };
        // Temiz başlangıç + yeterince büyük + aralıklı sunucu → çok bağlantı.
        // Başarısızlıkta kısmi .part silinir, tek-bağlantıya düşülür (bozulma yok).
        if have == 0 {
            if let Some(total) = crate::segmented::probe_len(&client, &url, referer.as_deref()) {
                if total >= crate::segmented::MIN_SEGMENTED_BYTES {
                    eprintln!("[DL] {} bağlantı: {total} bayt", segs.max(1));
                    let seg_tx = tx.clone();
                    let seg_progress = move |done: u64, tot: u64| {
                        let _ = seg_tx.send(DownloadEvent::Progress(done, tot));
                    };
                    match crate::segmented::download_segmented(
                        &client,
                        &url,
                        referer.as_deref(),
                        &part,
                        total,
                        segs.max(1),
                        &seg_progress,
                        &cancel_r,
                    ) {
                        Ok(()) => {
                            if std::fs::rename(&part, &dest_final).is_err() {
                                let _ = tx
                                    .send(DownloadEvent::Error("tamamlama (rename) hatası".into()));
                                return;
                            }
                            let _ = tx.send(DownloadEvent::Progress(total, total));
                            let _ = tx.send(DownloadEvent::Done);
                            return;
                        }
                        Err(e) => {
                            if cancel_r.load(Ordering::Relaxed) {
                                let _ = tx.send(DownloadEvent::Cancelled);
                                return;
                            }
                            eprintln!("[DL] parça başarısız, tekliye düşülüyor: {e}");
                            let _ = std::fs::remove_file(&part);
                        }
                    }
                }
            }
        }
        let mut req = client.get(&url).header("User-Agent", UA);
        if let Some(r) = &referer {
            req = req.header("Referer", r);
        }
        if let Some(range) = range_header(have) {
            req = req.header("Range", range);
        }
        let mut resp = match req.send() {
            Ok(r) => r,
            Err(e) => {
                let _ = tx.send(DownloadEvent::Error(format!("bağlantı: {e}")));
                return;
            }
        };
        // Sunucu aralığı yok saydıysa (200) baştan başla.
        let resume = resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
        if !(resp.status().is_success() || resume) {
            let _ = tx.send(DownloadEvent::Error(format!("HTTP {}", resp.status())));
            return;
        }
        let total = resp.content_length().unwrap_or(0);
        let total = if resume { total + have } else { have + total };
        let mut file = match std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(!resume)
            .append(resume)
            .open(&part)
        {
            Ok(f) => f,
            Err(e) => {
                let _ = tx.send(DownloadEvent::Error(format!("dosya: {e}")));
                return;
            }
        };
        let mut done = if resume { have } else { 0 };
        if !resume && have > 0 {
            done = 0;
        }
        let _ = tx.send(DownloadEvent::Progress(done, total));
        use std::io::{Read, Write};
        let mut buf = vec![0u8; CHUNK];
        let mut since_report: u64 = 0;
        loop {
            if cancel_r.load(Ordering::Relaxed) {
                let _ = tx.send(DownloadEvent::Cancelled);
                return;
            }
            match resp.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if file.write_all(&buf[..n]).is_err() {
                        let _ = tx.send(DownloadEvent::Error("yazma hatası (disk dolu?)".into()));
                        return;
                    }
                    done += n as u64;
                    since_report += n as u64;
                    if since_report >= CHUNK as u64 * 4 {
                        since_report = 0;
                        let _ = tx.send(DownloadEvent::Progress(done, total));
                    }
                }
                Err(e) => {
                    let _ = tx.send(DownloadEvent::Error(format!("ağ: {e}")));
                    return;
                }
            }
        }
        let _ = file.flush();
        drop(file);
        if std::fs::rename(&part, &dest_final).is_err() {
            let _ = tx.send(DownloadEvent::Error("tamamlama (rename) hatası".into()));
            return;
        }
        let _ = tx.send(DownloadEvent::Progress(done, total.max(done)));
        let _ = tx.send(DownloadEvent::Done);
    });
    DownloadHandle { cancel }
}

/// sibnet mp4 için oynatmayla aynı Referer kuralı.
pub fn sibnet_referer(mp4_url: &str) -> Option<String> {
    if !mp4_url.contains("video.sibnet.ru/v/") {
        return None;
    }
    let vid = mp4_url
        .split("/v/")
        .nth(1)
        .and_then(|s| s.split('/').nth(1))
        .map(|s| s.trim_end_matches(".mp4"))
        .unwrap_or("");
    Some(if vid.is_empty() {
        "https://video.sibnet.ru/".to_string()
    } else {
        format!("https://video.sibnet.ru/shell.php?videoid={vid}")
    })
}

/// Kayıt kurar (saf: alan yerleşimi testle kilitli).
/// `label` görünen kalite, `url` indirilen adres olmalıdır.
pub fn build_record(
    base_dir: &Path,
    title_id: u64,
    series: &str,
    ep: &crate::api::Episode,
    fs: &crate::api::FansubInfo,
    label: &str,
    url: &str,
    is_movie: bool,
) -> DownloadRecord {
    let label = if label.is_empty() {
        "en iyi".to_string()
    } else {
        label.to_string()
    };
    let ext = media_extension(url);
    let dest = if is_movie {
        base_dir
            .join(series)
            .join(format!("{} [{}].{ext}", series, sanitize_filename(&label)))
    } else {
        base_dir.join(series).join(episode_filename_ext(
            ep.season, ep.episode, &ep.name, &fs.name, &label, ext,
        ))
    };
    let id = if is_movie {
        format!("film:{title_id}:{}", fs.template_id)
    } else {
        format!(
            "{series}:S{:02}E{:02}:{}",
            ep.season, ep.episode, fs.template_id
        )
    };
    DownloadRecord {
        id,
        title_id,
        title: series.to_string(),
        season: ep.season,
        episode: ep.episode,
        is_movie,
        ep_name: ep.name.clone(),
        fansub: fs.name.clone(),
        quality: label,
        url: url.to_string(),
        referer: sibnet_referer(url),
        dest,
        total: 0,
        have: 0,
        status: DownloadStatus::Queued,
        skip: None,
    }
}
/// İlk çözülebilen ayna kazanır; hiçbiri olmazsa Err.
/// NOT: `resolve_mirror_quality` (etiket, url) sırasıyla döner.
/// Katı kip: istenen kalite yoksa üst kaliteye sessizce çıkılmaz, Err döner.
pub fn resolve_for_download(
    client: &crate::api::Client,
    base_dir: &Path,
    title_id: u64,
    series: &str,
    ep: &crate::api::Episode,
    fs: &crate::api::FansubInfo,
    quality: &str,
    is_movie: bool,
) -> Result<DownloadRecord, String> {
    // VeilzonSubs doğrudan MKV'dir; embed çözümleyiciye sokulmaz ve
    // kalite ölçümü yapılmaz. Kaynak her zaman 1080p'dir.
    if crate::veilzonsubs::is_client_source(fs) {
        let m = fs.mirrors.first().ok_or_else(|| "ayna yok".to_string())?;
        let actual = crate::api::Client::resolution_from_quality(m.quality.as_deref())
            .unwrap_or_else(|| crate::veilzonsubs::STATIC_QUALITY.to_string());
        if !crate::api::Client::quality_accepts(quality, &actual) {
            return Err(format!("{quality} bu kaynakta yok (bulunan: {actual})"));
        }
        return Ok(build_record(
            base_dir, title_id, series, ep, fs, &actual, &m.url, is_movie,
        ));
    }

    let mut last_err = "ayna yok".to_string();
    let mut unverified: Option<(String, String)> = None;
    for m in &fs.mirrors {
        let declared = crate::api::Client::resolution_from_quality(m.quality.as_deref());
        match client.resolve_mirror_quality_strict(&m.url, quality) {
            Ok((label, url)) => {
                let actual = if label.is_empty() {
                    declared.unwrap_or_default()
                } else {
                    label
                };
                if actual.is_empty() {
                    // Tau dışı hostlar (sibnet/streamtape/vudeo) çoğu zaman
                    // çözünürlük etiketi vermez. İndirmeyi tamamen engelleme;
                    // yanlış "1080p" yazmak yerine doğrulanamadı olarak işaretle.
                    if quality != "best" {
                        unverified.get_or_insert_with(|| (m.host.clone(), url));
                        continue;
                    }
                }
                if !crate::api::Client::quality_accepts(quality, &actual) {
                    last_err = if actual.is_empty() {
                        format!("{quality} bu aynada doğrulanamıyor ({})", m.host)
                    } else {
                        format!("{quality} bu aynada yok (bulunan: {actual})")
                    };
                    continue;
                }
                return Ok(build_record(
                    base_dir, title_id, series, ep, fs, &actual, &url, is_movie,
                ));
            }
            Err(e) => last_err = e,
        }
    }
    if let Some((host, url)) = unverified {
        eprintln!(
            "[DL] {host} kalitesi doğrulanamadı; dosya 'doğrulanamadı' etiketiyle indirilecek"
        );
        return Ok(build_record(
            base_dir,
            title_id,
            series,
            ep,
            fs,
            "doğrulanamadı",
            &url,
            is_movie,
        ));
    }
    Err(last_err)
}

/// Kuyruk kalıcılığı (JSON). Yol uygulamadan verilir (test edilebilirlik).
pub fn save_queue(path: &Path, items: &[DownloadRecord]) -> Result<(), String> {
    let v: Vec<serde_json::Value> = items
        .iter()
        .map(|r| {
            let status = match &r.status {
                DownloadStatus::Queued => "queued".to_string(),
                DownloadStatus::Downloading => "downloading".to_string(),
                DownloadStatus::Paused => "paused".to_string(),
                DownloadStatus::Done => "done".to_string(),
                DownloadStatus::Error(e) => format!("error:{e}"),
            };
            serde_json::json!({
                "id": r.id, "title_id": r.title_id,
                "title": r.title, "season": r.season, "episode": r.episode,
                "is_movie": r.is_movie, "ep_name": r.ep_name,
                "fansub": r.fansub, "quality": r.quality, "url": r.url,
                "referer": r.referer, "dest": r.dest.to_string_lossy(),
                "total": r.total, "have": r.have, "status": status,
                "skip": r.skip,
            })
        })
        .collect();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(
        path,
        serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

pub fn load_queue(path: &Path) -> Vec<DownloadRecord> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_slice::<Vec<serde_json::Value>>(&bytes) else {
        return Vec::new();
    };
    v.iter()
        .filter_map(|r| {
            let status = match r["status"].as_str().unwrap_or("queued") {
                "done" => DownloadStatus::Done,
                "paused" => DownloadStatus::Paused,
                s if s.starts_with("error:") => {
                    DownloadStatus::Error(s.trim_start_matches("error:").to_string())
                }
                _ => DownloadStatus::Queued,
            };
            // Yarım kalan indirme kuyruğa döner (devam eder).
            let status = match status {
                DownloadStatus::Downloading => DownloadStatus::Queued,
                s => s,
            };
            // Eski bozuk kayıt: kalite alanına URL kaçmışsa temizle.
            let mut quality = r["quality"].as_str().unwrap_or("").to_string();
            if quality.contains("://") {
                quality = "en iyi".to_string();
            }
            Some(DownloadRecord {
                id: r["id"].as_str().unwrap_or("").to_string(),
                title_id: r["title_id"].as_u64().unwrap_or(0),
                title: r["title"].as_str().unwrap_or("").to_string(),
                season: r["season"].as_u64().unwrap_or(0),
                episode: r["episode"].as_u64().unwrap_or(0),
                is_movie: r["is_movie"].as_bool().unwrap_or_else(|| {
                    r["id"]
                        .as_str()
                        .map(|id| id.starts_with("film:"))
                        .unwrap_or(false)
                }),
                ep_name: r["ep_name"].as_str().unwrap_or("").to_string(),
                fansub: r["fansub"].as_str().unwrap_or("").to_string(),
                quality,
                url: r["url"].as_str().unwrap_or("").to_string(),
                referer: r["referer"].as_str().map(str::to_string),
                dest: PathBuf::from(r["dest"].as_str().unwrap_or("")),
                total: r["total"].as_u64().unwrap_or(0),
                have: r["have"].as_u64().unwrap_or(0),
                status,
                skip: serde_json::from_value(r["skip"].clone()).ok().flatten(),
            })
        })
        .collect()
}

/// Bayt gösterimi (B/KB/MB/GB).
pub fn fmt_bytes(n: u64) -> String {
    const KB: f64 = 1024.0;
    let f = n as f64;
    if f < KB {
        format!("{n} B")
    } else if f < KB * KB {
        format!("{:.1} KB", f / KB)
    } else if f < KB * KB * KB {
        format!("{:.1} MB", f / (KB * KB))
    } else {
        format!("{:.2} GB", f / (KB * KB * KB))
    }
}

/// Uygulama veri dizini (`~/.local/share/animecix`).
pub fn app_data_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".local/share/animecix")
}

pub fn queue_file_path() -> PathBuf {
    app_data_dir().join("downloads.json")
}

/// Varsayılan indirme klasörü (Videolar/Animecix, yoksa ~/Videos/Animecix).
pub fn default_download_dir() -> PathBuf {
    let base = glib::user_special_dir(glib::UserDirectory::Videos)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string()))
                .join("Videos")
        });
    base.join("Animecix")
}

/// Arayüz olayları (pompa arayüze taşır).
#[derive(Clone, Debug)]
pub enum UiEvent {
    Tick,
    /// Yapısal kir (ekle/duraklat/devam/kaldır/başla/bit/hata): sayfa yeniden kurulur.
    Changed,
}

/// Aynı anda en fazla kaç bölüm indirilir (1-32). Dosya-başı bağlantı
/// sayısıyla çarpılır; host başına ≤6 soket için segmentler buna göre küçülür.
pub(crate) fn effective_segments(max_parallel: usize) -> usize {
    match max_parallel.max(1) {
        1 => 6,
        2 => 2,
        3 => 2,
        _ => 1,
    }
}

/// Kalan süreyi (saniye, yukarı yuvarlanmış) hesaplar.
/// Toplam/bayt/hız geçersizse `None` döner.
pub fn eta_seconds(have: u64, total: u64, speed_bps: f64) -> Option<u64> {
    if total <= have || !speed_bps.is_finite() || speed_bps <= 0.0 {
        return None;
    }
    let secs = ((total - have) as f64 / speed_bps).ceil();
    if !secs.is_finite() || secs <= 0.0 {
        return None;
    }
    Some(secs.min(u64::MAX as f64) as u64)
}

const RATE_MIN_DT_SECS: f64 = 0.25;
const RATE_MAX_GAP_SECS: f64 = 5.0;
const RATE_EMA_ALPHA: f64 = 0.35;

/// İndirme başına anlık hızı yumuşatan (EMA) küçük örnekleyici.
#[derive(Debug, Default)]
struct RateTracker {
    last_have: u64,
    last_sample: Option<Instant>,
    bps: f64,
}

impl RateTracker {
    fn observe(&mut self, have: u64, now: Instant) {
        let Some(prev) = self.last_sample else {
            self.last_have = have;
            self.last_sample = Some(now);
            return;
        };
        let dt = now.saturating_duration_since(prev).as_secs_f64();
        if have < self.last_have || dt >= RATE_MAX_GAP_SECS {
            self.last_have = have;
            self.last_sample = Some(now);
            self.bps = 0.0;
            return;
        }
        if dt < RATE_MIN_DT_SECS {
            return;
        }
        self.sample_dt(have, dt);
        self.last_sample = Some(now);
    }

    /// `observe`'in saf hesaplama kısmı (birim testleri için).
    fn sample_dt(&mut self, have: u64, dt: f64) {
        let delta = have.saturating_sub(self.last_have) as f64;
        self.last_have = have;
        if delta > 0.0 && dt > 0.0 {
            let inst = delta / dt;
            self.bps = if self.bps <= 0.0 {
                inst
            } else {
                self.bps * (1.0 - RATE_EMA_ALPHA) + inst * RATE_EMA_ALPHA
            };
        } else if self.bps > 0.0 {
            self.bps *= 1.0 - RATE_EMA_ALPHA;
        }
    }
}

/// Paralel (ayarlanabilir, 1-32 işçi) indirme yöneticisi. Klonlanabilir (paylaşımlı iç durum).
#[derive(Clone)]
pub struct DownloadManager {
    inner: Arc<ManagerInner>,
}

struct ManagerInner {
    queue: std::sync::Mutex<Vec<DownloadRecord>>,
    handles: std::sync::Mutex<std::collections::HashMap<String, DownloadHandle>>,
    /// Aktif indirmelerin hız örnekleri (ETA hesabı için).
    rates: std::sync::Mutex<HashMap<String, RateTracker>>,
    /// O an çalışan işçi sayısı (üst sınır: max_parallel).
    active: AtomicUsize,
    max_parallel: AtomicUsize,
    queue_path: PathBuf,
    ui_tx: mpsc::Sender<UiEvent>,
}

impl DownloadManager {
    /// Kuyruğu diskten yükler. `ui_tx` pompa kanalına bağlanır.
    pub fn new(queue_path: PathBuf, ui_tx: mpsc::Sender<UiEvent>) -> Self {
        let mut items = load_queue(&queue_path);
        // Yarım kalanların konumunu .part'tan tazele.
        for r in &mut items {
            if !matches!(r.status, DownloadStatus::Done) {
                let part = part_path(&r.dest);
                r.have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            }
        }
        let m = Self {
            inner: Arc::new(ManagerInner {
                queue: std::sync::Mutex::new(items),
                handles: std::sync::Mutex::new(std::collections::HashMap::new()),
                rates: std::sync::Mutex::new(HashMap::new()),
                active: AtomicUsize::new(0),
                max_parallel: AtomicUsize::new(1),
                queue_path,
                ui_tx,
            }),
        };
        m.save();
        m
    }

    fn save(&self) {
        if let Ok(q) = self.inner.queue.lock() {
            let _ = save_queue(&self.inner.queue_path, &q);
        }
    }

    fn emit(&self, ev: UiEvent) {
        let _ = self.inner.ui_tx.send(ev);
    }

    pub fn snapshot(&self) -> Vec<DownloadRecord> {
        self.inner
            .queue
            .lock()
            .map(|q| q.clone())
            .unwrap_or_default()
    }

    fn contains(&self, id: &str) -> bool {
        self.inner
            .queue
            .lock()
            .map(|q| q.iter().any(|r| r.id == id))
            .unwrap_or(false)
    }

    fn clear_rate(&self, id: &str) {
        if let Ok(mut rates) = self.inner.rates.lock() {
            rates.remove(id);
        }
    }

    /// Aktif bir indirmenin tahmini kalan süresi (saniye). Yalnızca
    /// `Downloading` durumunda, boyut ve hız biliniyorsa `Some` döner.
    pub fn eta_secs(&self, id: &str) -> Option<u64> {
        let (have, total) = {
            let q = self.inner.queue.lock().ok()?;
            let rec = q.iter().find(|r| r.id == id)?;
            if !matches!(rec.status, DownloadStatus::Downloading) || rec.total == 0 {
                return None;
            }
            (rec.have, rec.total)
        };
        let bps = self
            .inner
            .rates
            .lock()
            .ok()
            .and_then(|rates| rates.get(id).map(|t| t.bps))
            .unwrap_or(0.0);
        eta_seconds(have, total, bps)
    }

    /// Kuyruğu ve çalışan indirmeleri bırakır; veri sıfırlamada kullanılır.
    pub fn clear(&self) {
        if let Ok(handles) = self.inner.handles.lock() {
            for handle in handles.values() {
                handle.cancel();
            }
        }
        if let Ok(mut queue) = self.inner.queue.lock() {
            queue.clear();
        }
        if let Ok(mut handles) = self.inner.handles.lock() {
            handles.clear();
        }
        if let Ok(mut rates) = self.inner.rates.lock() {
            rates.clear();
        }
        let _ = std::fs::remove_file(&self.inner.queue_path);
        self.emit(UiEvent::Changed);
    }

    /// Kuyruğa ekler (aynı hedef zaten sıradaysa tekrar eklemez).
    pub fn enqueue(&self, mut rec: DownloadRecord, _quiet: bool) {
        let mut q = match self.inner.queue.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let dup = q.iter().any(|r| {
            r.dest == rec.dest
                && !matches!(r.status, DownloadStatus::Done | DownloadStatus::Error(_))
        });
        if dup {
            return;
        }
        rec.status = DownloadStatus::Queued;
        rec.have = std::fs::metadata(part_path(&rec.dest))
            .map(|m| m.len())
            .unwrap_or(0);
        q.push(rec);
        drop(q);
        self.save();
        self.emit(UiEvent::Changed);
        self.ensure_worker();
    }

    /// Duraklatır (`.part` kalır, devam eder).
    pub fn pause(&self, id: &str) {
        if let Ok(h) = self.inner.handles.lock() {
            if let Some(handle) = h.get(id) {
                handle.cancel();
            }
        }
        if let Ok(mut q) = self.inner.queue.lock() {
            if let Some(r) = q.iter_mut().find(|r| r.id == id) {
                if matches!(
                    r.status,
                    DownloadStatus::Downloading | DownloadStatus::Queued
                ) {
                    r.status = DownloadStatus::Paused;
                }
            }
        }
        self.clear_rate(id);
        self.save();
        self.emit(UiEvent::Changed);
    }

    /// Devam ettirir.
    pub fn resume(&self, id: &str) {
        if let Ok(mut q) = self.inner.queue.lock() {
            if let Some(r) = q.iter_mut().find(|r| r.id == id) {
                if matches!(r.status, DownloadStatus::Paused | DownloadStatus::Error(_)) {
                    r.status = DownloadStatus::Queued;
                }
            }
        }
        self.clear_rate(id);
        self.save();
        self.emit(UiEvent::Changed);
        self.ensure_worker();
    }

    /// Kayıttan kaldırır (bitmemişse `.part`/aria artıkları silinir, bitmiş dosya korunur).
    pub fn remove(&self, id: &str) {
        self.remove_many(&[id.to_string()], false);
    }

    /// Birden çok kaydı tek yazma/tek olayla kaldırır. `delete_files`
    /// true ise tamamlanmış video dosyaları da silinir.
    pub fn remove_many(&self, ids: &[String], delete_files: bool) -> RemoveOutcome {
        let wanted: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
        let removed: Vec<DownloadRecord>;
        {
            let mut q = match self.inner.queue.lock() {
                Ok(q) => q,
                Err(_) => {
                    return RemoveOutcome {
                        removed: Vec::new(),
                        file_errors: Vec::new(),
                        save_error: Some("kuyruk kilidi alınamadı".into()),
                    }
                }
            };
            let (kept, gone): (Vec<_>, Vec<_>) = q
                .iter()
                .cloned()
                .partition(|r| !wanted.contains(r.id.as_str()));
            if let Err(e) = save_queue(&self.inner.queue_path, &kept) {
                return RemoveOutcome {
                    removed: Vec::new(),
                    file_errors: Vec::new(),
                    save_error: Some(e),
                };
            }
            *q = kept;
            removed = gone;
        }
        {
            let Ok(mut handles) = self.inner.handles.lock() else {
                return RemoveOutcome {
                    removed: removed.iter().map(|r| r.id.clone()).collect(),
                    file_errors: Vec::new(),
                    save_error: Some("işlem kilidi alınamadı".into()),
                };
            };
            for r in &removed {
                if let Some(h) = handles.get(&r.id) {
                    h.cancel();
                }
                handles.remove(&r.id);
            }
        }
        if let Ok(mut rates) = self.inner.rates.lock() {
            for r in &removed {
                rates.remove(&r.id);
            }
        }
        let mut file_errors = Vec::new();
        for r in &removed {
            let mut paths = vec![part_path(&r.dest)];
            let ctl = PathBuf::from(format!("{}.aria2", r.dest.display()));
            if ctl.exists() {
                paths.push(ctl);
                paths.push(r.dest.clone());
            }
            if delete_files && matches!(r.status, DownloadStatus::Done) {
                paths.push(r.dest.clone());
            }
            for path in paths {
                if let Err(e) = std::fs::remove_file(&path) {
                    if e.kind() != std::io::ErrorKind::NotFound {
                        file_errors.push(format!("{}: {e}", path.display()));
                    }
                }
            }
        }
        self.emit(UiEvent::Changed);
        RemoveOutcome {
            removed: removed.iter().map(|r| r.id.clone()).collect(),
            file_errors,
            save_error: None,
        }
    }

    /// İndirme sonrası bulunan skip planını kaydeder; satırları yeniden
    /// çizmez, yalnız kuyruk dosyasını günceller.
    pub fn set_skip(&self, id: &str, skip: crate::skip::SkipPlan) {
        let mut changed = false;
        if let Ok(mut q) = self.inner.queue.lock() {
            if let Some(r) = q.iter_mut().find(|r| r.id == id) {
                if r.skip.as_ref() != Some(&skip) {
                    r.skip = Some(skip);
                    changed = true;
                }
            }
        }
        if changed {
            self.save();
        }
    }

    fn set_status(&self, id: &str, status: DownloadStatus) {
        let active = matches!(status, DownloadStatus::Downloading);
        if let Ok(mut q) = self.inner.queue.lock() {
            if let Some(r) = q.iter_mut().find(|r| r.id == id) {
                r.status = status;
            }
        }
        if !active {
            self.clear_rate(id);
        }
    }

    fn set_progress(&self, id: &str, have: u64, total: u64) {
        let active = if let Ok(mut q) = self.inner.queue.lock() {
            if let Some(r) = q.iter_mut().find(|r| r.id == id) {
                r.have = have;
                if total > 0 {
                    r.total = total;
                }
                matches!(r.status, DownloadStatus::Downloading)
            } else {
                false
            }
        } else {
            false
        };
        if active {
            if let Ok(mut rates) = self.inner.rates.lock() {
                rates
                    .entry(id.to_string())
                    .or_default()
                    .observe(have, Instant::now());
            }
        }
    }

    /// Paralellik üst sınırını günceller (1-32). Artırım bekleyen işleri
    /// hemen başlatır; azaltım devam edenleri bölmez, yeni alımı kısar.
    pub fn set_max_parallel(&self, n: usize) {
        self.inner
            .max_parallel
            .store(n.clamp(1, 32), Ordering::SeqCst);
        self.ensure_worker();
    }

    pub fn max_parallel(&self) -> usize {
        self.inner.max_parallel.load(Ordering::SeqCst).clamp(1, 32)
    }

    fn ensure_worker(&self) {
        // Üst sınıra kadar izin ver; her izin ya işçiye dönüşür ya iade edilir.
        // Azaltımda aktifler bitirir, yeni alım kısılır (preempt yok).
        loop {
            let max = self.max_parallel();
            let prev = self.inner.active.fetch_add(1, Ordering::SeqCst);
            if prev >= max {
                self.inner.active.fetch_sub(1, Ordering::SeqCst);
                return;
            }
            let job = this_claim(&self.inner);
            match job {
                Some(rec) => {
                    let this = self.clone();
                    std::thread::spawn(move || {
                        this.run_job(rec);
                    });
                }
                None => {
                    self.inner.active.fetch_sub(1, Ordering::SeqCst);
                    return;
                }
            }
        }
    }

    /// Tek iş: indir, olayları işle, sayacı düşür, bekleyen varsa devam et.
    fn run_job(&self, rec: DownloadRecord) {
        // Kademeli başlatma: aynı saniyedeki SYN/TLS yığınını dağıt
        // (leaky-bucket kısıtlaması tetiklenmesin). İlk iş beklemez.
        let sibs = self
            .inner
            .active
            .load(Ordering::SeqCst)
            .saturating_sub(1)
            .min(3);
        if sibs > 0 {
            std::thread::sleep(std::time::Duration::from_secs(2 * sibs as u64));
        }
        // Bekleme sırasında kullanıcı sildiyse dosya oluşturma.
        if !self.contains(&rec.id) {
            return;
        }
        let segs = effective_segments(self.max_parallel());
        let this = self.clone();
        {
            let mut last_tick = std::time::Instant::now();
            let mut tick = |force: bool| {
                if force || last_tick.elapsed() >= std::time::Duration::from_secs(1) {
                    last_tick = std::time::Instant::now();
                    this.emit(UiEvent::Tick);
                }
            };
            this.save();
            this.emit(UiEvent::Changed);
            let (tx, rx) = mpsc::channel();
            // aria2c varsa çok bağlantı, yoksa iç motor (imza/olay sözleşmesi aynı).
            let handle = if crate::aria::find_aria2c().is_some() {
                crate::aria::start_download_aria(
                    &rec.url,
                    rec.referer.as_deref(),
                    &rec.dest,
                    tx,
                    segs as u32,
                )
            } else {
                start_download(&rec.url, rec.referer.as_deref(), &rec.dest, tx, segs)
            };
            // Silme, handle kurulmadan önce geldiyse hemen iptal et.
            if !this.contains(&rec.id) {
                handle.cancel();
                return;
            }
            if let Ok(mut h) = this.inner.handles.lock() {
                h.insert(rec.id.clone(), handle);
            }
            if !this.contains(&rec.id) {
                if let Ok(mut h) = this.inner.handles.lock() {
                    if let Some(handle) = h.remove(&rec.id) {
                        handle.cancel();
                    }
                }
                return;
            }
            for ev in rx.iter() {
                match ev {
                    DownloadEvent::Progress(a, b) => {
                        this.set_progress(&rec.id, a, b);
                        tick(false);
                    }
                    DownloadEvent::Done => {
                        this.set_status(&rec.id, DownloadStatus::Done);
                        this.set_progress(&rec.id, rec.total.max(1), rec.total.max(1));
                        // Gerçek boyutu diskten al.
                        if let Ok(m) = std::fs::metadata(&rec.dest) {
                            let len = m.len();
                            this.set_progress(&rec.id, len, len);
                        }
                        this.save();
                        this.emit(UiEvent::Changed);
                        break;
                    }
                    DownloadEvent::Cancelled => {
                        this.set_progress(
                            &rec.id,
                            std::fs::metadata(part_path(&rec.dest))
                                .map(|m| m.len())
                                .unwrap_or(0),
                            rec.total,
                        );
                        this.set_status(&rec.id, DownloadStatus::Paused);
                        this.save();
                        this.emit(UiEvent::Changed);
                        break;
                    }
                    DownloadEvent::Error(e) => {
                        this.set_status(&rec.id, DownloadStatus::Error(e.clone()));
                        this.save();
                        this.emit(UiEvent::Changed);
                        break;
                    }
                }
            }
            if let Ok(mut h) = this.inner.handles.lock() {
                h.remove(&rec.id);
            }
        }
        this.inner.active.fetch_sub(1, Ordering::SeqCst);
        // Yarış: kuyruk kapanıştan sonra dolduysa yeniden başlat.
        let pending = this
            .inner
            .queue
            .lock()
            .map(|q| q.iter().any(|r| matches!(r.status, DownloadStatus::Queued)))
            .unwrap_or(false);
        if pending {
            this.ensure_worker();
        }
    }
}

/// Kuyruktan ilk bekleyeni alıp İndiriliyor'a geçirir (atomik talep).
fn this_claim(inner: &ManagerInner) -> Option<DownloadRecord> {
    inner
        .queue
        .lock()
        .map(|mut q| {
            q.iter_mut()
                .find(|r| matches!(r.status, DownloadStatus::Queued))
                .map(|r| {
                    r.status = DownloadStatus::Downloading;
                    r.clone()
                })
        })
        .unwrap_or(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_filename_keeps_turkish_drops_separators() {
        assert_eq!(
            sanitize_filename("Gün Batımı: Bölüm/1?"),
            "Gün Batımı_ Bölüm_1_"
        );
        assert_eq!(
            sanitize_filename("Kaoru Hana wa Rin to Saku"),
            "Kaoru Hana wa Rin to Saku"
        );
        assert_eq!(sanitize_filename("CON"), "CON_");
        assert_eq!(sanitize_filename("..."), "video");
        assert_eq!(sanitize_filename(""), "video");
        let long = "a".repeat(200);
        assert!(sanitize_filename(&long).len() <= 100);
        assert_eq!(
            episode_filename(1, 7, "Gün Batımı", "RaionSubs", "1080p"),
            "S01E07 - Gün Batımı [RaionSubs][1080p].mp4"
        );
    }

    fn test_ep() -> crate::api::Episode {
        crate::api::Episode {
            season: 1,
            episode: 2,
            name: "Bölüm".into(),
        }
    }

    fn test_fs() -> crate::api::FansubInfo {
        crate::api::FansubInfo {
            template_id: 7,
            name: "FS".into(),
            rating: 9.0,
            total_votes: 0,
            language: "tr".into(),
            approved_only: true,
            mirror_count: 1,
            hosts: Vec::new(),
            mirrors: Vec::new(),
        }
    }

    #[test]
    fn build_record_field_placement_regression() {
        // Regresyon: (etiket, url) sırası karışırsa kaliteye URL, url'ye
        // etiket düşer ve indirme "builder error" verir.
        let r = build_record(
            Path::new("/tmp/x"),
            1,
            "Dizi",
            &test_ep(),
            &test_fs(),
            "1080p",
            "https://cdn/v.mp4",
            false,
        );
        assert_eq!(r.quality, "1080p", "kalite etikettir: {}", r.quality);
        assert_eq!(r.url, "https://cdn/v.mp4", "url adrestir: {}", r.url);
        assert!(
            r.dest.to_string_lossy().ends_with("[1080p].mp4"),
            "dosya adı: {}",
            r.dest.display()
        );
        let r2 = build_record(
            Path::new("/tmp/x"),
            1,
            "Dizi",
            &test_ep(),
            &test_fs(),
            "",
            "https://cdn/v.mp4",
            false,
        );
        assert_eq!(r2.quality, "en iyi");
        assert_eq!(r2.url, "https://cdn/v.mp4");
    }

    #[test]
    fn mkv_source_keeps_mkv_filename_and_part() {
        let dir = Path::new("/tmp/x");
        let r = build_record(
            dir,
            1,
            "Dizi",
            &test_ep(),
            &test_fs(),
            "1080p",
            "https://cdn/S1-OVA.mkv",
            false,
        );
        assert!(
            r.dest.to_string_lossy().ends_with("[1080p].mkv"),
            "mkv uzantısı korunmalı: {}",
            r.dest.display()
        );
        assert_eq!(
            part_path(&r.dest),
            dir.join("Dizi/S01E02 - Bölüm [FS][1080p].mkv.part")
        );
    }

    #[test]
    fn direct_veilzon_download_needs_no_embed_resolution() {
        let title = crate::api::Title {
            id: crate::veilzonsubs::KON_ANIMECIX_ID,
            name: "K-On!".into(),
            title_type: Some("anime".into()),
            ..Default::default()
        };
        let ep = crate::api::Episode {
            season: 1,
            episode: 14,
            name: "Ova Bölüm".into(),
        };
        let fs = crate::veilzonsubs::fansub_for_episode(&title, &ep).expect("K-On OVA kaynağı");
        let rec = resolve_for_download(
            &crate::api::Client::new(),
            Path::new("/tmp/x"),
            title.id,
            "K-On",
            &ep,
            &fs,
            "1080p",
            false,
        )
        .expect("doğrudan kaynak çözülmeli");
        assert_eq!(rec.quality, "1080p");
        assert!(rec.url.ends_with("/S1-OVA.mkv"), "url: {}", rec.url);
        assert!(rec.dest.to_string_lossy().ends_with(".mkv"));

        let err = resolve_for_download(
            &crate::api::Client::new(),
            Path::new("/tmp/x"),
            title.id,
            "K-On",
            &ep,
            &fs,
            "720p",
            false,
        )
        .expect_err("1080p kaynak 720p isteğine sessizce düşmemeli");
        assert!(err.contains("1080p"), "hata: {err}");
    }

    #[test]
    fn unverifiable_mirror_downloads_with_honest_label() {
        let fs = crate::api::FansubInfo {
            template_id: 42,
            name: "Bilinmeyen".into(),
            rating: 0.0,
            total_votes: 0,
            language: "tr".into(),
            approved_only: true,
            mirror_count: 1,
            hosts: vec!["veilzonsubs".into()],
            mirrors: vec![crate::api::FansubMirror {
                id: 1,
                host: "veilzonsubs".into(),
                url: format!("{}S2-01.mkv", crate::veilzonsubs::BASE_URL),
                quality: None,
                approved: true,
            }],
        };
        let rec = resolve_for_download(
            &crate::api::Client::new(),
            Path::new("/tmp/x"),
            crate::veilzonsubs::KON_ANIMECIX_ID,
            "K-On",
            &test_ep(),
            &fs,
            "1080p",
            false,
        )
        .expect("doğrulanamayan ayna yine indirilebilmeli");
        assert_eq!(rec.quality, "doğrulanamadı");
        assert_ne!(rec.quality, "1080p", "yanlış kalite etiketi yazılmamalı");
        assert!(rec.dest.to_string_lossy().ends_with("[doğrulanamadı].mkv"));
    }

    #[test]
    fn build_record_fills_ep_name() {
        let r = build_record(
            Path::new("/tmp/x"),
            1,
            "Dizi",
            &test_ep(),
            &test_fs(),
            "1080p",
            "https://cdn/v.mp4",
            false,
        );
        assert_eq!(r.ep_name, "Bölüm", "bölüm adı ep.name'den gelmeli");
    }

    #[test]
    fn movie_record_has_no_season_code() {
        let r = build_record(
            Path::new("/tmp/x"),
            7,
            "Film",
            &test_ep(),
            &test_fs(),
            "1080p",
            "https://cdn/v.mp4",
            true,
        );
        assert!(r.is_movie);
        assert_eq!(r.id, "film:7:7");
        assert!(
            !r.dest.to_string_lossy().contains("S01E01"),
            "film dosya adında sezon kodu olmamalı: {}",
            r.dest.display()
        );
        assert_eq!(
            r.dest.file_name().and_then(|s| s.to_str()),
            Some("Film [1080p].mp4")
        );
    }

    #[test]
    fn queue_roundtrip_keeps_ep_name() {
        let dir = std::env::temp_dir().join("animecix-dl-epname");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("downloads.json");
        let mut rec = test_record("e1", dir.join("v.mp4"));
        rec.ep_name = "Gün Batımı".to_string();
        save_queue(&path, &[rec]).expect("kayıt");
        let back = load_queue(&path);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].ep_name, "Gün Batımı");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn queue_roundtrip_keeps_skip_plan() {
        let dir = std::env::temp_dir().join("animecix-dl-skip");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("downloads.json");
        let mut rec = test_record("e2", dir.join("v.mkv"));
        rec.skip = Some(crate::skip::SkipPlan {
            times: crate::api::SkipTimes {
                op_start: Some(90.0),
                op_end: Some(180.0),
                ed_start: Some(1329.0),
                ed_end: Some(1420.0),
            },
            music_op: Some("🎵 Açılış".into()),
            music_ed: None,
            song_url: None,
            source: "MKV bölümleri".into(),
        });
        save_queue(&path, &[rec]).expect("kayıt");
        let back = load_queue(&path);
        assert_eq!(back.len(), 1);
        let skip = back[0].skip.as_ref().expect("skip korunmalı");
        assert_eq!(skip.times.op_start, Some(90.0));
        assert_eq!(skip.times.ed_end, Some(1420.0));
        assert_eq!(skip.music_op.as_deref(), Some("🎵 Açılış"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_empties_queue_and_removes_file() {
        let dir = std::env::temp_dir().join("animecix-dl-clear");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("downloads.json");
        save_queue(&path, &[test_record("a", dir.join("a.mp4"))]).unwrap();
        let (tx, _rx) = mpsc::channel();
        let manager = DownloadManager::new(path.clone(), tx);
        assert_eq!(manager.snapshot().len(), 1);
        manager.clear();
        assert!(manager.snapshot().is_empty());
        assert!(!path.exists(), "kuyruk dosyası da silinmeli");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_queue_legacy_without_ep_name_defaults_empty() {
        // ep_name alanı yokken yazılmış eski downloads.json sorunsuz açılmalı.
        let dir = std::env::temp_dir().join("animecix-dl-legacy");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("q.json"),
            r#"[{"id":"a","title":"T","season":1,"episode":7,"fansub":"F","quality":"1080p","url":"https://cdn/v.mp4","referer":null,"dest":"/tmp/x.mp4","total":10,"have":3,"status":"queued"}]"#,
        )
        .unwrap();
        let back = load_queue(&dir.join("q.json"));
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].ep_name, "", "eski kayıt boş bölüm adıyla açılmalı");
        assert_eq!(back[0].episode, 7);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_queue_sanitizes_poisoned_quality() {
        let dir = std::env::temp_dir().join("animecix-dl-poison");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("q.json"),
            r#"[{"id":"a","title":"T","season":1,"episode":1,"fansub":"F","quality":"https://cdn/v.mp4","url":"1080p","referer":null,"dest":"/tmp/x.mp4","total":0,"have":0,"status":"error:x"}]"#,
        )
        .unwrap();
        let back = load_queue(&dir.join("q.json"));
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].quality, "en iyi", "zehirli kalite temizlenmeli");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sibnet_referer_shapes() {
        assert_eq!(
            sibnet_referer("https://video.sibnet.ru/v/abc123/1.mp4").as_deref(),
            Some("https://video.sibnet.ru/shell.php?videoid=1")
        );
        assert!(sibnet_referer("https://ornek/v.mp4").is_none());
    }

    #[test]
    fn fmt_bytes_shapes() {
        assert_eq!(fmt_bytes(0), "0 B");
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(1536), "1.5 KB");
        assert_eq!(fmt_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(fmt_bytes(3 * 1024 * 1024 * 1024), "3.00 GB");
    }

    #[test]
    fn range_header_shapes() {
        assert_eq!(range_header(0), None);
        assert_eq!(range_header(12345).as_deref(), Some("bytes=12345-"));
    }

    #[test]
    fn free_space_tmp_is_sane() {
        let f = free_space(Path::new("/tmp")).expect("/tmp ölçülebilmeli");
        assert!(f > 1024 * 1024, "anlamsız boş alan: {f}");
    }

    #[test]
    fn queue_roundtrip() {
        let dir = std::env::temp_dir().join("animecix-dl-test");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("downloads.json");
        let rec = DownloadRecord {
            id: "t1".into(),
            title_id: 42,
            title: "Frieren".into(),
            season: 1,
            episode: 7,
            is_movie: true,
            ep_name: "Gün Batımı".into(),
            fansub: "Raion".into(),
            quality: "1080p".into(),
            url: "https://ornek/v.mp4".into(),
            referer: None,
            dest: dir.join("v.mp4"),
            total: 100,
            have: 40,
            status: DownloadStatus::Downloading,
            skip: None,
        };
        save_queue(&path, &[rec]).expect("kayıt");
        let back = load_queue(&path);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].episode, 7);
        assert_eq!(back[0].title_id, 42, "başlık kimliği korunmalı");
        assert!(back[0].is_movie, "film bayrağı kuyrukta korunmalı");
        // Eski film kayıtlarında alan yoksa kimlikten çıkarılır.
        let legacy = serde_json::json!([{
            "id": "film:7:1080p", "title_id": 7, "title": "Film",
            "season": 1, "episode": 1, "ep_name": "Film",
            "fansub": "", "quality": "1080p", "url": "https://ornek/v.mp4",
            "referer": null, "dest": dir.join("film.mp4"),
            "total": 0, "have": 0, "status": "queued"
        }]);
        let legacy_path = dir.join("legacy.json");
        std::fs::write(&legacy_path, serde_json::to_string(&legacy).unwrap()).unwrap();
        assert!(load_queue(&legacy_path)[0].is_movie);

        // Devam eden, kuyruğa döner.
        assert_eq!(back[0].status, DownloadStatus::Queued);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Paralel-3 kanıtı: 8MB altı dosyalar tek-akış yolundan iner; 300ms
    /// gecikmeli sunucu çakışmayı zorlar, sayaç eşzamanlılığı kanıtlar.
    #[test]
    fn parallel_three_small_files_all_done() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicUsize, Ordering as O};

        static LEN: usize = 128_000;
        let listener = TcpListener::bind("127.0.0.1:0").expect("dinle");
        let port = listener.local_addr().unwrap().port();
        let cur = Arc::new(AtomicUsize::new(0));
        let max_seen = Arc::new(AtomicUsize::new(0));
        let (cur_c, max_c) = (cur.clone(), max_seen.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let (cc, mc) = (cur_c.clone(), max_c.clone());
                std::thread::spawn(move || {
                    let mut buf = vec![0u8; 4096];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let _req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let c = cc.fetch_add(1, O::SeqCst) + 1;
                    mc.fetch_max(c, O::SeqCst);
                    // Çakışma penceresi: işler arası 2–4 sn gecikmeyi de kapsar.
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    let body = vec![0xCDu8; LEN];
                    let _ = s.write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {LEN}\r\nConnection: close\r\n\r\n"
                        )
                        .as_bytes(),
                    );
                    let _ = s.write_all(&body);
                    cc.fetch_sub(1, O::SeqCst);
                });
            }
        });

        let dir = std::env::temp_dir().join("animecix-dl-par3");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, _rx) = mpsc::channel();
        let m = DownloadManager::new(dir.join("q.json"), tx);
        // Aria varsa daemonu önceden ısıt (yoksa Err yoksayılır): ilk işin
        // daemon-startup kilidi 3 işi serileştirmesin, çakışma ölçülebilsin.
        let _ = crate::aria::ensure_daemon();
        m.set_max_parallel(3);
        for id in ["a", "b", "c"] {
            let dest = dir.join(format!("{id}.mp4"));
            let mut rec = test_record(id, dest);
            rec.url = format!("http://127.0.0.1:{port}/{id}.mp4");
            m.enqueue(rec, true);
        }
        let t0 = std::time::Instant::now();
        loop {
            let snap = m.snapshot();
            if snap
                .iter()
                .all(|r| matches!(r.status, DownloadStatus::Done))
            {
                break;
            }
            assert!(
                !snap
                    .iter()
                    .any(|r| matches!(r.status, DownloadStatus::Error(_))),
                "hata olmamalı: {snap:?}"
            );
            assert!(
                t0.elapsed() < std::time::Duration::from_secs(30),
                "takıldı: {snap:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        for id in ["a", "b", "c"] {
            assert_eq!(
                std::fs::metadata(dir.join(format!("{id}.mp4")))
                    .unwrap()
                    .len(),
                LEN as u64
            );
        }
        assert!(
            max_seen.load(O::SeqCst) >= 2,
            "en az iki iş çakışmalı, max_seen={}",
            max_seen.load(O::SeqCst)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Tarpit kanıtı: başlık göndermeyen 2 yol + 1 hızlı yol. Beklenti:
    /// hızlı Done, yavaşlar SONSUZA dek Bağlanıyor kalmaz (hata verir).
    /// Yavaş sunucu 65sn sonra verse bile önce timeout/istemci hatası gelir.
    #[test]
    fn tarpit_two_stall_one_fast() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        static LEN: usize = 256_000;
        let listener = TcpListener::bind("127.0.0.1:0").expect("dinle");
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                std::thread::spawn(move || {
                    let mut buf = vec![0u8; 4096];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                    if path.starts_with("/slow") {
                        // Başlık göndermeden beklet (tarpit).
                        std::thread::sleep(std::time::Duration::from_secs(65));
                    }
                    let body = vec![0xCEu8; LEN];
                    let _ = s.write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {LEN}\r\nConnection: close\r\n\r\n"
                        )
                        .as_bytes(),
                    );
                    let _ = s.write_all(&body);
                });
            }
        });

        let dir = std::env::temp_dir().join("animecix-dl-tarpit");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, _rx) = mpsc::channel();
        let m = DownloadManager::new(dir.join("q.json"), tx);
        let _ = crate::aria::ensure_daemon();
        m.set_max_parallel(3);
        for id in ["fast", "slow1", "slow2"] {
            let dest = dir.join(format!("{id}.mp4"));
            let mut rec = test_record(id, dest);
            rec.url = format!("http://127.0.0.1:{port}/{id}.mp4");
            m.enqueue(rec, true);
        }
        let t0 = std::time::Instant::now();
        loop {
            let snap = m.snapshot();
            let fast_done = snap
                .iter()
                .any(|r| r.id == "fast" && matches!(r.status, DownloadStatus::Done));
            let slows_gone = snap
                .iter()
                .filter(|r| r.id == "slow1" || r.id == "slow2")
                .all(|r| matches!(r.status, DownloadStatus::Done | DownloadStatus::Error(_)));
            if fast_done && slows_gone {
                break;
            }
            // Yavaşlar Done OLMAMALI (65sn'ci sunucu 85sn sınırdan sonra cevap verir).
            assert!(
                !snap.iter().any(|r| (r.id == "slow1" || r.id == "slow2")
                    && matches!(r.status, DownloadStatus::Done)),
                "tarpit Done olmamalı (timeout çalışmıyor?): {snap:?}"
            );
            assert!(
                t0.elapsed() < std::time::Duration::from_secs(85),
                "takıldı (sonsuz Bağlanıyor?): {snap:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Yerel mini sunucu: tam indirme + progress + resume (206) kanıtı.
    /// NOT: `#[test]` eskiden doc-satırına gömülü kaldığından test hiç
    /// koşmuyordu (ölü-kod kapısı yakaladı).
    #[test]
    fn download_full_and_resume_against_local_server() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicUsize, Ordering as O};

        static BODY_LEN: usize = 300_000;
        let listener = TcpListener::bind("127.0.0.1:0").expect("dinle");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_r = hits.clone();
        // NOT: istemci HEAD + Range-yoklama + GET açar (probe_len sonrası
        // en az 3 bağlantı); `take(2)` çürümüştü. Sunucu süre-bitiminde
        // çıkar, `join` takılmaz.
        let server = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            loop {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        hits_r.fetch_add(1, O::Relaxed);
                        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                        let mut buf = vec![0u8; 4096];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let req: String = String::from_utf8_lossy(&buf[..n]).into_owned();
                        let range = req
                            .lines()
                            .find_map(|l| l.strip_prefix("Range: bytes="))
                            .and_then(|v| v.split('-').next())
                            .and_then(|v| v.trim().parse::<usize>().ok());
                        let (status, start) = match range {
                            Some(st) if st < BODY_LEN => ("206 Partial Content", st),
                            _ => ("200 OK", 0),
                        };
                        let body_len = BODY_LEN - start;
                        let head = if status.starts_with("206") {
                            format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Length: {body_len}\r\nContent-Range: bytes {start}-{}/{BODY_LEN}\r\nConnection: close\r\n\r\n",
                                BODY_LEN - 1
                            )
                        } else {
                            format!("HTTP/1.1 200 OK\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n")
                        };
                        let _ = s.write_all(head.as_bytes());
                        // HEAD'e gövde yazılmaz (istemci okumaz, tıkanma olur).
                        if !req.starts_with("HEAD") {
                            let body = vec![0xABu8; body_len];
                            let _ = s.write_all(&body);
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        if hits_r.load(O::Relaxed) >= 4 || std::time::Instant::now() > deadline {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        });

        let dir = std::env::temp_dir().join("animecix-dl-live");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("v.mp4");
        let url = format!("http://127.0.0.1:{port}/v.mp4");

        // 1) tam indirme.
        let (tx, rx) = mpsc::channel();
        let _h = start_download(&url, None, &dest, tx, 6);
        let mut last = (0u64, 0u64);
        let mut done = false;
        for ev in rx.iter() {
            match ev {
                DownloadEvent::Progress(a, b) => last = (a, b),
                DownloadEvent::Done => {
                    done = true;
                    break;
                }
                DownloadEvent::Error(e) => panic!("indirme hatası: {e}"),
                DownloadEvent::Cancelled => panic!("beklenmedik iptal"),
            }
        }
        assert!(done);
        assert_eq!(
            last,
            (BODY_LEN as u64, BODY_LEN as u64),
            "progress: {last:?}"
        );
        assert_eq!(std::fs::metadata(&dest).unwrap().len(), BODY_LEN as u64);

        // 2) yarım .part + resume.
        std::fs::remove_file(&dest).unwrap();
        std::fs::write(dest.with_extension("mp4.part"), vec![0xABu8; 100_000]).unwrap();
        let (tx2, rx2) = mpsc::channel();
        let _h2 = start_download(&url, None, &dest, tx2, 6);
        let mut done2 = false;
        for ev in rx2.iter() {
            match ev {
                DownloadEvent::Done => {
                    done2 = true;
                    break;
                }
                DownloadEvent::Error(e) => panic!("resume hatası: {e}"),
                _ => {}
            }
        }
        assert!(done2);
        assert_eq!(std::fs::metadata(&dest).unwrap().len(), BODY_LEN as u64);
        assert!(hits.load(O::Relaxed) >= 2);
        let _ = server.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn test_record(id: &str, dest: PathBuf) -> DownloadRecord {
        DownloadRecord {
            id: id.into(),
            title_id: 0,
            title: "T".into(),
            season: 1,
            episode: 1,
            is_movie: false,
            ep_name: String::new(),
            fansub: "F".into(),
            quality: "1080p".into(),
            url: "http://127.0.0.1:9/v.mp4".into(),
            referer: None,
            dest,
            total: 0,
            have: 0,
            status: DownloadStatus::Queued,
            skip: None,
        }
    }

    #[test]
    fn remove_many_persists_and_can_delete_done_files() {
        let dir = std::env::temp_dir().join("animecix-rm-many");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("downloads.json");
        let keep = test_record("keep", dir.join("keep.mp4"));
        let mut gone = test_record("gone", dir.join("gone.mp4"));
        gone.status = DownloadStatus::Done;
        std::fs::write(&gone.dest, b"video").unwrap();
        save_queue(&path, &[keep.clone(), gone.clone()]).unwrap();
        let (tx, _rx) = mpsc::channel();
        let manager = DownloadManager::new(path.clone(), tx);
        let out = manager.remove_many(&["gone".into()], true);
        assert_eq!(out.removed, vec!["gone".to_string()]);
        assert!(out.save_error.is_none());
        assert!(!gone.dest.exists(), "tamamlanan dosya silinmeli");
        assert!(manager.snapshot().iter().any(|r| r.id == "keep"));
        let disk = load_queue(&path);
        assert_eq!(disk.len(), 1);
        assert_eq!(disk[0].id, "keep");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_many_keeps_done_file_when_requested() {
        let dir = std::env::temp_dir().join("animecix-rm-keep");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("downloads.json");
        let mut rec = test_record("keepfile", dir.join("keepfile.mp4"));
        rec.status = DownloadStatus::Done;
        std::fs::write(&rec.dest, b"video").unwrap();
        save_queue(&path, &[rec.clone()]).unwrap();
        let (tx, _rx) = mpsc::channel();
        let manager = DownloadManager::new(path, tx);
        let out = manager.remove_many(&["keepfile".into()], false);
        assert!(out.save_error.is_none());
        assert!(out.file_errors.is_empty());
        assert!(rec.dest.exists(), "liste silinse de dosya korunmalı");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manager_dedup_and_remove() {
        let dir = std::env::temp_dir().join("animecix-dl-mgr");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, _rx) = mpsc::channel();
        let m = DownloadManager::new(dir.join("q.json"), tx);
        let dest = dir.join("v.mp4");
        m.enqueue(test_record("a", dest.clone()), false);
        m.enqueue(test_record("b", dest.clone()), true);
        assert_eq!(m.snapshot().len(), 1, "aynı hedef tekrar eklenmemeli");
        // Sahte .part ile kaldırma temizliği.
        std::fs::write(dest.with_extension("mp4.part"), vec![0u8; 10]).unwrap();
        m.remove("a");
        assert!(m.snapshot().is_empty());
        assert!(!dest.with_extension("mp4.part").exists(), ".part silinmeli");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn effective_segments_table() {
        assert_eq!(effective_segments(0), 6);
        assert_eq!(effective_segments(1), 6);
        assert_eq!(effective_segments(2), 2);
        assert_eq!(effective_segments(3), 2);
        assert_eq!(effective_segments(4), 1);
        assert_eq!(effective_segments(32), 1);
    }

    #[test]
    fn max_parallel_clamps_and_defaults() {
        let dir = std::env::temp_dir().join("animecix-dl-par");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, _rx) = mpsc::channel();
        let m = DownloadManager::new(dir.join("q.json"), tx);
        assert_eq!(m.max_parallel(), 1, "varsayılan tek işçi");
        m.set_max_parallel(0);
        assert_eq!(m.max_parallel(), 1, "0 bire kelepçelenir");
        m.set_max_parallel(99);
        assert_eq!(m.max_parallel(), 32, "99 otuza kelepçelenir");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parallel_admission_starts_two_at_once() {
        // 127.0.0.1:9 anında reddedilir; iki işçi de kuyruktan çıkmalı.
        let dir = std::env::temp_dir().join("animecix-dl-par2");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, _rx) = mpsc::channel();
        let m = DownloadManager::new(dir.join("q.json"), tx);
        m.set_max_parallel(2);
        m.enqueue(test_record("a", dir.join("a.mp4")), true);
        m.enqueue(test_record("b", dir.join("b.mp4")), true);
        m.enqueue(test_record("c", dir.join("c.mp4")), true);
        let t0 = std::time::Instant::now();
        loop {
            let admitted = m
                .snapshot()
                .iter()
                .filter(|r| !matches!(r.status, DownloadStatus::Queued))
                .count();
            if admitted >= 2 || t0.elapsed() > std::time::Duration::from_secs(10) {
                assert!(
                    admitted >= 2,
                    "iki iş aynı anda başlamalı, admitted={admitted}"
                );
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manager_load_requeues_downloading() {
        let dir = std::env::temp_dir().join("animecix-dl-mgr2");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut rec = test_record("a", dir.join("v.mp4"));
        rec.status = DownloadStatus::Downloading;
        let mut rec2 = test_record("b", dir.join("w.mp4"));
        rec2.status = DownloadStatus::Done;
        save_queue(&dir.join("q.json"), &[rec, rec2]).unwrap();
        let (tx, _rx) = mpsc::channel();
        let m = DownloadManager::new(dir.join("q.json"), tx);
        let snap = m.snapshot();
        assert_eq!(snap.len(), 2);
        assert_eq!(
            snap[0].status,
            DownloadStatus::Queued,
            "yarım iş kuyruğa dönmeli"
        );
        assert_eq!(snap[1].status, DownloadStatus::Done);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn eta_seconds_rounds_up_and_handles_invalid() {
        assert_eq!(eta_seconds(0, 100, 10.0), Some(10));
        assert_eq!(eta_seconds(0, 101, 10.0), Some(11));
        assert_eq!(eta_seconds(100, 100, 10.0), None);
        assert_eq!(eta_seconds(0, 100, 0.0), None);
        assert_eq!(eta_seconds(0, 100, f64::NAN), None);
        assert_eq!(eta_seconds(0, 0, 10.0), None);
    }

    #[test]
    fn rate_tracker_smooths_and_resets_on_gaps() {
        let mut t = RateTracker::default();
        t.sample_dt(100, 1.0);
        assert_eq!(t.bps, 100.0);
        t.sample_dt(300, 1.0);
        assert!((t.bps - 135.0).abs() < 1e-6, "bps={}", t.bps);
        t.sample_dt(300, 1.0);
        assert!((t.bps - 87.75).abs() < 1e-6, "bps={}", t.bps);

        let mut t2 = RateTracker::default();
        let now = Instant::now();
        t2.observe(100, now);
        t2.observe(200, now + std::time::Duration::from_secs(1));
        assert!(t2.bps > 0.0, "örneklem sonrası hız pozitif olmalı");
        t2.observe(300, now + std::time::Duration::from_secs(7));
        assert_eq!(t2.bps, 0.0, "uzun boşluk sonrası hız sıfırlanmalı");
    }
}
