//! Masaüstü AI komut asistanı çekirdeği.
//! Saf istek/yanıt mantığı; GTK ve uygulama durumuna dokunmaz.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MODEL: &str = "hy4-flash";
pub const API_URL: &str = "https://opencode.ai/inference/go/openai/v1/chat/completions";
pub const MODELS_URL: &str = "https://opencode.ai/inference/go/v1/models";
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
pub const SHORTCUTS: &[&str] = &["Ctrl+K", "Ctrl+Shift+K", "F4"];

pub const ALLOWED_TOOLS: &[&str] = &[
    "play_episode",
    "player_control",
    "search",
    "open_page",
    "follow",
    "favorite",
    "download_episode",
    "download_control",
    "delete_download",
    "set_setting",
    "clarify",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaybackSnapshot {
    pub title: String,
    pub season: u64,
    pub episode: u64,
    pub paused: bool,
    pub position: f64,
    pub duration: f64,
    pub volume: f64,
    pub muted: bool,
    pub song: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolCall {
    pub name: String,
    pub arguments: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Calls(Vec<ToolCall>),
    Text(String),
}

#[derive(Debug, PartialEq)]
pub enum StreamEvent {
    Delta(String),
    Done(Reply),
    Error(String),
}

pub fn system_prompt() -> &'static str {
    "Sen AnimeciX masaüstü uygulamasının komut asistanısın. Kullanıcının komutunu verilen araçlarla uygula.\n\
Kurallar:\n\
- Her komut için uygun aracı çağır; yalnızca sohbet/yardım/soru/öneri istendiğinde düz metin yanıt ver.\n\
- Yanıtlar kısa ve sade Türkçe olsun. Emoji, ünlem, dolgu sözler (Tabii, Harika, İşte vb.) kullanma. En fazla iki cümle.\n\
- Uygulama bağlamını kullan: açık sayfa, açık seri/bölüm, oynatıcı durumu. Gereksiz soru sorma.\n\
- Başlık/bölüm belirsizse veya birden çok olasılık varsa clarify aracını kısa seçeneklerle çağır.\n\
- Silme, toplu indirme ve ayar değişikliği uygulama tarafından ayrıca onaylanır; sen yine de aracı çağır.\n\
- Var olmayan özellik uydurma; bilmediğin şeyde kısa bir açıklama yap."
}

pub fn tools_schema() -> Value {
    json!([
        {
            "type": "function",
            "function": {
                "name": "play_episode",
                "description": "Seri ya da bölüm açar. Başlık verilmezse açık/oynayan seriyi veya kaldığı yerden devamı kullanır.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "title": {"type": "string", "description": "Seri adı"},
                        "season": {"type": "integer", "minimum": 0},
                        "episode": {"type": "integer", "minimum": 0},
                        "local": {"type": "boolean", "description": "İndirilmiş dosyayı doğrudan aç"},
                        "source": {"type": "string", "description": "Tercih edilen kaynak/fansub adı (opsiyonel)"},
                        "quality": {"type": "string", "enum": ["best", "1080p", "720p", "480p"], "description": "Tercih edilen oynatma kalitesi"}
                    }
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "player_control",
                "description": "Oynatıcıyı kontrol eder: duraklat, devam, baştan, ileri/geri sarma, ses, tam ekran, sonraki/önceki bölüm.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": {
                            "type": "string",
                            "enum": [
                                "pause", "resume", "toggle", "restart",
                                "seek_forward", "seek_backward", "seek_to",
                                "volume_set", "volume_up", "volume_down",
                                "mute", "unmute", "toggle_mute",
                                "fullscreen_on", "fullscreen_off", "toggle_fullscreen",
                                "next", "previous"
                            ]
                        },
                        "seconds": {"type": "number", "description": "Sarma süresi (saniye)"},
                        "value": {"type": "number", "description": "Ses yüzdesi 0-100 veya konum saniyesi"}
                    },
                    "required": ["action"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "search",
                "description": "Seri/film arar; tür, yıl, minimum puan ve sıralama uygular. Tür/yıl/puan isteklerinde bunları query'ye yazma, ilgili alanları doldur; yalnız tür/yıl/puan için query boş kalabilir.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {"type": "string"},
                        "genre": {"type": "string"},
                        "year": {"type": "integer"},
                        "min_rating": {"type": "number"},
                        "sort": {"type": "string", "enum": ["relevance", "rating", "newest"]}
                    }
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "open_page",
                "description": "Uygulama sayfası açar.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "page": {
                            "type": "string",
                            "enum": [
                                "home", "search", "favorites", "marathon", "history",
                                "stats", "settings", "downloads", "discover",
                                "calendar", "news"
                            ]
                        }
                    },
                    "required": ["page"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "follow",
                "description": "Takip listesi: yeni bölüm kontrolü, takibe ekleme veya çıkarma.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": {"type": "string", "enum": ["check_new", "add", "remove"]},
                        "title": {"type": "string", "description": "Seri adı; boşsa açık seri"}
                    },
                    "required": ["action"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "favorite",
                "description": "Favoriler: ekle, çıkar veya listeyi aç.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": {"type": "string", "enum": ["add", "remove", "open"]},
                        "title": {"type": "string", "description": "Seri adı; boşsa açık seri"}
                    },
                    "required": ["action"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "download_episode",
                "description": "Tek bölüm, belirli bölüm aralığı veya tüm sezonu indirir. Toplu indirme onay ister.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "title": {"type": "string"},
                        "season": {"type": "integer", "minimum": 0},
                        "episode": {"type": "integer", "minimum": 0},
                        "episode_from": {"type": "integer", "minimum": 0},
                        "episode_to": {"type": "integer", "minimum": 0},
                        "all_season": {"type": "boolean"},
                        "quality": {"type": "string", "enum": ["best", "1080p", "720p", "480p"]}
                    }
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "download_control",
                "description": "İndirme kuyruğunu duraklatır veya sürdürür.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": {"type": "string", "enum": ["pause_all", "resume_all", "open"]}
                    },
                    "required": ["action"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "delete_download",
                "description": "İndirilen kaydı ve dosyasını siler. Onay ister.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "title": {"type": "string"},
                        "season": {"type": "integer", "minimum": 0},
                        "episode": {"type": "integer", "minimum": 0},
                        "all": {"type": "boolean", "description": "Tüm indirmeleri sil"}
                    }
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "set_setting",
                "description": "İzinli bir ayarı değiştirir. Onay ister.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "key": {
                            "type": "string",
                            "enum": [
                                "theme", "max_parallel_downloads", "auto_next",
                                "auto_skip_outro", "embedded_skip_button",
                                "embedded_song_card", "show_intro_hint",
                                "show_music_hint", "upscale", "hwdec", "ui_scale"
                            ]
                        },
                        "value": {"type": ["string", "number", "boolean"]}
                    },
                    "required": ["key", "value"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "clarify",
                "description": "Belirsiz komutta kısa bir soru ve tıklanabilir seçenekler sorar.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "question": {"type": "string"},
                        "options": {
                            "type": "array",
                            "items": {"type": "string"},
                            "minItems": 2,
                            "maxItems": 6
                        }
                    },
                    "required": ["question", "options"]
                }
            }
        }
    ])
}

