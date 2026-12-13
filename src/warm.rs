//! VeilzonSubs warm istemcisi.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use percent_encoding::percent_decode_str;
use reqwest::Url;
use serde::Deserialize;

use crate::veilzonsubs::BASE_URL;

include!(concat!(env!("OUT_DIR"), "/warm_token.rs"));

pub const WARM_RETRY: Duration = Duration::from_secs(10 * 60);

pub fn embedded_token() -> Option<&'static str> {
    let token = EMBEDDED_CLIENT_WARM_TOKEN.trim();
    (!token.is_empty()).then_some(token)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WarmProgress {
    pub part: u64,
    pub parts: u64,
    pub bytes: u64,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarmResult {
    pub cached: bool,
    pub warming: bool,
    pub queued: bool,
    pub size: Option<u64>,
    pub progress: Option<WarmProgress>,
}

#[derive(Deserialize)]
struct WarmPayload {
    cached: bool,
    #[serde(default)]
    warming: bool,
    #[serde(default)]
    queued: bool,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    progress: Option<WarmProgress>,
}

/// Öncelik: ortam değişkeni > dosya > derleme zamanında gömülü değer.
///
/// Dosya satırları `export KEY=value`, yorum ve tek/çift tırnak destekler.
pub fn parse_token(
    env_value: Option<&str>,
    file_contents: Option<&str>,
    embedded: Option<&str>,
) -> Option<String> {
    if let Some(value) = env_value.and_then(normalize_token) {
        return Some(value);
    }
    let mut fallback = None;
    if let Some(file) = file_contents {
        for line in file.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let line = line.strip_prefix("export ").unwrap_or(line);
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key.trim() {
                "CLIENT_WARM_TOKEN" => {
                    if let Some(value) = normalize_token(value) {
                        return Some(value);
                    }
                }
                "WARM_TOKEN" => {
                    if let Some(value) = normalize_token(value) {
                        fallback = Some(value);
                    }
                }
                _ => {}
            }
        }
    }
    fallback.or_else(|| embedded.and_then(normalize_token))
}

fn normalize_token(raw: &str) -> Option<String> {
    let mut value = raw.trim();
    if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        value = inner;
    } else if let Some(inner) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        value = inner;
    }
    let value = value.split('#').next().unwrap_or(value).trim();
    let value = value.split_whitespace().next().unwrap_or(value).trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// Sabit yönlendirici + dosya adı; 302 hedefi çözülmez.
pub fn warm_url(filename: &str) -> Option<String> {
    endpoint_url("warm", filename)
}

pub fn status_url(filename: &str) -> Option<String> {
    endpoint_url("status", filename)
}

fn endpoint_url(endpoint: &str, filename: &str) -> Option<String> {
    let mut url = Url::parse(BASE_URL).ok()?.join(endpoint).ok()?;
    url.query_pairs_mut().append_pair("name", filename);
    Some(url.to_string())
}

/// Worker URL'sinden `K-On!/S2-03.mkv` biçimindeki yolu çıkarır.
/// Legacy host'lar ve klasörsüz yollar warm/status için kabul edilmez.
pub fn filename_from_stream_url(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let base = Url::parse(BASE_URL).ok()?;
    if parsed.host_str() != base.host_str()
        || parsed.port_or_known_default() != base.port_or_known_default()
    {
        return None;
    }
    let decoded = percent_decode_str(parsed.path()).decode_utf8_lossy();
    let name = decoded.trim_start_matches('/');
    if name.is_empty() || !name.contains('/') {
        return None;
    }
    Some(name.to_string())
}

fn parse_response(body: &str) -> Result<WarmResult, String> {
    let payload: WarmPayload =
        serde_json::from_str(body).map_err(|e| format!("JSON ayrıştırılamadı: {e}"))?;
    Ok(WarmResult {
        cached: payload.cached,
        warming: payload.warming,
        queued: payload.queued,
        size: payload.size,
        progress: payload.progress,
    })
}

fn should_attempt(last: Option<Instant>, now: Instant) -> bool {
    match last {
        None => true,
        Some(at) => now.saturating_duration_since(at) >= WARM_RETRY,
    }
}

const HTTP_TIMEOUT: Duration = Duration::from_secs(15);

fn warm_env_paths() -> Vec<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            let config = PathBuf::from(xdg);
            return vec![
                config.join("kon/client_warm.env"),
                config.join("kon/warm.env"),
            ];
        }
    }
    let Some(home) = std::env::var_os("HOME") else {
        return Vec::new();
    };
    let home = PathBuf::from(home);
    vec![
        home.join(".config/kon/client_warm.env"),
        home.join(".config/kon/warm.env"),
    ]
}

