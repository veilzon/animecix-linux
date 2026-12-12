//! Discord Rich Presence: yerel IPC soketi üzerinden, harici crate olmadan.
//!
//! Discord masaüstü uygulaması kapalıysa sessizce hiçbir şey yapılmaz.
//! Soket yolu otomatik bulunur; Ayarlar'dan manuel de verilebilir.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Discord Developer Portal'daki AnimeciX uygulamasının Application ID'si.
pub const CLIENT_ID: &str = "1568654241290125382";

const MAX_FRAME: usize = 1024 * 1024;
const RECONNECT_AFTER: Duration = Duration::from_secs(5);
const READY_TIMEOUT: Duration = Duration::from_secs(2);
const POLL_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscordConfig {
    pub enabled: bool,
    /// Boşsa otomatik; tam soket yolu, klasör veya `{0}` içeren şablon.
    pub socket: Option<String>,
}

impl Default for DiscordConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            socket: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityButton {
    pub label: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityParty {
    pub id: String,
    /// [mevcut kişi, maksimum kişi]
    pub size: [u32; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    pub details: String,
    pub state: String,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub large_image: Option<String>,
    pub large_text: Option<String>,
    pub small_image: Option<String>,
    pub small_text: Option<String>,
    pub buttons: Vec<ActivityButton>,
    pub party: Option<ActivityParty>,
    pub join_secret: Option<String>,
}

/// AnimeciX uygulamasının indirme sayfası (RPC butonu).
pub const DOWNLOAD_URL: &str = "https://github.com/veilzon/animecix-linux/releases/latest";
/// Lobide kapak yokken kullanılan genel görsel.
pub const DEFAULT_LOBBY_IMAGE: &str =
    "https://raw.githubusercontent.com/veilzon/animecix-linux/main/assets/icon-512.png";
/// Discord ActivityType: Playing (Ask to Join yalnızca bu türde görünüyor).
pub const ACTIVITY_TYPE_PLAYING: u32 = 0;
/// Discord ActivityType: Watching.
pub const ACTIVITY_TYPE_WATCHING: u32 = 3;
/// SET_ACTIVITY yalnızca Playing/Listening/Watching/Competing kabul ediyor.
pub const DISCORD_SCHEME: &str = "discord-1568654241290125382";
pub const LAUNCH_URI_PREFIX: &str = "discord-1568654241290125382://";

pub fn download_button() -> ActivityButton {
    ActivityButton {
        label: "AnimeciX Linux'u İndir".to_string(),
        // Discord: 1-32 karakter label, 1-512 karakter URL.
        url: DOWNLOAD_URL.to_string(),
    }
}

impl Activity {
    /// Oynatma bilgisinden Discord aktivitesi kurar (saf).
    ///
    /// v1.3.1'de süre/geri sayım bilinçli olarak gönderilmiyor.
    pub fn from_playback(
        details: &str,
        state: &str,
        _pos: f64,
        _dur: f64,
        _paused: bool,
        image: Option<&str>,
    ) -> Activity {
        Activity {
            details: truncate(details, 128),
            state: truncate(state, 128),
            start_ms: None,
            end_ms: None,
            large_image: rich_image(image),
            large_text: Some(truncate(details, 128)),
            small_image: None,
            small_text: None,
            buttons: vec![download_button()],
            party: None,
            join_secret: None,
        }
    }

    /// Oda lobisinde (oynatma yokken) gösterilecek aktivite.
    pub fn lobby(count: u32) -> Activity {
        Activity {
            details: "Birlikte İzle odası".to_string(),
            state: format!("{count}/4 kişi"),
            start_ms: None,
            end_ms: None,
            large_image: Some(DEFAULT_LOBBY_IMAGE.to_string()),
            large_text: Some("AnimeciX".to_string()),
            small_image: None,
            small_text: None,
            buttons: vec![download_button()],
            party: None,
            join_secret: None,
        }
    }

    pub fn with_room_presence(
        mut self,
        party: Option<ActivityParty>,
        join_secret: Option<String>,
    ) -> Self {
        self.party = party;
        self.join_secret = join_secret;
        self
    }
}

/// Discord media proxy'sinin çekebileceği public görsel URL'si.
fn rich_image(url: Option<&str>) -> Option<String> {
    url.map(str::trim)
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .map(|u| truncate(u, 512))
}

/// Bir bölümün bitip bitmediği (saf): MPV `--keep-open=yes` ile açık kaldığı
/// için EOF'ta `Closed` gelmez; presence'ı bu eşikte temizleriz.
pub fn playback_finished(pos: f64, dur: f64) -> bool {
    dur > 0.0 && pos >= 0.0 && pos / dur >= 0.995
}

/// Discord'dan uygulamaya gelen etkileşimli olaylar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscordEvent {
    Ready { user_name: String },
    JoinRequest { user_id: String, user_name: String },
    Join { secret: String, user_name: String },
    Error { message: String },
}

#[derive(Clone)]
pub struct DiscordRpc {
    tx: Sender<Command>,
    events: Arc<Mutex<Receiver<DiscordEvent>>>,
}

enum Command {
    Activity(Activity),
    Clear,
    Configure(DiscordConfig),
    JoinResponse { user_id: String, accept: bool },
    Shutdown,
}

impl DiscordRpc {
    pub fn start(config: DiscordConfig) -> Self {
        let (tx, rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("discord-rpc".into())
            .spawn(move || run_worker(rx, config, event_tx));
        Self {
            tx,
            events: Arc::new(Mutex::new(event_rx)),
        }
    }

    pub fn set_activity(&self, activity: Activity) {
        let _ = self.tx.send(Command::Activity(activity));
    }

    pub fn clear(&self) {
        let _ = self.tx.send(Command::Clear);
    }

    pub fn configure(&self, config: DiscordConfig) {
        let _ = self.tx.send(Command::Configure(config));
    }

    /// Discord "Ask to Join" akışına yanıt verir.
    pub fn respond_join(&self, user_id: &str, accept: bool) {
        let _ = self.tx.send(Command::JoinResponse {
            user_id: user_id.to_string(),
            accept,
        });
    }

    pub fn poll_events(&self) -> Vec<DiscordEvent> {
        let Ok(rx) = self.events.lock() else {
            return Vec::new();
        };
        rx.try_iter().collect()
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(Command::Shutdown);
    }
}

static LAUNCH_URI: Mutex<Option<String>> = Mutex::new(None);

pub fn remember_launch_uri(uri: String) {
    if let Ok(mut slot) = LAUNCH_URI.lock() {
        *slot = Some(uri);
    }
}

pub fn take_launch_uri() -> Option<String> {
    LAUNCH_URI.lock().ok()?.take()
}

/// `discord-<app_id>://...?secret=...` içinden join secret çıkarır.
pub fn secret_from_launch_uri(uri: &str) -> Option<String> {
    let query = uri.split_once('?')?.1;
    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            if key == "secret" && !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Sistemde bulunan bir RPC soketi ve mümkünse ait olduğu istemci.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocketCandidate {
    pub path: PathBuf,
    /// Gösterim için istemci adı (Equibop, Vesktop, Discord…).
    pub client: String,
    /// Flatpak/Snap uygulama kimliği (varsa).
    pub app_id: Option<String>,
    /// Sokete bağlanan sürecin adı (SO_PEERCRED üzerinden).
    pub process: Option<String>,
    pub pid: Option<i32>,
    /// Soket şu anda bağlantı kabul ediyor mu?
    pub live: bool,
}

impl SocketCandidate {
    /// Ayarlar listesinde gösterilecek etiket.
    pub fn display_label(&self) -> String {
        let mut label = match &self.app_id {
            Some(app) if !self.client.eq_ignore_ascii_case(app) => {
                format!("{} — {}", self.client, app)
            }
            _ => self.client.clone(),
        };
        label.push_str(if self.live { " (canlı)" } else { " (bayat)" });
        label
    }
}

const MAX_SCAN_DEPTH: usize = 6;
const TMP_SCAN_DEPTH: usize = 4;

/// İstemci adından bağımsız olarak `discord-ipc-<sayı>` soketlerini tarar.
pub fn discover_socket_paths() -> Vec<PathBuf> {
    collect_rpc_socket_paths(&default_scan_roots())
}

/// Keşfedilen soketleri canlılık ve istemci bilgisiyle döndürür.
pub fn discover_sockets() -> Vec<SocketCandidate> {
    discover_sockets_with_roots(&default_scan_roots())
}

/// Testler için: verilen kökler altında keşif yapar.
#[cfg(test)]
pub fn discover_sockets_in(roots: &[PathBuf]) -> Vec<SocketCandidate> {
    let roots: Vec<(PathBuf, usize)> = roots.iter().map(|r| (r.clone(), MAX_SCAN_DEPTH)).collect();
    discover_sockets_with_roots(&roots)
}

fn default_scan_roots() -> Vec<(PathBuf, usize)> {
    let mut roots = Vec::new();
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })));
    roots.push((runtime, MAX_SCAN_DEPTH));

    // Bazı istemciler (özellikle eski kurulumlar) soketi doğrudan /tmp'ye
    // koyar; XDG_RUNTIME_DIR yoksa da buraya bakılır.
    for tmp in [std::env::temp_dir(), PathBuf::from("/tmp")] {
        if !roots.iter().any(|(root, _)| root == &tmp) {
            roots.push((tmp, TMP_SCAN_DEPTH));
        }
    }
    roots
}