fn build_body_with_stream(command: &str, context: &Value, stream: bool) -> Value {
    let ctx = serde_json::to_string(context).unwrap_or_else(|_| "{}".to_string());
    json!({
        "model": MODEL,
        "messages": [
            {"role": "system", "content": system_prompt()},
            {"role": "user", "content": format!("Bağlam: {ctx}\nKomut: {}", command.trim())}
        ],
        "tools": tools_schema(),
        "tool_choice": "auto",
        "temperature": 0.1,
        "max_tokens": 220,
        "reasoning_effort": "none",
        "stream": stream
    })
}

#[cfg(test)]
pub fn build_body(command: &str, context: &Value) -> Value {
    build_body_with_stream(command, context, false)
}

pub fn build_stream_body(command: &str, context: &Value) -> Value {
    build_body_with_stream(command, context, true)
}

pub fn validate_call(call: &ToolCall) -> Result<(), String> {
    if !ALLOWED_TOOLS.contains(&call.name.as_str()) {
        return Err("İşlem anlaşılamadı".to_string());
    }
    if !call.arguments.is_object() {
        return Err("İşlem anlaşılamadı".to_string());
    }
    match call.name.as_str() {
        "player_control" => {
            if call
                .arguments
                .get("action")
                .and_then(Value::as_str)
                .is_none()
            {
                return Err("İşlem anlaşılamadı".to_string());
            }
        }
        "search" => {
            let has_query = call
                .arguments
                .get("query")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_some();
            let has_genre = call
                .arguments
                .get("genre")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_some();
            let has_filter = call
                .arguments
                .get("year")
                .map(Value::is_number)
                .unwrap_or(false)
                || call
                    .arguments
                    .get("min_rating")
                    .map(Value::is_number)
                    .unwrap_or(false);
            if !has_query && !has_genre && !has_filter {
                return Err("İşlem anlaşılamadı".to_string());
            }
        }
        "open_page" => {
            if call.arguments.get("page").and_then(Value::as_str).is_none() {
                return Err("İşlem anlaşılamadı".to_string());
            }
        }
        "follow" | "favorite" | "download_control" => {
            if call
                .arguments
                .get("action")
                .and_then(Value::as_str)
                .is_none()
            {
                return Err("İşlem anlaşılamadı".to_string());
            }
        }
        "set_setting" => {
            if call.arguments.get("key").and_then(Value::as_str).is_none()
                || call.arguments.get("value").is_none()
            {
                return Err("İşlem anlaşılamadı".to_string());
            }
        }
        "clarify" => {
            let options_ok = call
                .arguments
                .get("options")
                .and_then(Value::as_array)
                .map(|a| !a.is_empty())
                .unwrap_or(false);
            if !options_ok
                || call
                    .arguments
                    .get("question")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .is_none()
            {
                return Err("İşlem anlaşılamadı".to_string());
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn parse_response(v: &Value) -> Result<Reply, String> {
    if let Some(err) = v.get("error") {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("İstek başarısız");
        return Err(friendly_server_error(msg));
    }
    let msg = v
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|c| c.get("message"))
        .ok_or_else(|| "Yanıt anlaşılamadı".to_string())?;
    if let Some(calls) = msg.get("tool_calls").and_then(Value::as_array) {
        if !calls.is_empty() {
            let mut out = Vec::new();
            for c in calls {
                let f = c
                    .get("function")
                    .ok_or_else(|| "Yanıt anlaşılamadı".to_string())?;
                let name = f
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Yanıt anlaşılamadı".to_string())?
                    .to_string();
                let args = f.get("arguments").cloned().unwrap_or_else(|| json!({}));
                let args = if let Some(s) = args.as_str() {
                    serde_json::from_str::<Value>(s)
                        .map_err(|_| "Yanıt anlaşılamadı".to_string())?
                } else {
                    args
                };
                let call = ToolCall {
                    name,
                    arguments: args,
                };
                validate_call(&call)?;
                out.push(call);
            }
            return Ok(Reply::Calls(out));
        }
    }
    if let Some(text) = msg.get("content").and_then(Value::as_str) {
        let text = text.trim();
        if !text.is_empty() {
            return Ok(Reply::Text(text.to_string()));
        }
    }
    Err("Yanıt anlaşılamadı".to_string())
}

pub fn is_destructive(call: &ToolCall) -> bool {
    match call.name.as_str() {
        "delete_download" | "set_setting" => true,
        "download_episode" => {
            call.arguments
                .get("all_season")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                || call.arguments.get("episode_from").is_some()
                || call.arguments.get("episode_to").is_some()
        }
        _ => false,
    }
}

pub fn summarize_call(call: &ToolCall) -> String {
    let a = &call.arguments;
    let s = |k: &str| {
        a.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
    };
    let n = |k: &str| a.get(k).and_then(Value::as_i64);
    let title = s("title");
    match call.name.as_str() {
        "play_episode" => {
            let name = if title.is_empty() { "" } else { title };
            match (name.is_empty(), n("season"), n("episode")) {
                (false, Some(se), Some(ep)) => format!("{name} S{se} B{ep} açılıyor"),
                (false, None, Some(ep)) => format!("{name} B{ep} açılıyor"),
                (false, _, _) => format!("{name} açılıyor"),
                (true, _, Some(ep)) => format!("B{ep} açılıyor"),
                (true, _, _) => "Kaldığın yerden devam ediliyor".to_string(),
            }
        }
        "player_control" => match s("action") {
            "pause" => "Duraklatılıyor".to_string(),
            "resume" => "Devam ettiriliyor".to_string(),
            "toggle" => "Oynatma değiştiriliyor".to_string(),
            "restart" => "Baştan başlatılıyor".to_string(),
            "seek_forward" => "İleri sarılıyor".to_string(),
            "seek_backward" => "Geri sarılıyor".to_string(),
            "seek_to" => "Konuma gidiliyor".to_string(),
            "volume_set" => format!(
                "Ses %{}",
                a.get("value").and_then(Value::as_f64).unwrap_or(50.0) as i64
            ),
            "volume_up" => "Ses artırılıyor".to_string(),
            "volume_down" => "Ses kısılıyor".to_string(),
            "mute" => "Sessize alınıyor".to_string(),
            "unmute" => "Ses açılıyor".to_string(),
            "toggle_mute" => "Ses değiştiriliyor".to_string(),
            "fullscreen_on" => "Tam ekran".to_string(),
            "fullscreen_off" => "Tam ekrandan çıkılıyor".to_string(),
            "toggle_fullscreen" => "Tam ekran değiştiriliyor".to_string(),
            "next" => "Sonraki bölüm açılıyor".to_string(),
            "previous" => "Önceki bölüm açılıyor".to_string(),
            _ => "Oynatıcı".to_string(),
        },
        "search" => {
            let q = s("query");
            if q.is_empty() {
                "Aranıyor".to_string()
            } else {
                format!("Aranıyor: {q}")
            }
        }
        "open_page" => match s("page") {
            "home" => "Ana sayfa açılıyor",
            "search" => "Arama açılıyor",
            "favorites" => "Favoriler açılıyor",
            "marathon" => "Maraton açılıyor",
            "history" => "Geçmiş açılıyor",
            "stats" => "İstatistikler açılıyor",
            "settings" => "Ayarlar açılıyor",
            "downloads" => "İndirilenler açılıyor",
            "discover" => "Keşfet açılıyor",
            "calendar" => "Takvim açılıyor",
            "news" => "Haberler açılıyor",
            _ => "Sayfa açılıyor",
        }
        .to_string(),
        "follow" => match s("action") {
            "check_new" => "Takip kontrol ediliyor".to_string(),
            "add" => "Takibe ekleniyor".to_string(),
            "remove" => "Takipten çıkarılıyor".to_string(),
            _ => "Takip".to_string(),
        },
        "favorite" => match s("action") {
            "add" => "Favoriye ekleniyor".to_string(),
            "remove" => "Favoriden çıkarılıyor".to_string(),
            "open" => "Favoriler açılıyor".to_string(),
            _ => "Favori".to_string(),
        },
        "download_episode" => {
            if a.get("all_season")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                if title.is_empty() {
                    "Sezon indirilecek".to_string()
                } else {
                    format!("{title} sezonu indirilecek")
                }
            } else if n("episode_from").is_some() || n("episode_to").is_some() {
                let f = n("episode_from").unwrap_or(1);
                let t = n("episode_to").unwrap_or(f);
                format!("Bölüm {f}-{t} indirilecek")
            } else if let (Some(se), Some(ep)) = (n("season"), n("episode")) {
                if title.is_empty() {
                    format!("S{se} B{ep} indirilecek")
                } else {
                    format!("{title} S{se} B{ep} indirilecek")
                }
            } else {
                "İndirme başlatılacak".to_string()
            }
        }
        "download_control" => match s("action") {
            "pause_all" => "İndirmeler duraklatılıyor".to_string(),
            "resume_all" => "İndirmeler sürdürülüyor".to_string(),
            "open" => "İndirilenler açılıyor".to_string(),
            _ => "İndirmeler".to_string(),
        },
        "delete_download" => {
            if a.get("all").and_then(Value::as_bool).unwrap_or(false) {
                "Tüm indirmeler silinecek".to_string()
            } else if !title.is_empty() {
                match (n("season"), n("episode")) {
                    (Some(se), Some(ep)) => format!("Silinecek: {title} S{se} B{ep}"),
                    (None, Some(ep)) => format!("Silinecek: {title} B{ep}"),
                    _ => format!("Silinecek: {title}"),
                }
            } else {
                "İndirme silinecek".to_string()
            }
        }
        "set_setting" => {
            let value = a
                .get("value")
                .map(|v| match v {
                    Value::String(x) => x.clone(),
                    other => other.to_string(),
                })
                .unwrap_or_default();
            format!("Ayar değiştirilecek: {} = {}", s("key"), value)
        }
        "clarify" => s("question").to_string(),
        _ => "İşlem".to_string(),
    }
}

pub fn shortcut_matches(shortcut: &str, key_name: &str, ctrl: bool, shift: bool) -> bool {
    let k = key_name.to_ascii_lowercase();
    match shortcut {
        "Ctrl+Shift+K" => ctrl && shift && k == "k",
        "F4" => !ctrl && !shift && k == "f4",
        _ => ctrl && !shift && k == "k",
    }
}

fn session_id() -> &'static str {
    static ID: OnceLock<String> = OnceLock::new();
    ID.get_or_init(|| {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("animecix-{nanos:x}-{}", std::process::id())
    })
}

fn user_agent() -> String {
    format!("animecix/{}", crate::version::APP_VERSION)
}

fn shared_client() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .pool_idle_timeout(Duration::from_secs(300))
            .tcp_keepalive(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new())
    })
}