pub fn warm_token() -> Option<String> {
    let env = std::env::var("VEILZON_CLIENT_WARM_TOKEN")
        .ok()
        .or_else(|| std::env::var("VEILZON_WARM_TOKEN").ok());
    let file = warm_env_paths()
        .into_iter()
        .find_map(|path| std::fs::read_to_string(path).ok());
    parse_token(env.as_deref(), file.as_deref(), embedded_token())
}

fn attempts() -> &'static Mutex<HashMap<String, Instant>> {
    static ATTEMPTS: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    ATTEMPTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn claim_attempt(filename: &str) -> bool {
    let now = Instant::now();
    let Ok(mut map) = attempts().lock() else {
        return true;
    };
    if !should_attempt(map.get(filename).copied(), now) {
        return false;
    }
    map.insert(filename.to_string(), now);
    true
}

fn fetch_json(url: &str, token: Option<&str>) -> Result<WarmResult, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(HTTP_TIMEOUT)
        .build()
        .map_err(|e| format!("HTTP istemcisi: {e}"))?;
    let mut request = client.get(url);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request.send().map_err(|e| format!("istek: {e}"))?;
    let status = response.status();
    let body = response.text().map_err(|e| format!("yanıt: {e}"))?;
    if !status.is_success() {
        return Err(format!("HTTP {status}: {}", body.trim()));
    }
    parse_response(&body)
}

fn progress_label(progress: &WarmProgress) -> String {
    format!(
        "{}/{} ({:.1}/{:.1} MB)",
        progress.part,
        progress.parts,
        progress.bytes as f64 / 1_048_576.0,
        progress.total as f64 / 1_048_576.0
    )
}

pub fn on_play(filename: &str) {
    let Some(token) = warm_token() else {
        return;
    };
    if !claim_attempt(filename) {
        return;
    }
    let filename = filename.to_string();
    std::thread::spawn(move || {
        let Some(url) = warm_url(&filename) else {
            return;
        };
        let started = Instant::now();
        match fetch_json(&url, Some(&token)) {
            Ok(result) => eprintln!(
                "[WARM] {filename} → cached={} warming={} queued={} size={:?} ({:.0} ms)",
                result.cached,
                result.warming,
                result.queued,
                result.size,
                started.elapsed().as_secs_f64() * 1000.0
            ),
            Err(error) => eprintln!(
                "[WARM] {filename} → hata: {error} ({:.0} ms)",
                started.elapsed().as_secs_f64() * 1000.0
            ),
        }
    });
}