fn discover_sockets_with_roots(roots: &[(PathBuf, usize)]) -> Vec<SocketCandidate> {
    let mut candidates: Vec<SocketCandidate> = collect_rpc_socket_paths(roots)
        .into_iter()
        .map(candidate_from_path)
        .collect();
    candidates.sort_by(|a, b| {
        b.live
            .cmp(&a.live)
            .then_with(|| a.client.cmp(&b.client))
            .then_with(|| a.path.cmp(&b.path))
    });
    candidates
}

fn candidate_from_path(path: PathBuf) -> SocketCandidate {
    let app_id = app_id_from_path(&path);
    let probe = probe_socket(&path);
    let client = client_name(app_id.as_deref(), probe.process.as_deref());
    SocketCandidate {
        path,
        client,
        app_id,
        process: probe.process,
        pid: probe.pid,
        live: probe.live,
    }
}

fn collect_rpc_socket_paths(roots: &[(PathBuf, usize)]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for (root, max_depth) in roots {
        if root.is_dir() {
            scan_dir(root, 0, *max_depth, &mut found);
        }
    }
    found.sort();

    // Aynı sokete işaret eden symlink/kopya yolları tekilleştir.
    let mut seen = std::collections::HashSet::new();
    found.retain(|path| {
        let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        seen.insert(key)
    });
    found
}

fn scan_dir(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<PathBuf>) {
    if depth > max_depth {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if is_rpc_socket_name(&name) {
            if is_socket(&path) && socket_owned_by_current_user(&path) {
                out.push(path);
            }
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            scan_dir(&path, depth + 1, max_depth, out);
        }
    }
}

fn is_rpc_socket_name(name: &str) -> bool {
    match name.strip_prefix("discord-ipc-") {
        Some(rest) => !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}

fn app_id_from_path(path: &Path) -> Option<String> {
    let components: Vec<_> = path.components().collect();
    for (i, component) in components.iter().enumerate() {
        let part = component.as_os_str().to_string_lossy();
        let is_app_root = part == ".flatpak" || part == "app";
        if is_app_root && i + 2 < components.len() {
            let id = components[i + 1].as_os_str().to_string_lossy();
            if !id.is_empty() {
                return Some(id.into_owned());
            }
        }
        if part.starts_with("snap.") {
            return Some(part.into_owned());
        }
    }
    None
}

pub fn friendly_app_name(app_id: &str) -> Option<&'static str> {
    match app_id {
        "org.equicord.equibop" => Some("Equibop"),
        "dev.vencord.Vesktop" => Some("Vesktop"),
        "com.discordapp.Discord" => Some("Discord"),
        "com.discordapp.DiscordCanary" => Some("Discord Canary"),
        "com.discordapp.DiscordPTB" => Some("Discord PTB"),
        "snap.discord" => Some("Discord (Snap)"),
        "snap.discord-canary" => Some("Discord Canary (Snap)"),
        _ => None,
    }
}