/// Palet açılırken OpenCode bağlantısını (TLS/pool) sıcak tut; token harcamaz.
pub fn warm_connection() {
    static WARMED: OnceLock<()> = OnceLock::new();
    WARMED.get_or_init(|| {
        std::thread::spawn(|| {
            let client = shared_client();
            let _ = client
                .get(MODELS_URL)
                .timeout(Duration::from_secs(10))
                .send()
                .map(|r| r.bytes());
        });
    });
}

fn post_chat(key: &str, body: &Value) -> Result<reqwest::blocking::Response, String> {
    shared_client()
        .post(API_URL)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(key)
        .header("x-opencode-session", session_id())
        .header(reqwest::header::USER_AGENT, user_agent())
        .header(
            reqwest::header::ACCEPT,
            "application/json, text/event-stream",
        )
        .json(body)
        .send()
        .map_err(|e| map_transport_error(&e))
}

fn error_parts(body: &str) -> (String, String) {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return (String::new(), body.trim().to_string());
    };
    let err = v.get("error").unwrap_or(&v);
    let etype = err
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let msg = err
        .get("message")
        .and_then(Value::as_str)
        .or_else(|| v.get("message").and_then(Value::as_str))
        .unwrap_or("")
        .trim()
        .to_string();
    (etype, msg)
}