pub fn log_cached_for_source(url: &str) {
    let Some(filename) = filename_from_stream_url(url) else {
        return;
    };
    std::thread::spawn(move || {
        let Some(url) = status_url(&filename) else {
            return;
        };
        let started = Instant::now();
        match fetch_json(&url, None) {
            Ok(result) => {
                let detail = result
                    .progress
                    .as_ref()
                    .map(progress_label)
                    .unwrap_or_else(|| format!("size={:?}", result.size));
                eprintln!(
                    "[WARM] {filename} → cached={} warming={} {detail} ({:.0} ms)",
                    result.cached,
                    result.warming,
                    started.elapsed().as_secs_f64() * 1000.0
                );
            }
            Err(error) => eprintln!(
                "[WARM] {filename} → durum alınamadı: {error} ({:.0} ms)",
                started.elapsed().as_secs_f64() * 1000.0
            ),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "build-time token check; run with VEILZON_CLIENT_WARM_TOKEN=test-client-token"]
    fn embedded_token_comes_from_build_env() {
        assert_eq!(embedded_token(), Some("test-client-token"));
    }

    #[test]
    #[ignore = "network: needs embedded client token and worker"]
    fn embedded_token_reaches_worker() {
        let token = embedded_token().expect("gömülü token");
        let url = warm_url("K-On!/S2-01.mkv").expect("warm URL");
        let result = fetch_json(&url, Some(token)).expect("warm isteği");
        assert!(result.cached || result.warming || result.queued);
    }

    #[test]
    fn token_precedence_is_env_then_file_then_embedded() {
        assert_eq!(
            parse_token(
                Some("env-token"),
                Some("CLIENT_WARM_TOKEN=file-token"),
                Some("embedded")
            ),
            Some("env-token".into())
        );
        assert_eq!(
            parse_token(None, Some("CLIENT_WARM_TOKEN=file-token"), Some("embedded")),
            Some("file-token".into())
        );
        assert_eq!(
            parse_token(None, None, Some("embedded")),
            Some("embedded".into())
        );
    }

    #[test]
    fn token_file_supports_export_comments_and_legacy_key() {
        let file = "# yorum\nexport CLIENT_WARM_TOKEN='client-token'\nWARM_TOKEN=admin-token\n";
        assert_eq!(
            parse_token(None, Some(file), None),
            Some("client-token".into())
        );
        assert_eq!(
            parse_token(None, Some("WARM_TOKEN=admin-token\n"), None),
            Some("admin-token".into())
        );
    }

    #[test]
    fn empty_values_fall_through_to_embedded() {
        assert_eq!(
            parse_token(Some("  "), Some("CLIENT_WARM_TOKEN=\n"), Some("embedded")),
            Some("embedded".into())
        );
        assert_eq!(parse_token(None, None, None), None);
    }

    #[test]
    fn token_with_comment_and_trailing_junk_is_trimmed() {
        assert_eq!(
            parse_token(Some("abc # yorum"), None, None),
            Some("abc".into())
        );
        assert_eq!(
            parse_token(None, Some("CLIENT_WARM_TOKEN=abc def\n"), None),
            Some("abc".into())
        );
    }

    #[test]
    fn warm_and_status_urls_encode_the_series_path() {
        let warm = Url::parse(&warm_url("K-On!/S2-03.mkv").unwrap()).unwrap();
        assert_eq!(warm.path(), "/warm");
        assert_eq!(
            warm.query_pairs().find(|(k, _)| k == "name").unwrap().1,
            "K-On!/S2-03.mkv"
        );
        assert_eq!(
            Url::parse(&status_url("K-On!/S2-03.mkv").unwrap())
                .unwrap()
                .path(),
            "/status"
        );
    }

    #[test]
    fn filename_comes_only_from_worker_series_paths() {
        let worker = format!("{BASE_URL}K-On%21/S2-03.mkv");
        assert_eq!(
            filename_from_stream_url(&worker).as_deref(),
            Some("K-On!/S2-03.mkv")
        );
        let plain = format!("{BASE_URL}K-On!/S2-03.mkv");
        assert_eq!(
            filename_from_stream_url(&plain).as_deref(),
            Some("K-On!/S2-03.mkv")
        );
        assert_eq!(
            filename_from_stream_url("https://veilzonsubs-con.serveousercontent.com/S2-03.mkv"),
            None
        );
        assert_eq!(
            filename_from_stream_url("https://example.com/K-On!/S2-03.mkv"),
            None
        );
    }

    #[test]
    fn parses_warm_and_status_payloads() {
        let warming = parse_response(r#"{"cached":false,"warming":true}"#).unwrap();
        assert!(!warming.cached && warming.warming);
        let cached = parse_response(r#"{"cached":true,"size":123}"#).unwrap();
        assert!(cached.cached && !cached.warming);
        assert_eq!(cached.size, Some(123));
        assert!(parse_response("not json").is_err());
    }

    #[test]
    fn parses_queued_and_progress_fields() {
        let queued =
            parse_response(r#"{"cached":false,"warming":true,"queued":true,"size":262425229}"#)
                .unwrap();
        assert!(queued.queued);
        assert_eq!(queued.size, Some(262425229));

        let status = parse_response(
            r#"{"cached":false,"warming":true,"progress":{"part":1,"parts":16,"bytes":16777216,"total":262425229}}"#,
        )
        .unwrap();
        let progress = status.progress.expect("progress");
        assert_eq!(progress.part, 1);
        assert_eq!(progress.parts, 16);
        assert_eq!(progress.total, 262425229);
    }

    #[test]
    fn warm_fetch_sends_bearer_and_parses_warming() {
        let (base, server) = mock_server(r#"{"cached":false,"warming":true}"#);
        let result = fetch_json(
            &format!("{base}/warm?name=K-On%21%2FS2-03.mkv"),
            Some("test-client-token"),
        )
        .unwrap();
        let request = server.join().unwrap();
        assert!(request
            .to_ascii_lowercase()
            .contains("authorization: bearer test-client-token"));
        assert!(!result.cached && result.warming);
    }

    #[test]
    fn status_fetch_does_not_send_authorization() {
        let (base, server) = mock_server(r#"{"cached":true,"size":123}"#);
        let result = fetch_json(&format!("{base}/status?name=K-On%21%2FS2-03.mkv"), None).unwrap();
        let request = server.join().unwrap();
        assert!(!request.to_ascii_lowercase().contains("authorization:"));
        assert!(result.cached);
        assert_eq!(result.size, Some(123));
    }

    #[test]
    fn second_play_within_cooldown_is_skipped() {
        let name = format!("K-On!/cooldown-{}.mkv", line!());
        assert!(claim_attempt(&name));
        assert!(!claim_attempt(&name));
    }

    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    fn mock_server(response: &'static str) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                let n = stream.read(&mut chunk).unwrap();
                buf.extend_from_slice(&chunk[..n]);
                if n == 0 || buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                response.len(),
                response
            )
            .unwrap();
            stream.flush().unwrap();
            String::from_utf8_lossy(&buf).into_owned()
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn warm_retries_only_after_cooldown() {
        let now = Instant::now();
        assert!(should_attempt(None, now));
        assert!(!should_attempt(Some(now - Duration::from_secs(60)), now));
        assert!(should_attempt(
            Some(now - WARM_RETRY - Duration::from_secs(1)),
            now
        ));
    }
}
