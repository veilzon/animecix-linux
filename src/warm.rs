//! VeilzonSubs warm istemcisi.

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarmResult {
    pub cached: bool,
    pub warming: bool,
    pub size: Option<u64>,
}

#[derive(Deserialize)]
struct WarmPayload {
    cached: bool,
    #[serde(default)]
    warming: bool,
    #[serde(default)]
    size: Option<u64>,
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
    let value = value.trim();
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
        size: payload.size,
    })
}

fn should_attempt(last: Option<Instant>, now: Instant) -> bool {
    match last {
        None => true,
        Some(at) => now.saturating_duration_since(at) >= WARM_RETRY,
    }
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