fn short_detail(s: &str) -> String {
    let clean = s.replace(['\n', '\r'], " ");
    clean.chars().take(120).collect()
}

fn friendly_status_error(status: u16, body: &str) -> String {
    let (etype, msg) = error_parts(body);
    let low = format!("{etype} {msg}").to_lowercase();
    eprintln!("[ASSISTANT] HTTP {status} {etype}: {}", short_detail(&msg));
    match status {
        400 => {
            if low.contains("missingsessionid") || low.contains("missing x-opencode-session") {
                "Oturum kimliği eksik".to_string()
            } else if low.contains("model") {
                "Model kullanılamıyor".to_string()
            } else if !msg.is_empty() {
                format!("İstek reddedildi: {}", short_detail(&msg))
            } else {
                "İstek reddedildi (400)".to_string()
            }
        }
        401 => "API anahtarı geçersiz".to_string(),
        403 => {
            if low.contains("entitlement")
                || low.contains("subscription")
                || low.contains("abonelik")
            {
                "OpenCode Go aboneliği gerekli".to_string()
            } else {
                "Bu anahtar kullanılamıyor".to_string()
            }
        }
        429 => "İstek sınırı aşıldı".to_string(),
        408 | 504 => "Yanıt gecikti".to_string(),
        code => format!("Sunucu hatası ({code})"),
    }
}

