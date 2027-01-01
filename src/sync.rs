//! QR ile eşleştirilen telefon ve masaüstü arasında yerel ağ üzerinden
//! çift yönlü veri eşitleme. Masaüstü tarafı küçük bir HTTP servisi çalıştırır;
//! Android arka plan servisi birkaç saniyede bir bu servise bağlanır.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::api::{Episode as DesktopEpisode, HistoryEntry, MarathonItem, State, Title};

const DEFAULT_PORT: u16 = 47821;
const SYNC_PROTOCOL_VERSION: u64 = 3;

/// Zaman damgası birimini ms'e normalize eder (bozuk saniye/mikrosaniye
/// kayıtlarını ve eski mobil sürümlerin ms olarak yazdığı alanları düzeltir).
fn norm_ms(mut v: u64) -> u64 {
    if v == 0 || v <= 1_000_000_000 {
        return v;
    }
    while v > 100_000_000_000_000 {
        v /= 1000;
    }
    if v < 100_000_000_000 {
        v = v.saturating_mul(1000);
    }
    v
}

fn norm_sec(mut v: u64) -> u64 {
    if v == 0 {
        return 0;
    }
    while v > 100_000_000_000 {
        v /= 1000;
    }
    v
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn sync_dir() -> PathBuf {
    if let Ok(d) = std::env::var("ANIMECIX_SYNC_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(d);
        }
    }
    if let Ok(d) = std::env::var("ANIMECIX_STATE_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(d).join("sync");
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".local/share/animecix/sync")
}

fn pairing_path() -> PathBuf {
    sync_dir().join("pairing.json")
}

fn daemon_state_path() -> PathBuf {
    sync_dir().join("daemon_state.json")
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pairing {
    #[serde(default)]
    pub key: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub name: String,
}

fn default_port() -> u16 {
    DEFAULT_PORT
}

fn random_key() -> String {
    use ring::rand::SecureRandom;
    let rng = ring::rand::SystemRandom::new();
    let mut bytes = [0u8; 16];
    let _ = rng.fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn machine_name() -> String {
    std::env::var("HOSTNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "Masaüstü".to_string())
}

fn load_pairing() -> Option<Pairing> {
    let raw = std::fs::read_to_string(pairing_path()).ok()?;
    let p: Pairing = serde_json::from_str(&raw).ok()?;
    if p.key.len() < 8 || p.port == 0 {
        return None;
    }
    Some(p)
}

pub fn pairing() -> Result<Pairing, String> {
    if let Some(p) = load_pairing() {
        return Ok(p);
    }
    let dir = sync_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("eşitleme klasörü: {e}"))?;
    let p = Pairing {
        key: random_key(),
        port: DEFAULT_PORT,
        name: machine_name(),
    };
    crate::follow_store::write_json_atomic(&pairing_path(), &p)
        .map_err(|e| format!("eşleştirme kaydedilemedi: {e}"))?;
    Ok(p)
}

fn local_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    sock.local_addr().ok().map(|a| a.ip())
}

/// QR içeriği: telefonun bağlanacağı adres, port ve tek kullanımlık anahtar.
pub fn pairing_payload() -> Result<(Pairing, String), String> {
    let p = pairing()?;
    let host = local_ip()
        .filter(|ip| !ip.is_loopback())
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let payload = json!({
        "v": 1,
        "host": host,
        "port": p.port,
        "key": p.key,
        "name": p.name,
    })
    .to_string();
    Ok((p, payload))
}

/// Arka plan eşitleme servisini (GUI'den bağımsız süreç) gerekirse başlatır.
fn ping_daemon(port: u16) -> Option<String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    stream
        .write_all(b"GET /ping HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .ok()?;
    let mut out = String::new();
    let _ = stream.read_to_string(&mut out);
    Some(out)
}

fn ping_is_current(pong: &str) -> bool {
    let body = pong.split("\r\n\r\n").nth(1).unwrap_or(pong);
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("version").and_then(|x| x.as_u64()))
        .is_some_and(|v| v >= SYNC_PROTOCOL_VERSION)
}