fn friendly_process_name(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "equibop" => Some("Equibop"),
        "vesktop" => Some("Vesktop"),
        "discord" => Some("Discord"),
        "discord-canary" | "discordcanary" => Some("Discord Canary"),
        "discord-ptb" | "discordptb" => Some("Discord PTB"),
        _ => None,
    }
}

fn client_name(app_id: Option<&str>, process: Option<&str>) -> String {
    if let Some(id) = app_id {
        if let Some(name) = friendly_app_name(id) {
            return name.to_string();
        }
    }
    if let Some(name) = process {
        if let Some(friendly) = friendly_process_name(name) {
            return friendly.to_string();
        }
        let mut chars = name.chars();
        if let Some(first) = chars.next() {
            let mut out = first.to_uppercase().collect::<String>();
            out.push_str(chars.as_str());
            return out;
        }
    }
    app_id
        .map(str::to_string)
        .unwrap_or_else(|| "Discord RPC".to_string())
}

struct Probe {
    live: bool,
    pid: Option<i32>,
    process: Option<String>,
}

fn probe_socket(path: &Path) -> Probe {
    match UnixStream::connect(path) {
        Ok(stream) => {
            let pid = peer_pid(&stream);
            let process = pid.and_then(process_name);
            Probe {
                live: true,
                pid,
                process,
            }
        }
        Err(_) => Probe {
            live: false,
            pid: None,
            process: None,
        },
    }
}

fn peer_pid(stream: &UnixStream) -> Option<i32> {
    use std::os::unix::io::AsRawFd;
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let ok = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        ) == 0
    };
    (ok && cred.pid > 0).then_some(cred.pid)
}

fn process_name(pid: i32) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Manuel yol/klasör/şablon veya otomatik keşiften var olan soketler.
pub fn candidate_socket_paths(config: &DiscordConfig) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(raw) = config
        .socket
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if raw.contains("{0}") {
            for i in 0..10 {
                let p = PathBuf::from(raw.replace("{0}", &i.to_string()));
                if is_socket(&p) {
                    out.push(p);
                }
            }
        } else {
            let p = PathBuf::from(raw);
            if is_socket(&p) {
                out.push(p);
            } else if p.is_dir() {
                let mut found = Vec::new();
                scan_dir(&p, 0, 1, &mut found);
                found.sort();
                out.extend(found);
            }
        }
        return out;
    }

    discover_socket_paths()
}

#[allow(dead_code)]
pub fn resolve_socket_path(config: &DiscordConfig) -> Option<PathBuf> {
    candidate_socket_paths(config).into_iter().next()
}

fn is_socket(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| std::os::unix::fs::FileTypeExt::is_socket(&m.file_type()))
        .unwrap_or(false)
}

fn socket_owned_by_current_user(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path)
        .map(|m| m.uid() == unsafe { libc::getuid() })
        .unwrap_or(false)
}

pub fn encode_frame(opcode: u32, payload: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(payload).unwrap_or_default();
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

pub fn decode_frame(bytes: &[u8]) -> Option<(u32, Value)> {
    if bytes.len() < 8 {
        return None;
    }
    let opcode = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    let len = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    if len > MAX_FRAME || bytes.len() < 8 + len {
        return None;
    }
    let value = serde_json::from_slice(&bytes[8..8 + len]).ok()?;
    Some((opcode, value))
}

pub fn activity_payload(activity: &Activity) -> Value {
    // Discord, Ask to Join'i Watching türünde göstermiyor. Oda aktifken
    // (join secret varken) Playing kullan; normal izlemede Watching kal.
    let joinable = activity.join_secret.is_some();
    let mut obj = json!({
        "type": if joinable {
            ACTIVITY_TYPE_PLAYING
        } else {
            ACTIVITY_TYPE_WATCHING
        },
        "details": activity.details.as_str(),
        "state": activity.state.as_str(),
    });
    if !joinable {
        obj["status_display_type"] = json!(2);
        obj["instance"] = json!(false);
    } else {
        // Discord'un hard-mode SET_ACTIVITY örneğinde join için instance=true
        // gerekir; alan eksikse bazı istemciler "Ask to Join" göstermiyor.
        obj["instance"] = json!(true);
    }
    if let (Some(start), Some(end)) = (activity.start_ms, activity.end_ms) {
        obj["timestamps"] = json!({ "start": start, "end": end });
    }
    if let Some(party) = &activity.party {
        obj["party"] = json!({
            "id": party.id.as_str(),
            "size": [party.size[0], party.size[1]],
        });
    }
    if let Some(secret) = &activity.join_secret {
        obj["secrets"] = json!({ "join": secret.as_str() });
        // Discord: "secrets cannot currently be sent with buttons" (5005).
        // Native Ask to Join varken buton yerine indirme linkini metne/görsele bağla.
        obj["details_url"] = json!(DOWNLOAD_URL);
        obj["state_url"] = json!(DOWNLOAD_URL);
    } else {
        let buttons: Vec<Value> = activity
            .buttons
            .iter()
            .take(2)
            .filter(|b| !b.label.is_empty() && !b.url.is_empty())
            .map(|b| {
                json!({
                    "label": truncate(&b.label, 32),
                    "url": truncate(&b.url, 512),
                })
            })
            .collect();
        if !buttons.is_empty() {
            obj["buttons"] = Value::Array(buttons);
        }
    }
    let mut assets = serde_json::Map::new();
    if let Some(v) = &activity.large_image {
        assets.insert("large_image".into(), json!(v));
        if activity.join_secret.is_some() {
            assets.insert("large_url".into(), json!(DOWNLOAD_URL));
        }
    }
    if let Some(v) = &activity.large_text {
        assets.insert("large_text".into(), json!(v));
    }
    if let Some(v) = &activity.small_image {
        assets.insert("small_image".into(), json!(v));
    }
    if let Some(v) = &activity.small_text {
        assets.insert("small_text".into(), json!(v));
    }
    if !assets.is_empty() {
        obj["assets"] = Value::Object(assets);
    }
    obj
}

pub fn episode_state(season: u64, episode: u64, name: &str, is_movie: bool) -> String {
    if is_movie {
        return "Film".to_string();
    }
    let label = format!("S{:02}B{:02}", season, episode);
    let name = name.trim();
    if name.is_empty() {
        label
    } else {
        format!("{label} · {name}")
    }
}

fn truncate(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn read_frame(stream: &mut UnixStream) -> Option<(u32, Value)> {
    let mut head = [0u8; 8];
    stream.read_exact(&mut head).ok()?;
    let len = u32::from_le_bytes(head[4..8].try_into().ok()?) as usize;
    if len > MAX_FRAME {
        return None;
    }
    let mut bytes = Vec::with_capacity(8 + len);
    bytes.extend_from_slice(&head);
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body).ok()?;
    bytes.extend_from_slice(&body);
    decode_frame(&bytes)
}

fn write_frame(stream: &mut UnixStream, opcode: u32, payload: &Value) -> std::io::Result<()> {
    stream.write_all(&encode_frame(opcode, payload))
}

/// Soketin gerçek bir Discord RPC uç noktası olduğunu el sıkışmayla doğrular.
/// Presence'a dokunmaz; yalnızca READY yanıtını ve kullanıcı adını döndürür.
pub fn test_socket(path: &Path) -> Result<String, String> {
    let mut stream = UnixStream::connect(path).map_err(|e| format!("Sokete bağlanamadı: {e}"))?;
    let _ = stream.set_read_timeout(Some(READY_TIMEOUT));
    let _ = stream.set_write_timeout(Some(READY_TIMEOUT));
    write_frame(&mut stream, 0, &json!({ "v": 1, "client_id": CLIENT_ID }))
        .map_err(|e| format!("El sıkışma gönderilemedi: {e}"))?;

    let (_, hello) = read_frame(&mut stream)
        .ok_or_else(|| "Yanıt alınamadı (soket bayat olabilir)".to_string())?;
    if hello["evt"].as_str() != Some("READY") {
        let message = hello["data"]["message"]
            .as_str()
            .or_else(|| hello["message"].as_str())
            .unwrap_or("READY alınamadı");
        return Err(format!("RPC reddetti: {message}"));
    }

    Ok(hello["data"]["user"]["global_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| hello["data"]["user"]["username"].as_str())
        .unwrap_or("")
        .to_string())
}

fn nonce() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    )
}