fn friendly_server_error(msg: &str) -> String {
    let low = msg.to_ascii_lowercase();
    if low.contains("api key") || low.contains("unauthorized") || low.contains("invalid key") {
        "API anahtarı geçersiz".to_string()
    } else if low.contains("rate") || low.contains("quota") {
        "İstek sınırı aşıldı".to_string()
    } else if low.contains("session") {
        "Oturum kimliği eksik".to_string()
    } else {
        "İstek başarısız".to_string()
    }
}

fn map_transport_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "Yanıt gecikti".to_string()
    } else if e.is_connect() {
        "Bağlantı kurulamadı".to_string()
    } else {
        "İstek başarısız".to_string()
    }
}

struct ToolAcc {
    name: String,
    args: String,
}

fn parse_sse_stream<R: BufRead>(
    mut reader: R,
    tx: &Sender<StreamEvent>,
    cancel: &AtomicBool,
) -> Result<Option<Reply>, String> {
    let mut text = String::new();
    let mut tools: Vec<ToolAcc> = Vec::new();
    let mut line = String::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        line.clear();
        let n = reader.read_line(&mut line).map_err(|e| {
            let low = e.to_string().to_lowercase();
            if e.kind() == std::io::ErrorKind::TimedOut
                || e.kind() == std::io::ErrorKind::WouldBlock
                || low.contains("timed out")
                || low.contains("timeout")
            {
                "Yanıt gecikti".to_string()
            } else {
                "İstek başarısız".to_string()
            }
        })?;
        if n == 0 {
            break;
        }
        let l = line.trim_end_matches(['\r', '\n']);
        let Some(data) = l.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data.is_empty() {
            continue;
        }
        if data == "[DONE]" {
            break;
        }
        let v: Value = match serde_json::from_str(data) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if let Some(err) = v.get("error") {
            let msg = err
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("İstek başarısız");
            return Err(friendly_server_error(msg));
        }
        let Some(delta) = v
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|c| c.get("delta"))
        else {
            continue;
        };
        if let Some(content) = delta.get("content").and_then(Value::as_str) {
            if !content.is_empty() {
                text.push_str(content);
                let _ = tx.send(StreamEvent::Delta(content.to_string()));
            }
        }
        if let Some(arr) = delta.get("tool_calls").and_then(Value::as_array) {
            for (pos, tc) in arr.iter().enumerate() {
                let idx = tc
                    .get("index")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize)
                    .unwrap_or(pos);
                while tools.len() <= idx {
                    tools.push(ToolAcc {
                        name: String::new(),
                        args: String::new(),
                    });
                }
                let Some(f) = tc.get("function") else {
                    continue;
                };
                if let Some(name) = f.get("name").and_then(Value::as_str) {
                    if !name.is_empty() {
                        tools[idx].name.push_str(name);
                    }
                }
                if let Some(args) = f.get("arguments").and_then(Value::as_str) {
                    tools[idx].args.push_str(args);
                }
            }
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let mut calls = Vec::new();
    for t in tools {
        if t.name.is_empty() {
            continue;
        }
        let args = if t.args.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str::<Value>(&t.args).map_err(|_| "Yanıt anlaşılamadı".to_string())?
        };
        let call = ToolCall {
            name: t.name,
            arguments: args,
        };
        validate_call(&call)?;
        calls.push(call);
    }
    if !calls.is_empty() {
        return Ok(Some(Reply::Calls(calls)));
    }
    let trimmed = text.trim();
    if !trimmed.is_empty() {
        return Ok(Some(Reply::Text(trimmed.to_string())));
    }
    Err("Yanıt anlaşılamadı".to_string())
}