fn stop_old_sync_daemons() {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return;
    };
    let mut killed = Vec::new();
    for ent in entries.flatten() {
        let name = ent.file_name();
        let Some(pid) = name.to_str().and_then(|s| s.parse::<i32>().ok()) else {
            continue;
        };
        if pid == std::process::id() as i32 {
            continue;
        }
        let Ok(raw) = std::fs::read(format!("/proc/{pid}/cmdline")) else {
            continue;
        };
        let cmd = String::from_utf8_lossy(&raw).replace('\0', " ");
        if cmd.contains("animecix") && cmd.contains("--sync-daemon") {
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
            killed.push(pid);
        }
    }
    if !killed.is_empty() {
        for _ in 0..20 {
            let any_alive = killed.iter().any(|pid| unsafe { libc::kill(*pid, 0) == 0 });
            if !any_alive {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

/// Arka plan eşitleme servisini (GUI'den bağımsız süreç) gerekirse başlatır.
/// Eski sürüm bir servis yanıt veriyorsa onu kapatıp güncel sürümü başlatır.
pub fn ensure_daemon_running() -> Result<(), String> {
    if cfg!(test) {
        return Ok(());
    }
    let pairing = pairing()?;
    if let Some(pong) = ping_daemon(pairing.port) {
        if ping_is_current(&pong) {
            return Ok(());
        }
        stop_old_sync_daemons();
        std::thread::sleep(Duration::from_millis(80));
    }
    let exe = if let Ok(appimage) = std::env::var("APPIMAGE") {
        if !appimage.trim().is_empty() {
            PathBuf::from(appimage)
        } else {
            std::env::current_exe().map_err(|e| format!("uygulama yolu: {e}"))?
        }
    } else {
        std::env::current_exe().map_err(|e| format!("uygulama yolu: {e}"))?
    };
    std::process::Command::new(exe)
        .arg("--sync-daemon")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("arka plan eşitleme servisi başlatılamadı: {e}"))
}

// ---------------------------------------------------------------------------
// Eşitleme veri biçimi
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TitleSync {
    pub id: u64,
    pub name: String,
    pub year: Option<i64>,
    pub title_type: String,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub description: Option<String>,
    pub season_count: i64,
    pub episode_count: Option<i64>,
    pub genres: Vec<String>,
    pub runtime: Option<i64>,
    pub release_date: Option<String>,
    pub rating: Option<f64>,
}

impl From<&Title> for TitleSync {
    fn from(t: &Title) -> Self {
        Self {
            id: t.id,
            name: t.name.clone(),
            year: t.year,
            title_type: t.title_type.clone().unwrap_or_default(),
            poster: t.poster.clone(),
            backdrop: t.backdrop.clone(),
            description: t.description.clone(),
            season_count: t.season_count.unwrap_or(1),
            episode_count: t.episode_count,
            genres: t.genres.clone().unwrap_or_default(),
            runtime: t.runtime,
            release_date: t.release_date.clone(),
            rating: t.rating,
        }
    }
}

impl From<&TitleSync> for Title {
    fn from(t: &TitleSync) -> Self {
        Title {
            id: t.id,
            name: t.name.clone(),
            year: t.year,
            title_type: if t.title_type.trim().is_empty() {
                None
            } else {
                Some(t.title_type.clone())
            },
            poster: t.poster.clone(),
            description: t.description.clone(),
            season_count: Some(t.season_count.max(1)),
            genres: if t.genres.is_empty() {
                None
            } else {
                Some(t.genres.clone())
            },
            runtime: t.runtime,
            backdrop: t.backdrop.clone(),
            episode_count: t.episode_count,
            release_date: t.release_date.clone(),
            rating: t.rating,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WatchSyncEntry {
    #[serde(default)]
    pub title_id: u64,
    #[serde(default)]
    pub title: Option<TitleSync>,
    #[serde(default)]
    pub season: u64,
    #[serde(default)]
    pub episode: u64,
    #[serde(default)]
    pub episode_name: String,
    #[serde(default)]
    pub episode_thumb: Option<String>,
    #[serde(default)]
    pub position_ms: u64,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub removed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WatchPayload {
    #[serde(default)]
    pub entries: Vec<WatchSyncEntry>,
    #[serde(default)]
    pub history: Vec<WatchSyncEntry>,
    #[serde(default)]
    pub cleared_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FavoriteSyncEntry {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub title: Option<TitleSync>,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub removed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MarathonSyncEntry {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub title: Option<TitleSync>,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub added_at: u64,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub removed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LibraryPayload {
    #[serde(default)]
    pub favorites: Vec<FavoriteSyncEntry>,
    #[serde(default)]
    pub favorites_cleared_at: u64,
    #[serde(default)]
    pub marathon: Vec<MarathonSyncEntry>,
    #[serde(default)]
    pub marathon_cleared_at: u64,
    #[serde(default)]
    pub marathon_order: Vec<u64>,
    #[serde(default)]
    pub marathon_order_updated_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PhonePlaying {
    #[serde(default)]
    pub title_id: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub season: u64,
    #[serde(default)]
    pub episode: u64,
    #[serde(default)]
    pub episode_name: String,
    #[serde(default)]
    pub is_movie: bool,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub position_ms: u64,
    #[serde(default)]
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncSnapshot {
    pub watch: WatchPayload,
    pub library: LibraryPayload,
    #[serde(default)]
    pub playing: Option<PhonePlaying>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredDaemon {
    desktop: SyncSnapshot,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredPhonePlaying {
    playing: Option<PhonePlaying>,
    updated_at: u64,
}

fn phone_activity_path() -> PathBuf {
    sync_dir().join("phone_activity.json")
}

fn save_phone_activity(stored: &StoredPhonePlaying) -> Result<(), String> {
    let dir = sync_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("eşitleme klasörü: {e}"))?;
    crate::follow_store::write_json_atomic(&phone_activity_path(), stored)
        .map_err(|e| format!("telefon oynatımı kaydedilemedi: {e}"))
}

/// Telefondan gelen güncel oynatım bilgisini döndürür; 15 saniyeden eskiyse yok sayar.
pub fn recent_phone_activity() -> Option<PhonePlaying> {
    let raw = std::fs::read_to_string(phone_activity_path()).ok()?;
    let stored: StoredPhonePlaying = serde_json::from_str(&raw).ok()?;
    if stored.updated_at == 0 || now_ms().saturating_sub(stored.updated_at) > 15_000 {
        return None;
    }
    stored
        .playing
        .filter(|p| !p.title.trim().is_empty() && p.episode > 0)
}

fn watch_key(e: &WatchSyncEntry) -> (u64, u64, u64) {
    let tid = if e.title_id != 0 {
        e.title_id
    } else {
        e.title.as_ref().map(|t| t.id).unwrap_or(0)
    };
    (tid, e.season.max(1), e.episode)
}

fn normalize_watch(e: &mut WatchSyncEntry) {
    if e.title_id == 0 {
        if let Some(t) = &e.title {
            e.title_id = t.id;
        }
    }
    if e.season == 0 {
        e.season = 1;
    }
    e.updated_at = norm_ms(e.updated_at);
}

fn normalize_favorite(e: &mut FavoriteSyncEntry) {
    if e.id == 0 {
        if let Some(t) = &e.title {
            e.id = t.id;
        }
    }
    e.updated_at = norm_ms(e.updated_at);
}

fn normalize_marathon(e: &mut MarathonSyncEntry) {
    if e.id == 0 {
        if let Some(t) = &e.title {
            e.id = t.id;
        }
    }
    e.added_at = norm_sec(e.added_at);
    e.updated_at = norm_ms(e.updated_at);
}

fn normalize_snapshot(s: &mut SyncSnapshot) {
    s.watch.cleared_at = norm_ms(s.watch.cleared_at);
    for e in &mut s.watch.entries {
        normalize_watch(e);
    }
    s.library.favorites_cleared_at = norm_ms(s.library.favorites_cleared_at);
    for e in &mut s.library.favorites {
        normalize_favorite(e);
    }
    s.library.marathon_cleared_at = norm_ms(s.library.marathon_cleared_at);
    for e in &mut s.library.marathon {
        normalize_marathon(e);
    }
    s.library.marathon_order_updated_at = norm_ms(s.library.marathon_order_updated_at);
}

fn prefer_latest<T, F>(
    map: &mut HashMap<u64, T>,
    entry: T,
    key: u64,
    ts: u64,
    removed: bool,
    get: F,
) where
    F: Fn(&T) -> (u64, bool),
{
    match map.get(&key) {
        None => {
            map.insert(key, entry);
        }
        Some(cur) => {
            let (cur_ts, cur_removed) = get(cur);
            if ts > cur_ts || (ts == cur_ts && removed && !cur_removed) {
                map.insert(key, entry);
            }
        }
    }
}

/// İki anlık görüntüyü kayıt zamanlarına göre birleştirir (son yazan kazanır).
pub fn merge_snapshots(a: &SyncSnapshot, b: &SyncSnapshot) -> SyncSnapshot {
    let mut out = SyncSnapshot::default();

    // Geçmiş / ilerleme
    // Küresel "temizlendi" zaman damgası eşitlemede silme amacıyla kullanılmaz;
    // yalnızca kayıt bazlı silme (tombstone) bilgisi aktarılır. Böylece bir
    // taraftaki eski/boş durum diğer taraftaki veriyi topluca silemez.
    let watch_cleared = 0u64;
    out.watch.cleared_at = 0;
    let mut watch_map: HashMap<(u64, u64, u64), WatchSyncEntry> = HashMap::new();
    for raw in a.watch.entries.iter().chain(b.watch.entries.iter()) {
        let mut e = raw.clone();
        normalize_watch(&mut e);
        let key = watch_key(&e);
        if key.0 == 0 || key.2 == 0 {
            continue;
        }
        match watch_map.get(&key) {
            None => {
                watch_map.insert(key, e);
            }
            Some(cur) => {
                if e.updated_at > cur.updated_at
                    || (e.updated_at == cur.updated_at && e.removed && !cur.removed)
                {
                    watch_map.insert(key, e);
                }
            }
        }
    }
    let mut watch_entries: Vec<WatchSyncEntry> = watch_map
        .into_values()
        .filter(|e| e.updated_at > watch_cleared)
        .filter(|e| e.removed || e.title.is_some() || e.duration_ms > 0)
        .collect();
    watch_entries.sort_by(|x, y| y.updated_at.cmp(&x.updated_at));
    out.watch.entries = watch_entries;

    // Geçmiş listesi (ilerleme/maratondan ayrı; silme tombstone ile)
    let mut hist_map: HashMap<(u64, u64, u64), WatchSyncEntry> = HashMap::new();
    for raw in a.watch.history.iter().chain(b.watch.history.iter()) {
        let mut e = raw.clone();
        normalize_watch(&mut e);
        let key = watch_key(&e);
        if key.0 == 0 || key.2 == 0 {
            continue;
        }
        match hist_map.get(&key) {
            None => {
                hist_map.insert(key, e);
            }
            Some(cur) => {
                if e.updated_at > cur.updated_at
                    || (e.updated_at == cur.updated_at && e.removed && !cur.removed)
                {
                    hist_map.insert(key, e);
                }
            }
        }
    }
    let mut hist_entries: Vec<WatchSyncEntry> = hist_map
        .into_values()
        .filter(|e| e.updated_at > 0)
        .filter(|e| e.removed || e.title.is_some())
        .collect();
    hist_entries.sort_by(|x, y| y.updated_at.cmp(&x.updated_at));
    hist_entries.truncate(200);
    out.watch.history = hist_entries;

    // Favoriler
    let fav_cleared = 0u64;
    out.library.favorites_cleared_at = 0;
    let mut fav_map: HashMap<u64, FavoriteSyncEntry> = HashMap::new();
    for raw in a.library.favorites.iter().chain(b.library.favorites.iter()) {
        let mut e = raw.clone();
        normalize_favorite(&mut e);
        if e.id == 0 {
            continue;
        }
        let id = e.id;
        let ts = e.updated_at;
        let removed = e.removed;
        prefer_latest(&mut fav_map, e, id, ts, removed, |x| {
            (x.updated_at, x.removed)
        });
    }
    let mut favs: Vec<FavoriteSyncEntry> = fav_map
        .into_values()
        .filter(|e| e.updated_at > fav_cleared)
        .filter(|e| e.removed || e.title.is_some())
        .collect();
    favs.sort_by(|x, y| y.updated_at.cmp(&x.updated_at));
    out.library.favorites = favs;

    // Maraton
    let mar_cleared = 0u64;
    out.library.marathon_cleared_at = 0;
    let mut mar_map: HashMap<u64, MarathonSyncEntry> = HashMap::new();
    for raw in a.library.marathon.iter().chain(b.library.marathon.iter()) {
        let mut e = raw.clone();
        normalize_marathon(&mut e);
        if e.id == 0 {
            continue;
        }
        let id = e.id;
        let ts = e.updated_at;
        let removed = e.removed;
        prefer_latest(&mut mar_map, e, id, ts, removed, |x| {
            (x.updated_at, x.removed)
        });
    }
    let mut mars: Vec<MarathonSyncEntry> = mar_map
        .into_values()
        .filter(|e| e.updated_at > mar_cleared)
        .filter(|e| e.removed || e.title.is_some())
        .collect();
    mars.sort_by(|x, y| y.updated_at.cmp(&x.updated_at));
    let active_ids: HashSet<u64> = mars.iter().filter(|e| !e.removed).map(|e| e.id).collect();
    let a_order_ts = norm_ms(a.library.marathon_order_updated_at);
    let b_order_ts = norm_ms(b.library.marathon_order_updated_at);
    let (mut order, order_ts) = if b_order_ts > a_order_ts {
        (b.library.marathon_order.clone(), b_order_ts)
    } else {
        (a.library.marathon_order.clone(), a_order_ts)
    };
    let mut seen = HashSet::new();
    order.retain(|id| active_ids.contains(id) && seen.insert(*id));
    let mut remaining: Vec<&MarathonSyncEntry> = mars
        .iter()
        .filter(|e| !e.removed && !seen.contains(&e.id))
        .collect();
    remaining.sort_by_key(|e| (e.added_at, e.id));
    for e in remaining {
        order.push(e.id);
    }
    out.library.marathon_order_updated_at = order_ts;
    out.library.marathon_order = order;
    out.library.marathon = mars;
    out
}

// ---------------------------------------------------------------------------
// Masaüstü State <-> SyncSnapshot
// ---------------------------------------------------------------------------

fn state_title_map(st: &State) -> HashMap<u64, Title> {
    let mut out: HashMap<u64, Title> = HashMap::new();
    for h in st.history.iter().rev() {
        out.insert(h.title.id, h.title.clone());
    }
    for t in &st.saved {
        out.entry(t.id).or_insert_with(|| t.clone());
    }
    for m in &st.marathon {
        out.entry(m.title.id).or_insert_with(|| m.title.clone());
    }
    out
}

fn parse_progress_key(key: &str) -> Option<(u64, u64, u64)> {
    let mut it = key.split(':');
    let tid = it.next()?.parse::<u64>().ok()?;
    let season = it.next()?.parse::<u64>().ok()?;
    let episode = it.next()?.parse::<u64>().ok()?;
    Some((tid, season.max(1), episode))
}

fn build_desktop_snapshot(st: &State, prev_in: &SyncSnapshot, now: u64) -> SyncSnapshot {
    let mut out = SyncSnapshot::default();
    let mut prev_norm = prev_in.clone();
    normalize_snapshot(&mut prev_norm);
    let prev = &prev_norm;
    let titles = state_title_map(st);
    let first_run = prev.watch.entries.is_empty()
        && prev.library.favorites.is_empty()
        && prev.library.marathon.is_empty()
        && prev.library.marathon_order.is_empty();
    let fresh_ts = if first_run { 1 } else { now };

    // Geçmiş / ilerleme: önceki aktif kayıtlardan zaman damgalarını koru.
    let prev_watch_active: HashMap<(u64, u64, u64), &WatchSyncEntry> = prev
        .watch
        .entries
        .iter()
        .filter(|e| !e.removed)
        .map(|e| (watch_key(e), e))
        .collect();
    let prev_watch_tomb: HashMap<(u64, u64, u64), &WatchSyncEntry> = prev
        .watch
        .entries
        .iter()
        .filter(|e| e.removed)
        .map(|e| (watch_key(e), e))
        .collect();
    let mut current_active: HashMap<(u64, u64, u64), WatchSyncEntry> = HashMap::new();
    for (key_str, (pos, dur)) in &st.progress {
        let Some((tid, season, episode)) = parse_progress_key(key_str) else {
            continue;
        };
        let Some(base_title) = titles.get(&tid) else {
            continue;
        };
        let hist = st.history.iter().find(|h| {
            h.title.id == tid && h.episode.season == season && h.episode.episode == episode
        });
        let title_sync = TitleSync::from(base_title);
        let prev_entry = prev_watch_active.get(&(tid, season, episode)).copied();
        let same_values = prev_entry.is_some_and(|p| {
            p.title.as_ref() == Some(&title_sync)
                && (p.position_ms as f64 / 1000.0 - *pos).abs() < 0.05
                && (p.duration_ms as f64 / 1000.0 - *dur).abs() < 0.05
                && !p.removed
        });
        let updated_at = if same_values {
            prev_entry.map(|p| p.updated_at).unwrap_or(now)
        } else {
            fresh_ts
        };
        let episode_name = hist.map(|h| h.episode.name.clone()).unwrap_or_default();
        current_active.insert(
            (tid, season, episode),
            WatchSyncEntry {
                title_id: tid,
                title: Some(title_sync),
                season,
                episode,
                episode_name,
                episode_thumb: None,
                position_ms: (pos.max(0.0) * 1000.0).round() as u64,
                duration_ms: (dur.max(0.0) * 1000.0).round() as u64,
                updated_at,
                removed: false,
            },
        );
    }
    // Masaüstünde "izlendi" işaretlenen bölümler (State.watched) da ilerleme
    // kaydı gibi tamamlanmış olarak eşitlenir; maraton ve bölüm listesi sayar.
    const DEFAULT_EPISODE_MS: u64 = 24 * 60 * 1000;
    for (tid_str, list) in &st.watched {
        let Ok(tid) = tid_str.parse::<u64>() else {
            continue;
        };
        for w in list {
            if w.episode == 0 {
                continue;
            }
            let season = w.season.max(1);
            let key = (tid, season, w.episode);
            let title_sync = current_active
                .get(&key)
                .and_then(|e| e.title.clone())
                .or_else(|| titles.get(&tid).map(TitleSync::from))
                .unwrap_or_else(|| TitleSync {
                    id: tid,
                    name: w
                        .title_name
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| format!("Anime {tid}")),
                    title_type: w
                        .title_type
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| "anime".to_string()),
                    season_count: 1,
                    ..Default::default()
                });
            let duration_ms = current_active
                .get(&key)
                .map(|e| e.duration_ms)
                .filter(|d| *d > 0)
                .unwrap_or(DEFAULT_EPISODE_MS);
            let prev_entry = prev_watch_active.get(&key).copied();
            let same = prev_entry.is_some_and(|p| {
                p.title.as_ref() == Some(&title_sync)
                    && p.position_ms == duration_ms
                    && p.duration_ms == duration_ms
                    && !p.removed
            });
            let updated_at = if same {
                prev_entry.map(|p| p.updated_at).unwrap_or(fresh_ts)
            } else {
                fresh_ts
            };
            let episode_name = current_active
                .get(&key)
                .map(|e| e.episode_name.clone())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    st.history
                        .iter()
                        .find(|h| {
                            h.title.id == tid
                                && h.episode.season == season
                                && h.episode.episode == w.episode
                        })
                        .map(|h| h.episode.name.clone())
                })
                .unwrap_or_default();
            current_active.insert(
                key,
                WatchSyncEntry {
                    title_id: tid,
                    title: Some(title_sync),
                    season,
                    episode: w.episode,
                    episode_name,
                    episode_thumb: None,
                    position_ms: duration_ms,
                    duration_ms,
                    updated_at,
                    removed: false,
                },
            );
        }
    }
    let mut watch_entries: Vec<WatchSyncEntry> = current_active.values().cloned().collect();
    for (key, prev_entry) in &prev_watch_active {
        if !current_active.contains_key(key) {
            watch_entries.push(WatchSyncEntry {
                title_id: key.0,
                title: None,
                season: key.1,
                episode: key.2,
                episode_name: String::new(),
                episode_thumb: None,
                position_ms: 0,
                duration_ms: 0,
                updated_at: now.max(prev_entry.updated_at.saturating_add(1)),
                removed: true,
            });
        }
    }
    for (key, tomb) in &prev_watch_tomb {
        if !current_active.contains_key(key) {
            watch_entries.push((*tomb).clone());
        }
    }
    watch_entries.sort_by(|x, y| y.updated_at.cmp(&x.updated_at));
    out.watch.entries = watch_entries;
    out.watch.cleared_at = 0;

    // Geçmiş listesi: ilerleme kayıtlarından türetilmez; kendi silme
    // kayıtlarıyla ayrı eşitlenir.
    let prev_hist_active: HashMap<(u64, u64, u64), &WatchSyncEntry> = prev
        .watch
        .history
        .iter()
        .filter(|e| !e.removed)
        .map(|e| (watch_key(e), e))
        .collect();
    let prev_hist_tomb: HashMap<(u64, u64, u64), &WatchSyncEntry> = prev
        .watch
        .history
        .iter()
        .filter(|e| e.removed)
        .map(|e| (watch_key(e), e))
        .collect();
    let mut current_hist: HashMap<(u64, u64, u64), WatchSyncEntry> = HashMap::new();
    for h in &st.history {
        if h.title.id == 0 || h.episode.episode == 0 {
            continue;
        }
        let season = h.episode.season.max(1);
        let key = (h.title.id, season, h.episode.episode);
        let title_sync = TitleSync::from(&h.title);
        let prev_entry = prev_hist_active.get(&key).copied();
        let same = prev_entry.is_some_and(|p| {
            p.title.as_ref() == Some(&title_sync) && p.episode_name == h.episode.name && !p.removed
        });
        let updated_at = if same {
            prev_entry.map(|p| p.updated_at).unwrap_or(fresh_ts)
        } else {
            // Geçmiş kaydının gerçek zamanı korunur; eski kayıtlar yeni gibi
            // görünüp sıralamayı bozmaz.
            norm_ms(h.ts.saturating_mul(1000)).max(1)
        };
        current_hist.insert(
            key,
            WatchSyncEntry {
                title_id: h.title.id,
                title: Some(title_sync),
                season,
                episode: h.episode.episode,
                episode_name: h.episode.name.clone(),
                episode_thumb: None,
                position_ms: 0,
                duration_ms: 0,
                updated_at,
                removed: false,
            },
        );
    }
    let mut history_entries: Vec<WatchSyncEntry> = current_hist.values().cloned().collect();
    for (key, prev_entry) in &prev_hist_active {
        if !current_hist.contains_key(key) {
            history_entries.push(WatchSyncEntry {
                title_id: key.0,
                season: key.1,
                episode: key.2,
                updated_at: now.max(prev_entry.updated_at.saturating_add(1)),
                removed: true,
                ..Default::default()
            });
        }
    }
    for (key, tomb) in &prev_hist_tomb {
        if !current_hist.contains_key(key) {
            history_entries.push((*tomb).clone());
        }
    }
    history_entries.sort_by(|x, y| y.updated_at.cmp(&x.updated_at));
    history_entries.truncate(200);
    out.watch.history = history_entries;

    // Favoriler
    let prev_fav_active: HashMap<u64, &FavoriteSyncEntry> = prev
        .library
        .favorites
        .iter()
        .filter(|e| !e.removed)
        .map(|e| (e.id, e))
        .collect();
    let prev_fav_tomb: HashMap<u64, &FavoriteSyncEntry> = prev
        .library
        .favorites
        .iter()
        .filter(|e| e.removed)
        .map(|e| (e.id, e))
        .collect();
    let mut cur_fav_ids = HashSet::new();
    for t in &st.saved {
        let ts = TitleSync::from(t);
        let same = prev_fav_active
            .get(&t.id)
            .is_some_and(|p| p.title.as_ref() == Some(&ts));
        let updated_at = if same {
            prev_fav_active[&t.id].updated_at
        } else {
            fresh_ts
        };
        out.library.favorites.push(FavoriteSyncEntry {
            id: t.id,
            title: Some(ts),
            updated_at,
            removed: false,
        });
        cur_fav_ids.insert(t.id);
    }
    for (id, prev_e) in &prev_fav_active {
        if !cur_fav_ids.contains(id) {
            out.library.favorites.push(FavoriteSyncEntry {
                id: *id,
                title: None,
                updated_at: now.max(prev_e.updated_at.saturating_add(1)),
                removed: true,
            });
        } else if let Some(_tomb) = prev_fav_tomb.get(id) {
            // Yeniden eklenen kayıt yeni zaman damgasıyla kazanır.
        }
    }
    for (id, tomb) in &prev_fav_tomb {
        if !cur_fav_ids.contains(id) {
            out.library.favorites.push((*tomb).clone());
        }
    }
    out.library.favorites_cleared_at = 0;

    // Maraton
    let prev_mar_active: HashMap<u64, &MarathonSyncEntry> = prev
        .library
        .marathon
        .iter()
        .filter(|e| !e.removed)
        .map(|e| (e.id, e))
        .collect();
    let prev_mar_tomb: HashMap<u64, &MarathonSyncEntry> = prev
        .library
        .marathon
        .iter()
        .filter(|e| e.removed)
        .map(|e| (e.id, e))
        .collect();
    let mut cur_mar_ids = HashSet::new();
    let mut cur_order = Vec::new();
    for m in &st.marathon {
        let ts = TitleSync::from(&m.title);
        let added_at = norm_sec(m.added_at);
        let same = prev_mar_active.get(&m.title.id).is_some_and(|p| {
            p.title.as_ref() == Some(&ts) && p.completed == m.completed && p.added_at == added_at
        });
        let updated_at = if same {
            prev_mar_active[&m.title.id].updated_at
        } else {
            fresh_ts
        };
        out.library.marathon.push(MarathonSyncEntry {
            id: m.title.id,
            title: Some(ts),
            completed: m.completed,
            added_at,
            updated_at,
            removed: false,
        });
        cur_mar_ids.insert(m.title.id);
        cur_order.push(m.title.id);
    }
    for (id, prev_e) in &prev_mar_active {
        if !cur_mar_ids.contains(id) {
            out.library.marathon.push(MarathonSyncEntry {
                id: *id,
                title: None,
                completed: false,
                added_at: 0,
                updated_at: now.max(prev_e.updated_at.saturating_add(1)),
                removed: true,
            });
        }
    }
    for (id, tomb) in &prev_mar_tomb {
        if !cur_mar_ids.contains(id) {
            out.library.marathon.push((*tomb).clone());
        }
    }
    let prev_order_matches = prev.library.marathon_order == cur_order;
    out.library.marathon_order_updated_at = if prev_order_matches {
        prev.library.marathon_order_updated_at
    } else {
        fresh_ts
    };
    out.library.marathon_order = cur_order;
    out.library.marathon_cleared_at = 0;
    out
}

fn apply_snapshot_to_state(st: &mut State, snap: &SyncSnapshot) {
    // Geçmiş / ilerleme
    let mut active: Vec<&WatchSyncEntry> = snap
        .watch
        .entries
        .iter()
        .filter(|e| !e.removed && e.title.is_some())
        .collect();
    active.sort_by(|x, y| y.updated_at.cmp(&x.updated_at));
    let mut progress = HashMap::new();
    for e in &active {
        let Some(_title_sync) = e.title.as_ref() else {
            continue;
        };
        let key = format!("{}:{}:{}", e.title_id, e.season.max(1), e.episode);
        if e.duration_ms > 0 {
            progress.insert(
                key,
                (e.position_ms as f64 / 1000.0, e.duration_ms as f64 / 1000.0),
            );
        }
    }
    st.progress = progress;
    let mut hist_active: Vec<&WatchSyncEntry> = snap
        .watch
        .history
        .iter()
        .filter(|e| !e.removed && e.title.is_some())
        .collect();
    hist_active.sort_by(|x, y| y.updated_at.cmp(&x.updated_at));
    let mut history = Vec::new();
    for e in hist_active {
        if history.len() >= 200 {
            break;
        }
        let Some(title_sync) = e.title.as_ref() else {
            continue;
        };
        let title: Title = Title::from(title_sync);
        let ep = DesktopEpisode {
            episode: e.episode,
            season: e.season.max(1),
            name: e.episode_name.clone(),
        };
        history.push(HistoryEntry {
            title,
            episode: ep,
            ts: e.updated_at / 1000,
        });
    }
    st.history = history;
    // Tamamlanan bölümleri masaüstü watched listesine de yansıt; bölüm
    // listesindeki "izlendi" işaretleri ve maraton sayımı bunu kullanır.
    let mut watched_map: HashMap<String, Vec<crate::api::Watched>> = HashMap::new();
    for e in &active {
        if e.duration_ms == 0 {
            continue;
        }
        if (e.position_ms as f64 / e.duration_ms as f64) < 0.9 {
            continue;
        }
        let Some(title_sync) = &e.title else {
            continue;
        };
        let title: Title = title_sync.into();
        watched_map
            .entry(e.title_id.to_string())
            .or_default()
            .push(crate::api::Watched {
                title_id: e.title_id,
                episode: e.episode,
                season: e.season.max(1),
                title_name: Some(title.name),
                title_type: title.title_type,
                watched_at: e.updated_at / 1000,
            });
    }
    st.watched = watched_map;

    // Favoriler
    let mut saved = Vec::new();
    for e in &snap.library.favorites {
        if e.removed {
            continue;
        }
        if let Some(t) = &e.title {
            let title: Title = t.into();
            if saved.iter().all(|x: &Title| x.id != title.id) {
                saved.push(title);
            }
        }
    }
    st.saved = saved;

    // Maraton
    let mut by_id: HashMap<u64, MarathonItem> = HashMap::new();
    for e in &snap.library.marathon {
        if e.removed {
            continue;
        }
        let Some(t) = &e.title else {
            continue;
        };
        let title: Title = t.into();
        by_id.insert(
            e.id,
            MarathonItem {
                title,
                completed: e.completed,
                added_at: norm_sec(e.added_at),
            },
        );
    }
    let mut order = snap.library.marathon_order.clone();
    let mut seen = HashSet::new();
    order.retain(|id| by_id.contains_key(id) && seen.insert(*id));
    let mut extra: Vec<u64> = by_id
        .keys()
        .copied()
        .filter(|id| !seen.contains(id))
        .collect();
    extra.sort_unstable();
    order.extend(extra);
    st.marathon = order
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect();
}

fn load_state_file() -> State {
    let p = crate::api::Client::state_path();
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<State>(&s).ok())
        .unwrap_or_default()
}

fn save_state_file(st: &State) -> Result<(), String> {
    let p = crate::api::Client::state_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    crate::follow_store::write_json_atomic(&p, st).map_err(|e| format!("durum kaydedilemedi: {e}"))
}

fn load_stored_daemon() -> StoredDaemon {
    std::fs::read_to_string(daemon_state_path())
        .ok()
        .and_then(|s| serde_json::from_str::<StoredDaemon>(&s).ok())
        .unwrap_or_default()
}

fn save_stored_daemon(stored: &StoredDaemon) -> Result<(), String> {
    let dir = sync_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("eşitleme klasörü: {e}"))?;
    crate::follow_store::write_json_atomic(&daemon_state_path(), stored)
        .map_err(|e| format!("eşitleme durumu kaydedilemedi: {e}"))
}

/// Gelen Android anlık görüntüsünü masaüstü durumuyla birleştirir.
pub fn handle_sync_payload(incoming: &SyncSnapshot) -> Result<SyncSnapshot, String> {
    let prev = load_stored_daemon();
    let state = load_state_file();
    let now = now_ms();
    let _ = save_phone_activity(&StoredPhonePlaying {
        playing: incoming.playing.clone(),
        updated_at: now,
    });
    let desktop_current = build_desktop_snapshot(&state, &prev.desktop, now);
    let merged = merge_snapshots(&desktop_current, incoming);
    let mut new_state = state;
    apply_snapshot_to_state(&mut new_state, &merged);
    save_state_file(&new_state)?;
    save_stored_daemon(&StoredDaemon {
        desktop: merged.clone(),
    })?;
    Ok(merged)
}

// ---------------------------------------------------------------------------
// HTTP arka plan servisi
// ---------------------------------------------------------------------------

fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn handle_connection(mut stream: TcpStream, key: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let cloned = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let mut reader = BufReader::new(cloned);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    let mut content_length: usize = 0;
    let mut header_key = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            let name_l = name.trim().to_ascii_lowercase();
            let value = value.trim();
            if name_l == "content-length" {
                content_length = value.parse::<usize>().unwrap_or(0).min(4 * 1024 * 1024);
            } else if name_l == "x-sync-key" {
                header_key = value.to_string();
            }
        }
    }
    if method == "GET" && path == "/ping" {
        let body = json!({
            "ok": true,
            "name": machine_name(),
            "version": SYNC_PROTOCOL_VERSION,
        })
        .to_string();
        respond(&mut stream, "200 OK", &body);
        return;
    }
    if method != "POST" || path != "/sync" {
        respond(
            &mut stream,
            "404 Not Found",
            r#"{"ok":false,"error":"not found"}"#,
        );
        return;
    }
    if header_key != key {
        respond(
            &mut stream,
            "401 Unauthorized",
            r#"{"ok":false,"error":"auth"}"#,
        );
        return;
    }
    let mut body = vec![0u8; content_length];
    if reader.read_exact(&mut body).is_err() {
        respond(
            &mut stream,
            "400 Bad Request",
            r#"{"ok":false,"error":"body"}"#,
        );
        return;
    }
    let incoming: SyncSnapshot = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let body = json!({ "ok": false, "error": format!("json: {e}") }).to_string();
            respond(&mut stream, "400 Bad Request", &body);
            return;
        }
    };
    match handle_sync_payload(&incoming) {
        Ok(merged) => match serde_json::to_string(&merged) {
            Ok(text) => respond(&mut stream, "200 OK", &text),
            Err(e) => {
                let body = json!({ "ok": false, "error": e.to_string() }).to_string();
                respond(&mut stream, "500 Internal Server Error", &body);
            }
        },
        Err(e) => {
            let body = json!({ "ok": false, "error": e }).to_string();
            respond(&mut stream, "500 Internal Server Error", &body);
        }
    }
}

/// `animecix --sync-daemon` ile çalışan başsız eşitleme servisi.
pub fn run_daemon() {
    let pairing = match pairing() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("[SYNC] {e}");
            return;
        }
    };
    let bind = format!("0.0.0.0:{}", pairing.port);
    let listener = match TcpListener::bind(&bind) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[SYNC] port bağlanamadı ({bind}): {e}");
            return;
        }
    };
    eprintln!("[SYNC] arka plan eşitleme servisi dinliyor: {bind}");
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let key = pairing.key.clone();
                std::thread::spawn(move || handle_connection(stream, &key));
            }
            Err(e) => eprintln!("[SYNC] bağlantı hatası: {e}"),
        }
    }
}