fn display_name(user: &Value) -> String {
    user["global_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| user["username"].as_str())
        .unwrap_or("Discord kullanıcısı")
        .to_string()
}

/// Tek bir Discord bağlantısı: yazma tarafı kilitli, okuma/PING/PONG ayrı
/// thread'de. Böylece Discord'un yanıtları birikip soketi tıkamaz.
struct Connection {
    write: Arc<Mutex<UnixStream>>,
    closed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    reader: Option<std::thread::JoinHandle<()>>,
}

impl Connection {
    fn open(path: &Path, events: Sender<DiscordEvent>) -> Option<Self> {
        let mut stream = UnixStream::connect(path).ok()?;
        let _ = stream.set_read_timeout(Some(READY_TIMEOUT));
        let _ = stream.set_write_timeout(Some(READY_TIMEOUT));
        write_frame(&mut stream, 0, &json!({ "v": 1, "client_id": CLIENT_ID })).ok()?;
        let (_, hello) = read_frame(&mut stream)?;
        if hello["evt"].as_str() != Some("READY") {
            return None;
        }
        let user_name = display_name(&hello["data"]["user"]);
        let _ = events.send(DiscordEvent::Ready {
            user_name: user_name.clone(),
        });

        // Ask to Join akışı için olaylara abone ol.
        for evt in ["ACTIVITY_JOIN", "ACTIVITY_JOIN_REQUEST"] {
            let payload = json!({
                "cmd": "SUBSCRIBE",
                "evt": evt,
                "nonce": nonce(),
            });
            if write_frame(&mut stream, 1, &payload).is_err() {
                return None;
            }
        }

        let _ = stream.set_read_timeout(None);
        let _ = stream.set_write_timeout(Some(READY_TIMEOUT));
        let read_stream = stream.try_clone().ok()?;
        let write = Arc::new(Mutex::new(stream));
        let closed = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let reader = {
            let write = write.clone();
            let closed = closed.clone();
            let stop = stop.clone();
            let events = events.clone();
            let user_name = user_name.clone();
            std::thread::Builder::new()
                .name("discord-rpc-read".into())
                .spawn(move || {
                    let mut read_stream = read_stream;
                    while !stop.load(Ordering::Relaxed) {
                        match read_frame(&mut read_stream) {
                            Some((3, payload)) => {
                                if let Ok(mut s) = write.lock() {
                                    let _ = write_frame(&mut s, 4, &payload);
                                }
                            }
                            Some((1, payload)) => match payload["evt"].as_str() {
                                Some("ACTIVITY_JOIN") => {
                                    if let Some(secret) = payload["data"]["secret"].as_str() {
                                        let _ = events.send(DiscordEvent::Join {
                                            secret: secret.to_string(),
                                            user_name: user_name.clone(),
                                        });
                                    }
                                }
                                Some("ACTIVITY_JOIN_REQUEST") => {
                                    let user = &payload["data"]["user"];
                                    let user_id = user["id"].as_str().unwrap_or_default();
                                    if !user_id.is_empty() {
                                        let _ = events.send(DiscordEvent::JoinRequest {
                                            user_id: user_id.to_string(),
                                            user_name: display_name(user),
                                        });
                                    }
                                }
                                Some("ERROR") => {
                                    let message = payload["data"]["message"]
                                        .as_str()
                                        .or_else(|| payload["message"].as_str())
                                        .unwrap_or("Discord RPC hatası");
                                    let _ = events.send(DiscordEvent::Error {
                                        message: message.to_string(),
                                    });
                                }
                                _ => {}
                            },
                            Some((2, _)) => break,
                            Some(_) => {}
                            None => break,
                        }
                    }
                    closed.store(true, Ordering::Relaxed);
                })
                .ok()?
        };
        Some(Self {
            write,
            closed,
            stop,
            reader: Some(reader),
        })
    }

    fn alive(&self) -> bool {
        !self.closed.load(Ordering::Relaxed)
    }

    fn send_command(&self, cmd: &str, args: Value) -> bool {
        if !self.alive() {
            return false;
        }
        let payload = json!({
            "cmd": cmd,
            "args": args,
            "nonce": nonce(),
        });
        let mut s = match self.write.lock() {
            Ok(s) => s,
            Err(_) => return false,
        };
        if write_frame(&mut s, 1, &payload).is_ok() {
            true
        } else {
            self.closed.store(true, Ordering::Relaxed);
            false
        }
    }

    fn send(&self, activity: Option<&Activity>) -> bool {
        let activity = activity.map(activity_payload).unwrap_or(Value::Null);
        self.send_command(
            "SET_ACTIVITY",
            json!({
                "pid": std::process::id(),
                "activity": activity,
            }),
        )
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(s) = self.write.lock() {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
    }
}

fn connect(config: &DiscordConfig, events: &Sender<DiscordEvent>) -> Option<Connection> {
    for path in candidate_socket_paths(config) {
        if let Some(conn) = Connection::open(&path, events.clone()) {
            return Some(conn);
        }
    }
    None
}

fn try_send(
    conn: &mut Option<Connection>,
    activity: Option<&Activity>,
    last_activity: &mut Option<Activity>,
    sent_on_conn: &mut bool,
    next_retry: &mut Instant,
) {
    let Some(c) = conn.as_ref() else {
        return;
    };
    if !c.alive() {
        *conn = None;
        *sent_on_conn = false;
        *next_retry = Instant::now();
        return;
    }
    if activity.is_some() && *sent_on_conn && last_activity.as_ref() == activity {
        return;
    }
    if c.send(activity) {
        *last_activity = activity.cloned();
        *sent_on_conn = activity.is_some();
    } else {
        *conn = None;
        *sent_on_conn = false;
        *next_retry = Instant::now() + RECONNECT_AFTER;
    }
}

fn run_worker(rx: Receiver<Command>, mut config: DiscordConfig, events: Sender<DiscordEvent>) {
    let mut conn: Option<Connection> = None;
    let mut pending: Option<Activity> = None;
    let mut last_activity: Option<Activity> = None;
    let mut sent_on_conn = false;
    let mut next_retry = Instant::now();

    loop {
        if let Some(c) = conn.as_ref() {
            if !c.alive() {
                conn = None;
                sent_on_conn = false;
                next_retry = Instant::now();
            }
        }
        if conn.is_none() && config.enabled && Instant::now() >= next_retry {
            conn = connect(&config, &events);
            sent_on_conn = false;
            if conn.is_none() {
                next_retry = Instant::now() + RECONNECT_AFTER;
            }
        }
        if conn.is_some() && pending.is_some() {
            try_send(
                &mut conn,
                pending.as_ref(),
                &mut last_activity,
                &mut sent_on_conn,
                &mut next_retry,
            );
        }

        match rx.recv_timeout(POLL_INTERVAL) {
            Ok(Command::Activity(activity)) => {
                pending = Some(activity);
                if !config.enabled {
                    continue;
                }
                if conn.is_none() {
                    conn = connect(&config, &events);
                    sent_on_conn = false;
                    if conn.is_none() {
                        next_retry = Instant::now() + RECONNECT_AFTER;
                    }
                }
                continue;
            }
            Ok(Command::Clear) => {
                pending = None;
                last_activity = None;
                if let Some(c) = conn.as_ref() {
                    if !c.send(None) {
                        conn = None;
                        next_retry = Instant::now() + RECONNECT_AFTER;
                    }
                }
                sent_on_conn = false;
                continue;
            }
            Ok(Command::JoinResponse { user_id, accept }) => {
                if let Some(c) = conn.as_ref() {
                    let cmd = if accept {
                        "SEND_ACTIVITY_JOIN_INVITE"
                    } else {
                        "CLOSE_ACTIVITY_REQUEST"
                    };
                    let _ = c.send_command(cmd, json!({ "user_id": user_id }));
                }
                continue;
            }
            Ok(Command::Configure(new_config)) => {
                let socket_changed = new_config.socket != config.socket;
                config = new_config;
                if !config.enabled {
                    if let Some(c) = conn.as_ref() {
                        let _ = c.send(None);
                    }
                    conn = None;
                    pending = None;
                    last_activity = None;
                    sent_on_conn = false;
                } else if socket_changed || conn.is_none() {
                    conn = None;
                    sent_on_conn = false;
                    next_retry = Instant::now();
                }
                continue;
            }
            Ok(Command::Shutdown) => {
                if let Some(c) = conn.as_ref() {
                    let _ = c.send(None);
                }
                return;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if conn.is_none() && config.enabled && Instant::now() >= next_retry {
                    conn = connect(&config, &events);
                    sent_on_conn = false;
                    if conn.is_none() {
                        next_retry = Instant::now() + RECONNECT_AFTER;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::time::Duration;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "animecix-discord-test-{}-{}",
            tag,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn rpc_socket_name_matches_schema_only() {
        assert!(is_rpc_socket_name("discord-ipc-0"));
        assert!(is_rpc_socket_name("discord-ipc-12"));
        assert!(!is_rpc_socket_name("discord-ipc-"));
        assert!(!is_rpc_socket_name("discord-ipc-x"));
        assert!(!is_rpc_socket_name("discord-ipc-0.sock"));
        assert!(!is_rpc_socket_name("something-else"));
    }

    #[test]
    fn flatpak_and_snap_app_ids_are_classified() {
        assert_eq!(
            app_id_from_path(Path::new(
                "/run/user/1000/.flatpak/org.equicord.equibop/xdg-run/discord-ipc-0"
            ))
            .as_deref(),
            Some("org.equicord.equibop")
        );
        assert_eq!(
            app_id_from_path(Path::new(
                "/run/user/1000/app/dev.vencord.Vesktop/discord-ipc-0"
            ))
            .as_deref(),
            Some("dev.vencord.Vesktop")
        );
        assert_eq!(
            app_id_from_path(Path::new("/run/user/1000/snap.discord/discord-ipc-0")).as_deref(),
            Some("snap.discord")
        );
        assert_eq!(
            app_id_from_path(Path::new("/run/user/1000/discord-ipc-0")),
            None
        );
    }

    #[test]
    fn discovery_finds_any_client_layout() {
        let root = temp_dir("discovery-layouts");
        let layouts = [
            ".flatpak/org.equicord.equibop/xdg-run",
            "app/dev.vencord.Vesktop",
            "snap.discord",
            "custom-client/rpc",
        ];
        let mut listeners = Vec::new();
        for (i, layout) in layouts.iter().enumerate() {
            let dir = root.join(layout);
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(format!("discord-ipc-{i}"));
            listeners.push((path.clone(), UnixListener::bind(&path).unwrap()));
        }
        let native = root.join("discord-ipc-9");
        listeners.push((native.clone(), UnixListener::bind(&native).unwrap()));

        let ignored_dir = root.join("ignored");
        std::fs::create_dir_all(&ignored_dir).unwrap();
        std::fs::write(ignored_dir.join("discord-ipc-0"), b"not a socket").unwrap();
        let wrong_name = root.join("wrong-name.sock");
        let _wrong_listener = UnixListener::bind(&wrong_name).unwrap();

        let found = discover_sockets_in(std::slice::from_ref(&root));
        let paths: Vec<PathBuf> = found.iter().map(|c| c.path.clone()).collect();
        for (path, _) in &listeners {
            assert!(paths.contains(path), "keşfedilemedi: {}", path.display());
        }
        assert!(!paths.contains(&ignored_dir.join("discord-ipc-0")));
        assert!(!paths.contains(&wrong_name));
        assert!(found.iter().all(|c| c.live), "tüm soketler canlı olmalı");

        let flatpak = found
            .iter()
            .find(|c| c.path == listeners[0].0)
            .expect("flatpak soketi");
        assert_eq!(flatpak.app_id.as_deref(), Some("org.equicord.equibop"));
        assert_eq!(flatpak.client, "Equibop");
        assert!(flatpak.display_label().contains("Equibop"));
        assert!(flatpak.display_label().contains("canlı"));

        let custom = found
            .iter()
            .find(|c| c.path == listeners[3].0)
            .expect("bilinmeyen istemci soketi");
        assert_eq!(custom.app_id, None);

        drop(listeners);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn discovery_marks_stale_sockets() {
        let root = temp_dir("discovery-stale");
        let dir = root.join(".flatpak/com.discordapp.Discord/xdg-run");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("discord-ipc-0");
        {
            let _listener = UnixListener::bind(&path).unwrap();
        }
        let found = discover_sockets_in(std::slice::from_ref(&root));
        let stale = found.iter().find(|c| c.path == path).expect("bayat soket");
        assert!(!stale.live);
        assert!(stale.display_label().contains("bayat"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn discovery_dedupes_symlinked_sockets() {
        let root = temp_dir("discovery-symlink");
        let real_dir = root.join("real");
        let alias_dir = root.join("alias");
        std::fs::create_dir_all(&real_dir).unwrap();
        std::fs::create_dir_all(&alias_dir).unwrap();
        let real = real_dir.join("discord-ipc-0");
        let _listener = UnixListener::bind(&real).unwrap();
        std::os::unix::fs::symlink(&real, alias_dir.join("discord-ipc-0")).unwrap();

        let found = discover_sockets_in(std::slice::from_ref(&root));
        assert_eq!(found.len(), 1, "symlink kopyası tekilleştirilmeli");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn test_socket_reports_ready_user() {
        let dir = temp_dir("test-socket-ready");
        let path = dir.join("discord-ipc-0");
        let listener = UnixListener::bind(&path).unwrap();
        let fake = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (op, hello) = read_frame(&mut stream).unwrap();
            assert_eq!(op, 0);
            assert_eq!(hello["client_id"], CLIENT_ID);
            write_frame(
                &mut stream,
                1,
                &json!({
                    "cmd": "DISPATCH",
                    "evt": "READY",
                    "data": { "user": { "username": "tester", "global_name": "Test Kullanıcı" } }
                }),
            )
            .unwrap();
            std::thread::sleep(Duration::from_millis(200));
        });
        assert_eq!(test_socket(&path).unwrap(), "Test Kullanıcı");
        fake.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn test_socket_rejects_missing_path() {
        let dir = temp_dir("test-socket-missing");
        assert!(test_socket(&dir.join("discord-ipc-0")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn manual_socket_file_is_used() {
        let dir = temp_dir("manual-file");
        let path = dir.join("discord-ipc-0");
        let _listener = UnixListener::bind(&path).unwrap();
        let cfg = DiscordConfig {
            enabled: true,
            socket: Some(path.to_string_lossy().into_owned()),
        };
        assert_eq!(resolve_socket_path(&cfg), Some(path));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn manual_socket_dir_scans_ipc_files() {
        let dir = temp_dir("manual-dir");
        let path = dir.join("discord-ipc-3");
        let _listener = UnixListener::bind(&path).unwrap();
        let cfg = DiscordConfig {
            enabled: true,
            socket: Some(dir.to_string_lossy().into_owned()),
        };
        assert_eq!(resolve_socket_path(&cfg), Some(path));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn manual_placeholder_expands() {
        let dir = temp_dir("manual-placeholder");
        let path = dir.join("discord-ipc-2");
        let _listener = UnixListener::bind(&path).unwrap();
        let cfg = DiscordConfig {
            enabled: true,
            socket: Some(dir.join("discord-ipc-{0}").to_string_lossy().into_owned()),
        };
        assert_eq!(resolve_socket_path(&cfg), Some(path));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn frame_roundtrip() {
        let payload = json!({ "v": 1, "client_id": CLIENT_ID });
        let bytes = encode_frame(0, &payload);
        let (op, decoded) = decode_frame(&bytes).unwrap();
        assert_eq!(op, 0);
        assert_eq!(decoded, payload);
    }

    #[test]
    fn activity_payload_has_text_and_timestamps() {
        let a = Activity {
            details: "Frieren".into(),
            state: "S01B05 · Bölüm".into(),
            start_ms: Some(1_700_000_000_000),
            end_ms: Some(1_700_001_440_000),
            large_image: None,
            large_text: Some("Frieren".into()),
            small_image: None,
            small_text: None,
            buttons: vec![],
            party: None,
            join_secret: None,
        };
        let v = activity_payload(&a);
        assert_eq!(v["details"], "Frieren");
        assert_eq!(v["state"], "S01B05 · Bölüm");
        assert_eq!(v["timestamps"]["start"], 1_700_000_000_000i64);
        assert_eq!(v["timestamps"]["end"], 1_700_001_440_000i64);
        assert_eq!(v["assets"]["large_text"], "Frieren");
    }

    #[test]
    fn activity_payload_has_watching_type_buttons_party_and_join() {
        let activity = Activity {
            details: "Frieren".into(),
            state: "S01B05".into(),
            start_ms: None,
            end_ms: None,
            large_image: Some("https://image.tmdb.org/t/p/w780/backdrop.jpg".into()),
            large_text: Some("Frieren".into()),
            small_image: None,
            small_text: None,
            buttons: vec![download_button()],
            party: Some(ActivityParty {
                id: "room-42".into(),
                size: [2, 4],
            }),
            join_secret: Some("secret-42".into()),
        };
        let payload = activity_payload(&activity);
        // Join secret varken Discord yalnızca Playing'de Ask to Join gösteriyor.
        assert_eq!(payload["type"], 0);
        assert!(payload.get("status_display_type").is_none());
        assert_eq!(
            payload["assets"]["large_image"],
            "https://image.tmdb.org/t/p/w780/backdrop.jpg"
        );
        assert_eq!(payload["party"]["id"], "room-42");
        assert_eq!(payload["party"]["size"][0], 2);
        assert_eq!(payload["party"]["size"][1], 4);
        assert_eq!(payload["secrets"]["join"], "secret-42");
        assert_eq!(payload["instance"], true);
        // Discord secrets ile buttons'ı aynı anda kabul etmiyor (5005).
        assert!(payload.get("buttons").is_none());
        assert_eq!(payload["details_url"], DOWNLOAD_URL);
        assert_eq!(payload["state_url"], DOWNLOAD_URL);
        assert_eq!(payload["assets"]["large_url"], DOWNLOAD_URL);

        let no_room = Activity {
            join_secret: None,
            party: None,
            ..activity
        };
        let payload = activity_payload(&no_room);
        assert_eq!(payload["type"], 3);
        assert_eq!(payload["status_display_type"], 2);
        assert_eq!(payload["buttons"][0]["label"], "AnimeciX Linux'u İndir");
        assert_eq!(payload["buttons"][0]["url"], DOWNLOAD_URL);
        assert!(payload.get("secrets").is_none());
        assert!(payload.get("details_url").is_none());
    }

    #[test]
    fn launch_uri_extracts_secret_query() {
        assert_eq!(
            secret_from_launch_uri("discord-1568654241290125382://join?foo=1&secret=abc_DEF-123")
                .as_deref(),
            Some("abc_DEF-123")
        );
        assert_eq!(
            secret_from_launch_uri("discord-1568654241290125382://join"),
            None
        );
    }

    #[test]
    fn playback_and_lobby_build_watching_activity_with_download_button() {
        let playback = Activity::from_playback(
            "Frieren",
            "S01B05",
            0.0,
            0.0,
            false,
            Some("https://image.tmdb.org/t/p/w780/backdrop.jpg"),
        );
        assert_eq!(
            playback.large_image.as_deref(),
            Some("https://image.tmdb.org/t/p/w780/backdrop.jpg")
        );
        assert_eq!(playback.buttons, vec![download_button()]);

        let lobby = Activity::lobby(2);
        assert_eq!(lobby.details, "Birlikte İzle odası");
        assert_eq!(lobby.state, "2/4 kişi");
        assert_eq!(lobby.large_image.as_deref(), Some(DEFAULT_LOBBY_IMAGE));
        assert_eq!(lobby.buttons, vec![download_button()]);
    }

    #[test]
    fn playback_activity_has_no_timestamps() {
        let a = Activity::from_playback("Frieren", "S01B05", 10.0, 100.0, false, None);
        assert_eq!(a.start_ms, None);
        assert_eq!(a.end_ms, None);
        let v = activity_payload(&a);
        assert!(v.get("timestamps").is_none());
    }

    #[test]
    fn playback_finished_threshold() {
        assert!(!playback_finished(99.4, 100.0));
        assert!(playback_finished(99.5, 100.0));
        assert!(playback_finished(100.0, 100.0));
        assert!(!playback_finished(100.0, 0.0));
    }

    #[test]
    fn short_or_oversized_frame_is_rejected() {
        assert!(decode_frame(&[0, 0, 0]).is_none());
        let mut bytes = vec![1, 0, 0, 0];
        bytes.extend_from_slice(&(MAX_FRAME as u32 + 1).to_le_bytes());
        assert!(decode_frame(&bytes).is_none());
    }

    #[test]
    fn long_text_is_truncated() {
        let a = Activity::from_playback(&"x".repeat(200), &"y".repeat(200), 0.0, 0.0, false, None);
        assert_eq!(a.details.chars().count(), 128);
        assert_eq!(a.state.chars().count(), 128);
    }

    #[test]
    fn episode_state_shapes() {
        assert_eq!(
            episode_state(1, 5, "Başlangıç", false),
            "S01B05 · Başlangıç"
        );
        assert_eq!(episode_state(1, 5, "", false), "S01B05");
        assert_eq!(episode_state(1, 1, "Suzume", true), "Film");
    }

    fn fake_ready_and_activity(
        listener: UnixListener,
        tx_activity: std::sync::mpsc::Sender<serde_json::Value>,
        tx_pong: std::sync::mpsc::Sender<serde_json::Value>,
        tx_clear: std::sync::mpsc::Sender<serde_json::Value>,
    ) {
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (op, hello) = read_frame(&mut stream).unwrap();
            assert_eq!(op, 0);
            assert_eq!(hello["client_id"], CLIENT_ID);
            write_frame(
                &mut stream,
                1,
                &json!({ "cmd": "DISPATCH", "evt": "READY", "data": {} }),
            )
            .unwrap();
            for expected in ["ACTIVITY_JOIN", "ACTIVITY_JOIN_REQUEST"] {
                let (op, subscribe) = read_frame(&mut stream).unwrap();
                assert_eq!(op, 1);
                assert_eq!(subscribe["cmd"], "SUBSCRIBE");
                assert_eq!(subscribe["evt"], expected);
            }
            let (op2, payload) = read_frame(&mut stream).unwrap();
            assert_eq!(op2, 1);
            let _ = tx_activity.send(payload);
            write_frame(&mut stream, 3, &json!({ "ping": 1 })).unwrap();
            let mut saw_pong = false;
            let mut saw_clear = false;
            while !(saw_pong && saw_clear) {
                let (op, frame) = match read_frame(&mut stream) {
                    Some(frame) => frame,
                    None => break,
                };
                match op {
                    4 => {
                        saw_pong = true;
                        let _ = tx_pong.send(frame);
                    }
                    1 if frame["args"]["activity"].is_null() => {
                        saw_clear = true;
                        let _ = tx_clear.send(frame);
                    }
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        });
    }

    #[test]
    fn fake_discord_receives_handshake_activity_and_pong() {
        let dir = temp_dir("fake-discord");
        let path = dir.join("discord-ipc-0");
        let listener = UnixListener::bind(&path).unwrap();
        let (tx_activity, rx_activity) = std::sync::mpsc::channel();
        let (tx_pong, rx_pong) = std::sync::mpsc::channel();
        let (tx_clear, rx_clear) = std::sync::mpsc::channel();
        fake_ready_and_activity(listener, tx_activity, tx_pong, tx_clear);
        let rpc = DiscordRpc::start(DiscordConfig {
            enabled: true,
            socket: Some(path.to_string_lossy().into_owned()),
        });
        rpc.set_activity(Activity {
            details: "Frieren".into(),
            state: "S01B05".into(),
            start_ms: None,
            end_ms: None,
            large_image: None,
            large_text: None,
            small_image: None,
            small_text: None,
            buttons: vec![],
            party: None,
            join_secret: None,
        });
        let payload = rx_activity
            .recv_timeout(Duration::from_secs(5))
            .expect("activity frame");
        assert_eq!(payload["cmd"], "SET_ACTIVITY");
        assert_eq!(payload["args"]["activity"]["details"], "Frieren");
        let pong = rx_pong
            .recv_timeout(Duration::from_secs(5))
            .expect("pong frame");
        assert_eq!(pong["ping"], 1);
        rpc.clear();
        let clear = rx_clear
            .recv_timeout(Duration::from_secs(5))
            .expect("clear frame");
        assert!(clear["args"]["activity"].is_null());
        rpc.shutdown();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn join_events_are_delivered_and_answered() {
        let dir = temp_dir("join-events");
        let path = dir.join("discord-ipc-0");
        let listener = UnixListener::bind(&path).unwrap();
        let fake = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (op, hello) = read_frame(&mut stream).unwrap();
            assert_eq!(op, 0);
            assert_eq!(hello["client_id"], CLIENT_ID);
            write_frame(
                &mut stream,
                1,
                &json!({
                    "cmd": "DISPATCH",
                    "evt": "READY",
                    "data": { "user": { "id": "1", "username": "host", "global_name": "Host" } }
                }),
            )
            .unwrap();
            for expected in ["ACTIVITY_JOIN", "ACTIVITY_JOIN_REQUEST"] {
                let (op, subscribe) = read_frame(&mut stream).unwrap();
                assert_eq!(op, 1);
                assert_eq!(subscribe["evt"], expected);
            }
            write_frame(
                &mut stream,
                1,
                &json!({
                    "cmd": "DISPATCH",
                    "evt": "ACTIVITY_JOIN_REQUEST",
                    "data": { "user": { "id": "42", "username": "guest", "global_name": "Misafir" } }
                }),
            )
            .unwrap();
            let (op, response) = read_frame(&mut stream).unwrap();
            assert_eq!(op, 1);
            assert_eq!(response["cmd"], "SEND_ACTIVITY_JOIN_INVITE");
            assert_eq!(response["args"]["user_id"], "42");
            write_frame(
                &mut stream,
                1,
                &json!({
                    "cmd": "DISPATCH",
                    "evt": "ACTIVITY_JOIN",
                    "data": { "secret": "oda-secret" }
                }),
            )
            .unwrap();
            std::thread::sleep(Duration::from_millis(300));
        });

        let rpc = DiscordRpc::start(DiscordConfig {
            enabled: true,
            socket: Some(path.to_string_lossy().into_owned()),
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut request = None;
        while request.is_none() && Instant::now() < deadline {
            for event in rpc.poll_events() {
                if let DiscordEvent::JoinRequest { user_id, user_name } = event {
                    request = Some((user_id, user_name));
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(request, Some(("42".to_string(), "Misafir".to_string())));
        rpc.respond_join("42", true);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut join = None;
        while join.is_none() && Instant::now() < deadline {
            for event in rpc.poll_events() {
                if let DiscordEvent::Join { secret, user_name } = event {
                    join = Some((secret, user_name));
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(join, Some(("oda-secret".to_string(), "Host".to_string())));
        rpc.shutdown();
        fake.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stale_socket_falls_back_to_next_candidate() {
        let dir = temp_dir("stale-fallback");
        let stale = dir.join("discord-ipc-0");
        {
            let _listener = UnixListener::bind(&stale).unwrap();
        }
        let live = dir.join("discord-ipc-1");
        let listener = UnixListener::bind(&live).unwrap();
        let (tx_activity, rx_activity) = std::sync::mpsc::channel();
        let (tx_pong, _rx_pong) = std::sync::mpsc::channel();
        let (tx_clear, _rx_clear) = std::sync::mpsc::channel();
        fake_ready_and_activity(listener, tx_activity, tx_pong, tx_clear);
        let rpc = DiscordRpc::start(DiscordConfig {
            enabled: true,
            socket: Some(dir.to_string_lossy().into_owned()),
        });
        rpc.set_activity(Activity {
            details: "Fallback".into(),
            state: "S01B01".into(),
            start_ms: None,
            end_ms: None,
            large_image: None,
            large_text: None,
            small_image: None,
            small_text: None,
            buttons: vec![],
            party: None,
            join_secret: None,
        });
        let payload = rx_activity
            .recv_timeout(Duration::from_secs(5))
            .expect("fallback activity frame");
        assert_eq!(payload["args"]["activity"]["details"], "Fallback");
        rpc.shutdown();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    #[ignore]
    fn live_discord_socket_is_detected() {
        let candidates = discover_sockets();
        assert!(!candidates.is_empty(), "Discord IPC soketi bulunamadı");
        let live = candidates
            .iter()
            .find(|c| c.live)
            .expect("canlı Discord IPC soketi bulunamadı");
        println!("canlı soket: {}", live.display_label());
        let user = test_socket(&live.path).expect("RPC el sıkışması başarısız");
        println!("RPC kullanıcısı: {user}");
    }
}