pub fn request_stream(
    api_key: &str,
    command: &str,
    context: &Value,
    tx: Sender<StreamEvent>,
    cancel: Arc<AtomicBool>,
) {
    let key = api_key.trim();
    if key.is_empty() {
        let _ = tx.send(StreamEvent::Error("API anahtarı gerekli".to_string()));
        return;
    }
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let resp = match post_chat(key, &build_stream_body(command, context)) {
        Ok(r) => r,
        Err(e) => {
            if !cancel.load(Ordering::Relaxed) {
                let _ = tx.send(StreamEvent::Error(e));
            }
            return;
        }
    };
    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let body = resp.text().unwrap_or_default();
        if !cancel.load(Ordering::Relaxed) {
            let _ = tx.send(StreamEvent::Error(friendly_status_error(code, &body)));
        }
        return;
    }
    let is_sse = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.contains("text/event-stream"))
        .unwrap_or(false);
    if !is_sse {
        let text = resp.text().unwrap_or_default();
        let reply = serde_json::from_str::<Value>(&text)
            .map_err(|_| "Yanıt anlaşılamadı".to_string())
            .and_then(|v| parse_response(&v));
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        match reply {
            Ok(r) => {
                let _ = tx.send(StreamEvent::Done(r));
            }
            Err(e) => {
                let _ = tx.send(StreamEvent::Error(e));
            }
        }
        return;
    }
    let reader = BufReader::new(resp);
    match parse_sse_stream(reader, &tx, &cancel) {
        Ok(Some(reply)) => {
            if !cancel.load(Ordering::Relaxed) {
                let _ = tx.send(StreamEvent::Done(reply));
            }
        }
        Ok(None) => {}
        Err(e) => {
            if !cancel.load(Ordering::Relaxed) {
                let _ = tx.send(StreamEvent::Error(e));
            }
        }
    }
}