/// Ayarlar ekranındaki QR kodu için matris (qrcodegen yoksa boş).
pub fn qr_matrix(text: &str) -> Option<(usize, Vec<bool>)> {
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
    let size = code.size() as usize;
    let mut modules = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            modules.push(code.get_module(x as i32, y as i32));
        }
    }
    Some((size, modules))
}

/// Ayarlar ekranı için QR kodu ve bağlantı adresi.
pub fn qr_info() -> Result<(String, String, Pairing), String> {
    let (pairing, payload) = pairing_payload()?;
    let host = serde_json::from_str::<Value>(&payload)
        .ok()
        .and_then(|v| v.get("host").and_then(|h| h.as_str()).map(str::to_string))
        .unwrap_or_else(|| "127.0.0.1".to_string());
    Ok((payload, host, pairing))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(id: u64, name: &str) -> TitleSync {
        TitleSync {
            id,
            name: name.into(),
            title_type: "anime".into(),
            season_count: 1,
            episode_count: Some(12),
            ..Default::default()
        }
    }

    #[test]
    fn phone_playing_payload_parses() {
        let raw = r#"{"titleId":7,"title":"Frieren","season":1,"episode":5,"episodeName":"Bölüm 5","isMovie":false,"image":"https://example.com/a.jpg"}"#;
        let p: PhonePlaying = serde_json::from_str(raw).expect("phone playing");
        assert_eq!(p.title, "Frieren");
        assert_eq!(p.episode, 5);
        assert!(!p.is_movie);
        assert_eq!(p.image.as_deref(), Some("https://example.com/a.jpg"));
    }

    #[test]
    fn merge_prefers_newer_and_respects_tombstones() {
        let a = SyncSnapshot {
            playing: None,
            watch: WatchPayload {
                entries: vec![WatchSyncEntry {
                    title_id: 1,
                    title: Some(title(1, "A")),
                    season: 1,
                    episode: 1,
                    position_ms: 10_000,
                    duration_ms: 100_000,
                    updated_at: 100,
                    ..Default::default()
                }],
                history: vec![],
                cleared_at: 0,
            },
            library: LibraryPayload {
                favorites: vec![FavoriteSyncEntry {
                    id: 1,
                    title: Some(title(1, "A")),
                    updated_at: 100,
                    removed: false,
                }],
                marathon: vec![MarathonSyncEntry {
                    id: 1,
                    title: Some(title(1, "A")),
                    completed: false,
                    added_at: 10,
                    updated_at: 100,
                    removed: false,
                }],
                marathon_order: vec![1],
                marathon_order_updated_at: 100,
                ..Default::default()
            },
        };
        let b = SyncSnapshot {
            playing: None,
            watch: WatchPayload {
                entries: vec![WatchSyncEntry {
                    title_id: 1,
                    season: 1,
                    episode: 1,
                    updated_at: 200,
                    removed: true,
                    ..Default::default()
                }],
                history: vec![],
                cleared_at: 0,
            },
            library: LibraryPayload {
                favorites: vec![FavoriteSyncEntry {
                    id: 1,
                    updated_at: 200,
                    removed: true,
                    ..Default::default()
                }],
                marathon: vec![MarathonSyncEntry {
                    id: 2,
                    title: Some(title(2, "B")),
                    completed: true,
                    added_at: 20,
                    updated_at: 150,
                    removed: false,
                }],
                marathon_order: vec![2],
                marathon_order_updated_at: 150,
                ..Default::default()
            },
        };
        let m = merge_snapshots(&a, &b);
        assert!(m
            .watch
            .entries
            .iter()
            .any(|e| e.removed && e.updated_at == 200));
        assert!(m.library.favorites.iter().any(|e| e.removed && e.id == 1));
        assert_eq!(m.library.marathon_order, vec![2, 1]);
        assert!(m.library.marathon.iter().any(|e| e.id == 2 && e.completed));
    }

    #[test]
    fn apply_snapshot_updates_desktop_state() {
        let mut st = State::default();
        let snap = SyncSnapshot {
            playing: None,
            watch: WatchPayload {
                entries: vec![WatchSyncEntry {
                    title_id: 7,
                    title: Some(title(7, "Yedi")),
                    season: 1,
                    episode: 2,
                    episode_name: "İki".into(),
                    position_ms: 30_000,
                    duration_ms: 120_000,
                    updated_at: 5_000,
                    removed: false,
                    ..Default::default()
                }],
                history: vec![WatchSyncEntry {
                    title_id: 7,
                    title: Some(title(7, "Yedi")),
                    season: 1,
                    episode: 2,
                    episode_name: "İki".into(),
                    updated_at: 5_000,
                    ..Default::default()
                }],
                cleared_at: 0,
            },
            library: LibraryPayload {
                favorites: vec![FavoriteSyncEntry {
                    id: 7,
                    title: Some(title(7, "Yedi")),
                    updated_at: 5_000,
                    removed: false,
                }],
                marathon: vec![MarathonSyncEntry {
                    id: 7,
                    title: Some(title(7, "Yedi")),
                    completed: true,
                    added_at: 50,
                    updated_at: 5_000,
                    removed: false,
                }],
                marathon_order: vec![7],
                marathon_order_updated_at: 5_000,
                ..Default::default()
            },
        };
        apply_snapshot_to_state(&mut st, &snap);
        assert_eq!(st.progress.get("7:1:2"), Some(&(30.0, 120.0)));
        assert_eq!(st.saved.len(), 1);
        assert_eq!(st.marathon.len(), 1);
        assert!(st.marathon[0].completed);
        assert_eq!(st.history.len(), 1);
    }

    #[test]
    fn desktop_snapshot_assigns_timestamps_for_new_records() {
        let mut st = State::default();
        st.saved.push(Title {
            id: 3,
            name: "Üç".into(),
            ..Default::default()
        });
        let snap = build_desktop_snapshot(&st, &SyncSnapshot::default(), 1234);
        let fav = snap.library.favorites.iter().find(|f| f.id == 3).unwrap();
        assert_eq!(
            fav.updated_at, 1,
            "ilk eşleşmede mevcut kayıtlar en düşük damgayı alır"
        );
        assert!(snap.library.favorites.iter().all(|f| !f.removed));
        // Sonraki turlarda yeni eklenen kayıt güncel zaman damgası alır.
        st.saved.push(Title {
            id: 4,
            name: "Dört".into(),
            ..Default::default()
        });
        let snap2 = build_desktop_snapshot(&st, &snap, 5000);
        let fav4 = snap2.library.favorites.iter().find(|f| f.id == 4).unwrap();
        assert_eq!(fav4.updated_at, 5000);
        let fav3 = snap2.library.favorites.iter().find(|f| f.id == 3).unwrap();
        assert_eq!(fav3.updated_at, 1);
    }

    #[test]
    fn qr_matrix_encodes_payload() {
        let (size, modules) = qr_matrix(r#"{"host":"192.168.1.2"}"#).expect("qr");
        assert!(size >= 21);
        assert_eq!(modules.len(), size * size);
        assert!(modules.iter().any(|b| *b));
    }
}