pub fn test_connection(api_key: &str) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("API anahtarı gerekli".to_string());
    }
    let body = json!({
        "model": MODEL,
        "messages": [{"role": "user", "content": "ping"}],
        "max_tokens": 1,
        "temperature": 0.0,
        "reasoning_effort": "none"
    });
    let resp = post_chat(key, &body)?;
    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let body = resp.text().unwrap_or_default();
        return Err(friendly_status_error(code, &body));
    }
    Ok("Bağlantı kuruldu".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_has_model_effort_and_tools() {
        let body = build_body("K-On!! 2. bölümü aç", &json!({"page": "home"}));
        assert_eq!(body["model"], "hy4-flash");
        assert_eq!(body["reasoning_effort"], "none");
        assert_eq!(body["tool_choice"], "auto");
        assert!(body["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| { t["function"]["name"] == "play_episode" }));
        let user = body["messages"][1]["content"].as_str().unwrap();
        assert!(user.contains("K-On!! 2. bölümü aç"));
        assert!(user.contains("\"page\":\"home\""));
        assert_eq!(body["stream"], false);
        let stream_body = build_stream_body("K-On!! 2. bölümü aç", &json!({"page": "home"}));
        assert_eq!(stream_body["stream"], true);
    }

    #[test]
    fn parses_sse_text_and_tool_calls() {
        let (tx, rx) = std::sync::mpsc::channel();
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Merhaba \"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"dünya.\"}}]}\n\n",
            "data: [DONE]\n\n"
        );
        let reply = parse_sse_stream(BufReader::new(sse.as_bytes()), &tx, &AtomicBool::new(false))
            .unwrap()
            .unwrap();
        assert_eq!(reply, Reply::Text("Merhaba dünya.".into()));
        let events: Vec<StreamEvent> = rx.try_iter().collect();
        assert_eq!(
            events,
            vec![
                StreamEvent::Delta("Merhaba ".into()),
                StreamEvent::Delta("dünya.".into())
            ]
        );

        let (tx, _rx) = std::sync::mpsc::channel();
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"play_episode\",\"arguments\":\"{\\\"title\\\":\\\"K-On!!\\\"\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\",\\\"season\\\":2,\\\"episode\\\":10}\"}}]}}]}\n\n",
            "data: [DONE]\n\n"
        );
        let reply = parse_sse_stream(BufReader::new(sse.as_bytes()), &tx, &AtomicBool::new(false))
            .unwrap()
            .unwrap();
        let Reply::Calls(calls) = reply else {
            panic!("tool call bekleniyordu");
        };
        assert_eq!(calls[0].name, "play_episode");
        assert_eq!(calls[0].arguments["title"], "K-On!!");
        assert_eq!(calls[0].arguments["episode"], 10);
    }

    #[test]
    fn sse_cancel_returns_none() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\n";
        let reply =
            parse_sse_stream(BufReader::new(sse.as_bytes()), &tx, &AtomicBool::new(true)).unwrap();
        assert!(reply.is_none());
    }

    #[test]
    fn parses_tool_call_and_text() {
        let tool = json!({
            "choices": [{
                "message": {
                    "tool_calls": [{
                        "type": "function",
                        "function": {
                            "name": "play_episode",
                            "arguments": "{\"title\":\"K-On!!\",\"season\":2,\"episode\":10}"
                        }
                    }]
                }
            }]
        });
        let Reply::Calls(calls) = parse_response(&tool).unwrap() else {
            panic!("tool call bekleniyordu");
        };
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "play_episode");
        assert_eq!(calls[0].arguments["episode"], 10);

        let text = json!({"choices": [{"message": {"content": "Bu bölüm açık."}}]});
        assert_eq!(
            parse_response(&text).unwrap(),
            Reply::Text("Bu bölüm açık.".into())
        );
    }

    #[test]
    fn rejects_bad_or_unknown_calls() {
        let unknown = json!({
            "choices": [{"message": {"tool_calls": [{
                "function": {"name": "shell_exec", "arguments": "{}"}
            }]}}]
        });
        assert!(parse_response(&unknown).is_err());

        let bad_args = json!({
            "choices": [{"message": {"tool_calls": [{
                "function": {"name": "play_episode", "arguments": "{not json"}
            }]}}]
        });
        assert!(parse_response(&bad_args).is_err());

        let empty = json!({"choices": [{"message": {"content": "  "}}]});
        assert!(parse_response(&empty).is_err());
    }

    #[test]
    fn destructive_classification() {
        let single = ToolCall {
            name: "download_episode".into(),
            arguments: json!({"title": "K-On!!", "season": 2, "episode": 10}),
        };
        assert!(!is_destructive(&single));
        let bulk = ToolCall {
            name: "download_episode".into(),
            arguments: json!({"title": "K-On!!", "all_season": true}),
        };
        assert!(is_destructive(&bulk));
        assert!(is_destructive(&ToolCall {
            name: "delete_download".into(),
            arguments: json!({"title": "x"})
        }));
        assert!(is_destructive(&ToolCall {
            name: "set_setting".into(),
            arguments: json!({"key": "theme", "value": "koyu"})
        }));
        assert!(!is_destructive(&ToolCall {
            name: "play_episode".into(),
            arguments: json!({"title": "x"})
        }));
    }

    #[test]
    fn summaries_are_short_and_plain() {
        let c = ToolCall {
            name: "play_episode".into(),
            arguments: json!({"title": "K-On!!", "season": 2, "episode": 10}),
        };
        assert_eq!(summarize_call(&c), "K-On!! S2 B10 açılıyor");
        let c = ToolCall {
            name: "set_setting".into(),
            arguments: json!({"key": "theme", "value": "koyu"}),
        };
        assert_eq!(summarize_call(&c), "Ayar değiştirilecek: theme = koyu");
        for c in [
            ToolCall {
                name: "delete_download".into(),
                arguments: json!({}),
            },
            ToolCall {
                name: "search".into(),
                arguments: json!({"query": "K-On"}),
            },
            ToolCall {
                name: "player_control".into(),
                arguments: json!({"action": "pause"}),
            },
        ] {
            let s = summarize_call(&c);
            assert!(!s.contains('!') && !s.chars().any(|ch| ch as u32 > 0x1F000));
        }
    }

    #[test]
    fn search_accepts_filter_only_and_rejects_empty() {
        let genre_only = ToolCall {
            name: "search".into(),
            arguments: json!({"genre": "Komedi", "year": 2024}),
        };
        assert!(validate_call(&genre_only).is_ok());
        let empty = ToolCall {
            name: "search".into(),
            arguments: json!({}),
        };
        assert!(validate_call(&empty).is_err());
    }

    #[test]
    fn session_and_status_errors_are_friendly() {
        let sid = session_id();
        assert!(sid.starts_with("animecix-"));
        assert_eq!(sid, session_id());
        assert!(user_agent().starts_with("animecix/"));

        let body = r#"{"type":"error","error":{"type":"MissingSessionID","message":"Request is missing x-opencode-session"}}"#;
        assert_eq!(friendly_status_error(400, body), "Oturum kimliği eksik");
        let body = r#"{"error":{"type":"EntitlementError","message":"OpenCode Go subscription required."}}"#;
        assert_eq!(
            friendly_status_error(403, body),
            "OpenCode Go aboneliği gerekli"
        );
        assert_eq!(friendly_status_error(401, "{}"), "API anahtarı geçersiz");
        assert_eq!(friendly_status_error(429, "{}"), "İstek sınırı aşıldı");
        assert_eq!(friendly_status_error(502, "{}"), "Sunucu hatası (502)");
    }

    #[test]
    fn shortcuts_match() {
        assert!(shortcut_matches("Ctrl+K", "k", true, false));
        assert!(!shortcut_matches("Ctrl+K", "k", true, true));
        assert!(shortcut_matches("Ctrl+Shift+K", "K", true, true));
        assert!(shortcut_matches("F4", "F4", false, false));
    }
}
