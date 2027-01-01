//! AnimeciX mobil uygulaması için Rust çekirdeği.
//!
//! Masaüstü (`src/api.rs`) mantığının mobil için sadeleştirilmiş veri katmanı:
//! ana sayfa listeleri, arama ve bölüm listesi. Sonuçlar JNI üzerinden JSON
//! olarak Kotlin'e döner (`{"ok":true,"data":...}` / `{"ok":false,"error":...}`).

mod settings;

#[path = "../../../src/calendar_feed.rs"]
#[allow(dead_code)]
mod calendar_feed;

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use jni::objects::{JClass, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde_json::{json, Value};

const BASE: &str = "https://animecix.tv";
const UA: &str = "Mozilla/5.0 (Linux; Android 14; SM-S921B) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";
const LISTS_TTL: Duration = Duration::from_secs(3 * 3600);
const EPISODES_TTL: Duration = Duration::from_secs(15 * 60);
const MOVIE_VIDEO_MAX_ITEMS: usize = 600;
const SERIES_MOVIE_FALLBACK_ITEMS: usize = 30;

// ---------------------------------------------------------------------------
// HTTP + bellek önbelleği
// ---------------------------------------------------------------------------

static HTTP: OnceLock<Result<reqwest::blocking::Client, String>> = OnceLock::new();
static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Value)>>> = OnceLock::new();

fn http() -> Result<&'static reqwest::blocking::Client, String> {
    HTTP.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(25))
            .connect_timeout(Duration::from_secs(10))
            .user_agent(UA)
            .build()
            .map_err(|e| format!("Ağ istemcisi başlatılamadı: {e}"))
    })
    .as_ref()
    .map_err(|e| e.clone())
}

fn cache() -> &'static Mutex<HashMap<String, (Instant, Value)>> {
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn fetch_json(url: &str) -> Result<Value, String> {
    fetch_json_timeout(url, 25)
}

fn fetch_json_timeout(url: &str, secs: u64) -> Result<Value, String> {
    let resp = http()?
        .get(url)
        .header("Accept", "application/json")
        .header("Referer", format!("{BASE}/"))
        .header("Origin", BASE)
        .timeout(Duration::from_secs(secs))
        .send()
        .map_err(|e| format!("Bağlantı kurulamadı: {e}"))?;
    let status = resp.status();
    let text = resp.text().map_err(|e| format!("Yanıt okunamadı: {e}"))?;
    if !status.is_success() {
        return Err(format!("Sunucu hatası (HTTP {})", status.as_u16()));
    }
    serde_json::from_str(&text).map_err(|e| format!("Sunucu yanıtı çözümlenemedi: {e}"))
}

fn fetch_text_timeout(url: &str, secs: u64) -> Result<String, String> {
    let resp = http()?
        .get(url)
        .header("Referer", format!("{BASE}/"))
        .timeout(Duration::from_secs(secs))
        .send()
        .map_err(|e| format!("Bağlantı kurulamadı: {e}"))?;
    let status = resp.status();
    let text = resp.text().map_err(|e| format!("Yanıt okunamadı: {e}"))?;
    if !status.is_success() {
        return Err(format!("Sunucu hatası (HTTP {})", status.as_u16()));
    }
    Ok(text)
}

/// Önbellekten döner; ağ hatasında eski (bayat) değeri kurtarır.
fn cached_json(key: &str, ttl: Duration, url: &str) -> Result<Value, String> {
    let now = Instant::now();
    let (fresh, stale) = {
        let map = cache().lock().unwrap_or_else(|e| e.into_inner());
        match map.get(key) {
            Some((at, v)) => {
                let age = now.saturating_duration_since(*at);
                (age < ttl, Some(v.clone()))
            }
            None => (false, None),
        }
    };
    if fresh {
        return Ok(stale.unwrap_or_else(|| Value::Null));
    }
    match fetch_json(url) {
        Ok(v) => {
            let mut map = cache().lock().unwrap_or_else(|e| e.into_inner());
            map.insert(key.to_string(), (Instant::now(), v.clone()));
            if map.len() > 64 {
                // En eski 16 kaydı at.
                let mut keys: Vec<(Instant, String)> =
                    map.iter().map(|(k, (t, _))| (*t, k.clone())).collect();
                keys.sort_by_key(|(t, _)| *t);
                for (_, k) in keys.into_iter().take(16) {
                    map.remove(&k);
                }
            }
            Ok(v)
        }
        Err(e) => match stale {
            Some(v) => Ok(v),
            None => Err(e),
        },
    }
}

// ---------------------------------------------------------------------------
// Masaüstünden taşınan yardımcılar (metin / tür / bölüm adı)
// ---------------------------------------------------------------------------

fn decode_html_entities(input: &str) -> String {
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
        out.push('&');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn tr_genre(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() {
        return String::new();
    }
    let lower = s.to_lowercase();
    let mapped = match lower.as_str() {
        "drama" | "dram" => "Dram",
        "animation" | "animasyon" => "Animasyon",
        "comedy" | "komedi" => "Komedi",
        "documentary" | "belgesel" => "Belgesel",
        "family" | "aile" => "Aile",
        "kids" | "çocuk" => "Çocuk",
        "news" | "haber" => "Haber",
        "reality" | "gerçeklik" => "Gerçeklik",
        "soap" | "pembe dizi" => "Pembe Dizi",
        "talk" | "talk show" => "Talk Show",
        "war & politics" => "Savaş & Politika",
        "western" => "Western",
        "crime" | "suç" => "Suç",
        "mystery" | "gizem" => "Gizem",
        "thriller" | "gerilim" => "Gerilim",
        "horror" | "korku" => "Korku",
        "romance" | "romantik" => "Romantik",
        "music" | "müzik" => "Müzik",
        "war" | "savaş" => "Savaş",
        "fantasy" | "fantastik" => "Fantezi",
        "science fiction" | "bilim kurgu" => "Bilim Kurgu",
        "sci-fi & fantasy" | "bilim kurgu & fantezi" => "Bilim Kurgu & Fantezi",
        "sci-fi" => "Bilim Kurgu",
        "action & adventure" | "aksiyon & macera" => "Aksiyon & Macera",
        "action" | "aksiyon" => "Aksiyon",
        "adventure" | "macera" => "Macera",
        "sports" | "spor" => "Spor",
        "slice of life" => "Günlük Yaşam",
        "supernatural" | "doğaüstü" => "Doğaüstü",
        "school" | "okul" => "Okul",
        "shounen" | "shonen" => "Shounen",
        "seinen" => "Seinen",
        "shoujo" | "shojo" => "Shoujo",
        _ => return capitalize(s),
    };
    mapped.to_string()
}

fn tmdb_sized(url: Option<&str>, size: &str) -> Option<String> {
    let u = url?.trim();
    if u.is_empty() {
        return None;
    }
    if let Some(pos) = u.find("image.tmdb.org/t/p/") {
        let start = pos + "image.tmdb.org/t/p/".len();
        if let Some(rel) = u[start..].find('/') {
            return Some(format!("{}{}{}", &u[..start], size, &u[start + rel..]));
        }
    }
    Some(u.to_string())
}

fn value_u64(v: &Value, keys: &[&str]) -> Option<u64> {
    for k in keys {
        let Some(x) = v.get(*k) else { continue };
        if let Some(n) = x.as_u64() {
            return Some(n);
        }
        if let Some(n) = x.as_i64() {
            if n >= 0 {
                return Some(n as u64);
            }
        }
        if let Some(s) = x.as_str() {
            if let Ok(n) = s.trim().parse::<u64>() {
                return Some(n);
            }
        }
    }
    None
}

fn value_i64(v: &Value, key: &str) -> Option<i64> {
    let x = v.get(key)?;
    if let Some(n) = x.as_i64() {
        return Some(n);
    }
    if let Some(n) = x.as_u64() {
        return i64::try_from(n).ok();
    }
    x.as_str()?.trim().parse::<i64>().ok()
}

fn normalized_genres(r: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let Some(arr) = r["genres"].as_array() else {
        return out;
    };
    for g in arr {
        let raw = if let Some(s) = g.as_str() {
            s.to_string()
        } else {
            g["display_name"]
                .as_str()
                .or_else(|| g["name"].as_str())
                .unwrap_or("")
                .to_string()
        };
        let mapped = tr_genre(&raw);
        let key = mapped.to_lowercase();
        // Kart/başlık satırlarında ayırt edici olmayan teknik türü ele.
        if mapped.is_empty() || key == "animasyon" || key == "animation" {
            continue;
        }
        if seen.insert(key) {
            out.push(mapped);
            if out.len() >= 6 {
                break;
            }
        }
    }
    out
}

fn title_json(r: &Value) -> Option<Value> {
    let id = value_u64(r, &["id", "title_id"])?;
    let name = decode_html_entities(r["name"].as_str().unwrap_or("").trim());
    if name.is_empty() {
        return None;
    }
    let title_type = r["title_type"].as_str().unwrap_or("").trim().to_string();
    let release_raw = r["release_date"].as_str().unwrap_or("").trim();
    let release_date = if release_raw.len() >= 10 {
        Some(release_raw[..10].to_string())
    } else if release_raw.is_empty() {
        None
    } else {
        Some(release_raw.to_string())
    };
    let year = value_i64(r, "year").or_else(|| {
        release_date
            .as_deref()
            .and_then(|s| s.get(..4))
            .and_then(|s| s.parse::<i64>().ok())
    });
    let description = {
        let d = decode_html_entities(r["description"].as_str().unwrap_or("").trim());
        if d.is_empty() {
            None
        } else if d.chars().count() > 900 {
            Some(d.chars().take(900).collect::<String>() + "…")
        } else {
            Some(d)
        }
    };
    let rating = r["tmdb_vote_average"]
        .as_f64()
        .or_else(|| r["local_vote_average"].as_f64())
        .filter(|v| *v > 0.0);
    let season_count = value_i64(r, "season_count").unwrap_or(1).max(1);
    let episode_count = value_i64(r, "episode_count").filter(|v| *v > 0);
    let runtime = value_i64(r, "runtime").filter(|v| *v > 0);
    Some(json!({
        "id": id,
        "name": name,
        "year": year,
        "titleType": title_type,
        "poster": tmdb_sized(r["poster"].as_str(), "w500"),
        "backdrop": tmdb_sized(r["backdrop"].as_str(), "w1280"),
        "description": description,
        "seasonCount": season_count,
        "episodeCount": episode_count,
        "genres": normalized_genres(r),
        "runtime": runtime,
        "releaseDate": release_date,
        "rating": rating,
    }))
}

// ---------------------------------------------------------------------------
// Ana sayfa listeleri
// ---------------------------------------------------------------------------

fn home_lists() -> Result<Value, String> {
    let d = cached_json(
        "lists",
        LISTS_TTL,
        &format!("{BASE}/secure/homepage/lists-guests"),
    )?;
    let mut categories = Vec::new();
    if let Some(lists) = d["lists"].as_array() {
        for lst in lists {
            let name = lst["name"].as_str().unwrap_or("").trim().to_string();
            if name.is_empty() {
                continue;
            }
            let mut items = Vec::new();
            let mut seen = HashSet::new();
            if let Some(arr) = lst["items"].as_array() {
                for it in arr {
                    let t = it["title_type"].as_str().unwrap_or("");
                    let m = it["model_type"].as_str().unwrap_or("");
                    if t != "anime" && t != "movie" && m != "title" {
                        continue;
                    }
                    if let Some(tv) = title_json(it) {
                        if let Some(id) = tv["id"].as_u64() {
                            if seen.insert(id) {
                                items.push(tv);
                            }
                        }
                    }
                }
            }
            if !items.is_empty() {
                categories.push(json!({ "name": name, "items": items }));
            }
        }
    }
    Ok(json!({ "categories": categories }))
}

// ---------------------------------------------------------------------------
// Arama
// ---------------------------------------------------------------------------

fn search(q: &str) -> Result<Value, String> {
    let q = q.trim();
    if q.is_empty() {
        return Ok(json!({ "items": [] }));
    }
    let encoded = utf8_percent_encode(q, NON_ALPHANUMERIC).to_string();
    let url = format!("{BASE}/secure/search/{encoded}?limit=24");
    let d = fetch_json(&url)?;
    let mut items = Vec::new();
    if let Some(results) = d["results"].as_array() {
        for r in results {
            if let Some(t) = title_json(r) {
                items.push(t);
            }
        }
    }
    Ok(json!({ "items": items }))
}

// ---------------------------------------------------------------------------
// Bölüm listesi
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Episode {
    season: u32,
    episode: u32,
    name: String,
    thumbnail: Option<String>,
}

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

fn is_generic_episode_name(name: &str, episode: u64) -> bool {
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

fn episode_display_name(raw_name: &str, description: &str, episode: u64) -> String {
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

fn dedup_episodes(mut eps: Vec<Episode>) -> Vec<Episode> {
    eps.sort_by_key(|e| (e.season, e.episode));
    let mut out: Vec<Episode> = Vec::with_capacity(eps.len());
    for ep in eps {
        match out.last_mut() {
            Some(kept) if (kept.season, kept.episode) == (ep.season, ep.episode) => {
                let kept_generic =
                    kept.name.trim().is_empty() || is_generic_episode_name(&kept.name, kept.episode as u64);
                let new_generic =
                    ep.name.trim().is_empty() || is_generic_episode_name(&ep.name, ep.episode as u64);
                if kept_generic && !new_generic {
                    *kept = ep;
                }
            }
            _ => out.push(ep),
        }
    }
    out
}

fn is_placeholder_thumbnail(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    // AnimeciX'in "random" kapak adresleri görsel değil, HTML/artalan döndürür.
    lower.contains("animecix.com/random/")
        || lower.contains("animecix.tv/random/")
        || lower.contains("animecix.com/backgrounds/")
        || lower.contains("animecix.tv/backgrounds/")
}

fn clean_thumbnail(raw: Option<&str>, tmdb_size: &str) -> Option<String> {
    let raw = raw?.trim();
    if raw.is_empty() || is_placeholder_thumbnail(raw) {
        return None;
    }
    tmdb_sized(Some(raw), tmdb_size)
}

fn fetch_season_episodes(title_id: u64, season: u64) -> Result<Vec<Episode>, String> {
    let key = format!("ep:{title_id}:{season}");
    let url = format!(
        "{BASE}/secure/related-videos?episode=1&season={season}&videoId=0&titleId={title_id}"
    );
    let d = cached_json(&key, EPISODES_TTL, &url)?;
    let mut out = Vec::new();
    if let Some(vids) = d["videos"].as_array() {
        for v in vids {
            let ep = value_u64(v, &["episode_num"]).unwrap_or(0);
            let sez = value_u64(v, &["season_num"]).unwrap_or(0);
            if ep == 0 || sez != season {
                continue;
            }
            let raw = v["name"].as_str().unwrap_or("");
            let desc = v["description"].as_str().unwrap_or("");
            out.push(Episode {
                season: sez as u32,
                episode: ep as u32,
                name: episode_display_name(raw, desc, ep),
                thumbnail: clean_thumbnail(v["thumbnail"].as_str(), "w300"),
            });
        }
    }
    Ok(out)
}

fn fetch_movie_videos(title_id: u64, max_items: usize) -> Result<Vec<Value>, String> {
    let mut merged: Vec<Value> = Vec::new();
    let mut page: u64 = 1;
    loop {
        let key = format!("mvid:{title_id}:{page}");
        let url = format!("{BASE}/secure/videos?titleId={title_id}&page={page}");
        let d = cached_json(&key, Duration::from_secs(6 * 3600), &url)?;
        if let Some(data) = d["pagination"]["data"].as_array() {
            merged.extend(data.iter().cloned());
        }
        let last = d["pagination"]["last_page"].as_u64().unwrap_or(1);
        if page >= last || merged.len() >= max_items {
            break;
        }
        page += 1;
    }
    Ok(merged)
}

fn movie_episodes_limited(title_id: u64, max_items: usize) -> Result<Vec<Episode>, String> {
    let data = fetch_movie_videos(title_id, max_items)?;
    let has_full = data.iter().any(|v| {
        v["category"].as_str() == Some("full")
            && !v["url"].as_str().unwrap_or("").is_empty()
    });
    if has_full {
        Ok(vec![Episode {
            season: 1,
            episode: 1,
            name: "Filmi izle".to_string(),
            thumbnail: None,
        }])
    } else {
        Ok(Vec::new())
    }
}

fn episodes(title_id: u64, season_count: u32, is_movie: bool) -> Result<Value, String> {
    let eps: Vec<Episode> = if is_movie {
        movie_episodes_limited(title_id, MOVIE_VIDEO_MAX_ITEMS)?
    } else {
        let seasons = season_count.max(1);
        let mut all: Vec<Episode> = Vec::new();
        let mut ok_count = 0u32;
        let mut first_err: Option<String> = None;
        for s in 1..=seasons {
            match fetch_season_episodes(title_id, s as u64) {
                Ok(mut list) => {
                    ok_count += 1;
                    all.append(&mut list);
                }
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
        let deduped = dedup_episodes(all);
        if deduped.is_empty() {
            if ok_count == 0 {
                return Err(first_err.unwrap_or_else(|| "Bölüm listesi alınamadı".to_string()));
            }
            // Seride bölüm yoksa sınırlı film kaydı yedeği (masaüstüyle aynı).
            movie_episodes_limited(title_id, SERIES_MOVIE_FALLBACK_ITEMS)?
        } else {
            deduped
        }
    };
    let arr: Vec<Value> = eps
        .into_iter()
        .map(|e| {
            json!({
                "season": e.season,
                "episode": e.episode,
                "name": e.name,
                "thumbnail": e.thumbnail,
            })
        })
        .collect();
    Ok(json!({ "episodes": arr }))
}

// ---------------------------------------------------------------------------
// Video akışı çözümleme (oynatma)
// ---------------------------------------------------------------------------

const TAU: &str = "https://tau-video.xyz";

fn parse_tau_embed(url: &str) -> Option<(String, String)> {
    if !url.contains("tau-video.xyz") {
        return None;
    }
    let rest = url.split("/embed/").nth(1)?;
    let (embed_id, vid) = match rest.split_once("?vid=") {
        Some((e, v)) => (
            e.to_string(),
            v.split('&').next().unwrap_or(v).to_string(),
        ),
        None => (rest.trim_end_matches('?').to_string(), String::new()),
    };
    if embed_id.len() >= 24 {
        Some((embed_id, vid))
    } else {
        None
    }
}

fn sibnet_referer(mp4_url: &str) -> Option<String> {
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

fn quality_rank(label: &str) -> u8 {
    match label {
        "1080p" => 0,
        "720p" => 1,
        "480p" => 2,
        _ => 3,
    }
}

fn resolve_tau(
    embed_id: &str,
    vid: &str,
    prefer: &str,
) -> Result<(String, String, Vec<String>), String> {
    let mut url = format!("{TAU}/api/video/{embed_id}");
    if !vid.is_empty() {
        url.push_str(&format!("?vid={vid}"));
    }
    let d = fetch_json_timeout(&url, 8)?;
    let arr = d["urls"]
        .as_array()
        .ok_or_else(|| "tau-video url bulunamadı".to_string())?;
    let mut urls: Vec<(String, String)> = Vec::new();
    for u in arr {
        let Some(uu) = u["url"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        let label = u["label"].as_str().unwrap_or("").to_string();
        if urls.iter().all(|(l, _)| !l.eq_ignore_ascii_case(&label)) {
            urls.push((label, uu.to_string()));
        }
    }
    if urls.is_empty() {
        return Err("tau-video url bulunamadı".to_string());
    }
    let mut qualities: Vec<String> = urls.iter().map(|(l, _)| l.clone()).collect();
    qualities.sort_by_key(|l| quality_rank(l));
    let pick = if prefer.is_empty() || prefer.eq_ignore_ascii_case("best") {
        urls.iter().min_by_key(|(l, _)| quality_rank(l))
    } else {
        urls.iter()
            .find(|(l, _)| l.eq_ignore_ascii_case(prefer))
            .or_else(|| urls.iter().min_by_key(|(l, _)| quality_rank(l)))
    };
    let (label, stream) = pick.cloned().ok_or_else(|| "tau-video url bulunamadı".to_string())?;
    Ok((stream, label, qualities))
}

/// Gömülü kaynağı doğrudan oynatılabilir URL'ye çevirir.
/// Dönüş: (mp4_url, referer, kalite, mevcut kaliteler).
fn resolve_embed_url(
    embed: &str,
    prefer: &str,
) -> Result<(String, Option<String>, String, Vec<String>), String> {
    let url = embed.trim();
    if url.is_empty() {
        return Err("Boş kaynak adresi".to_string());
    }
    if let Some((id, vid)) = parse_tau_embed(url) {
        let (stream, label, qualities) = resolve_tau(&id, &vid, prefer)?;
        return Ok((stream, None, label, qualities));
    }
    if url.contains("sibnet.ru") {
        let html = fetch_text_timeout(url, 8)?;
        if let Some(pos) = html.find("/v/") {
            if let Some(rel) = html[pos..].find(".mp4") {
                let end = pos + rel + 4;
                let path = &html[pos..end];
                let mp4 = format!("https://video.sibnet.ru{path}");
                let referer = sibnet_referer(&mp4);
                return Ok((mp4, referer, String::new(), Vec::new()));
            }
        }
        return Err("sibnet mp4 bulunamadı".to_string());
    }
    if url.contains("streamtape.com") {
        let html = fetch_text_timeout(url, 8)?;
        if html.contains("\"nofile\"") {
            return Err("streamtape videosu kaldırılmış".to_string());
        }
        if let Some(start) = html.find("get_video?id=") {
            let mut end = start + 13;
            let bytes = html.as_bytes();
            while end < bytes.len() {
                let c = bytes[end] as char;
                if c == '"' || c == '\'' || c == '<' || c == ' ' || c == ')' {
                    break;
                }
                end += 1;
            }
            let id = &html[start..end];
            if id.len() > 30 {
                return Ok((
                    format!("https://streamtape.com/{id}"),
                    None,
                    String::new(),
                    Vec::new(),
                ));
            }
        }
        return Err("streamtape çözülemedi".to_string());
    }
    let path = url.split('?').next().unwrap_or(url);
    if path.ends_with(".mp4")
        || path.ends_with(".m3u8")
        || path.ends_with(".mkv")
        || path.ends_with(".webm")
        || url.contains("veilzonsubs")
    {
        return Ok((url.to_string(), None, String::new(), Vec::new()));
    }
    let host = url
        .split("//")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or(url);
    Err(format!("{host} kaynağı şu an çözülemiyor"))
}

/// Bölüm için çevirmen puanına göre sıralanmış aday gömülü URL'ler.
fn episode_candidates(title_id: u64, episode: u64, season: u64) -> Result<Vec<String>, String> {
    let key = format!("evp:{title_id}:{season}:{episode}");
    let url = format!(
        "{BASE}/secure/episode-videos-points?titleId={title_id}&episode={episode}&season={season}"
    );
    let d = cached_json(&key, Duration::from_secs(1800), &url)?;
    let videos = d["videos"].as_array().cloned().unwrap_or_default();
    if videos.is_empty() {
        return Ok(Vec::new());
    }
    let points = &d["translatorPoints"];
    // (template, puan, toplam oy, hepsi onaylı mı, videolar)
    let mut groups: Vec<(i64, f64, i64, bool, Vec<Value>)> = Vec::new();
    for v in &videos {
        let tpl = v["template"].as_i64().unwrap_or(0);
        let point = points[tpl.to_string()].as_f64().unwrap_or(0.0);
        let votes = v["positive_votes"].as_i64().unwrap_or(0);
        let approved = v["approved"].as_bool().unwrap_or(false);
        if let Some(g) = groups.iter_mut().find(|g| g.0 == tpl) {
            if point > g.1 {
                g.1 = point;
            }
            g.2 += votes;
            if !approved {
                g.3 = false;
            }
            g.4.push(v.clone());
        } else {
            groups.push((tpl, point, votes, approved, vec![v.clone()]));
        }
    }
    groups.sort_by(|a, b| {
        b.3.cmp(&a.3)
            .then_with(|| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| b.2.cmp(&a.2))
    });
    let mut candidates: Vec<String> = Vec::new();
    for (_, _, _, _, mut mirrors) in groups {
        mirrors.sort_by(|a, b| {
            let aa = a["approved"].as_bool().unwrap_or(false);
            let ab = b["approved"].as_bool().unwrap_or(false);
            let ta = a["url"]
                .as_str()
                .unwrap_or("")
                .contains("tau-video.xyz");
            let tb = b["url"]
                .as_str()
                .unwrap_or("")
                .contains("tau-video.xyz");
            let va = a["positive_votes"].as_i64().unwrap_or(0);
            let vb = b["positive_votes"].as_i64().unwrap_or(0);
            ab.cmp(&aa).then_with(|| tb.cmp(&ta)).then_with(|| vb.cmp(&va))
        });
        for v in mirrors {
            let u = v["url"].as_str().unwrap_or("").trim().to_string();
            if !u.is_empty() && !candidates.contains(&u) {
                candidates.push(u);
            }
            if candidates.len() >= 10 {
                break;
            }
        }
        if candidates.len() >= 10 {
            break;
        }
    }
    Ok(candidates)
}

/// Bölüm kaydı yoksa `best-video` yönlendirmesinden tau embed'i çıkarır.
fn best_video_candidate(title_id: u64, episode: u64, season: u64) -> Result<String, String> {
    let url = format!(
        "{BASE}/secure/best-video?titleId={title_id}&episode={episode}&season={season}"
    );
    let resp = http()?
        .get(&url)
        .header("Accept", "application/json")
        .header("Referer", format!("{BASE}/"))
        .timeout(Duration::from_secs(10))
        .send()
        .map_err(|e| format!("best-video: {e}"))?;
    let final_url = resp.url().to_string();
    if let Some((id, vid)) = parse_tau_embed(&final_url) {
        return Ok(format!(
            "{TAU}/embed/{id}{}",
            if vid.is_empty() {
                String::new()
            } else {
                format!("?vid={vid}")
            }
        ));
    }
    if let Some(pos) = final_url.find("/embed/") {
        let rest = &final_url[pos + 7..];
        let id: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        if id.len() >= 24 {
            let vid = final_url
                .split("vid=")
                .nth(1)
                .unwrap_or("")
                .split('&')
                .next()
                .unwrap_or("");
            return Ok(format!("{TAU}/embed/{}?vid={}", &id[..24], vid));
        }
    }
    Err(format!("embed bulunamadı: {final_url}"))
}

/// TauVideo'nun 20 saniyelik kare önizlemelerinden kapak için birini seçer.
/// Ortadaki kare genellikle açılış/kapanış yazısından çok sahneyi gösterir.
fn pick_tau_thumbnail(d: &Value) -> Option<String> {
    let thumbs = d["thumbnails"].as_object()?;
    if thumbs.is_empty() {
        return None;
    }
    let duration = d["duration"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(0.0);
    let target = if duration > 0.0 { duration * 0.5 } else { 600.0 };
    let mut best: Option<(f64, String)> = None;
    for (key, value) in thumbs {
        let Ok(secs) = key.trim().parse::<f64>() else {
            continue;
        };
        if !secs.is_finite() || secs <= 0.0 {
            continue;
        }
        let Some(url) = value
            .as_str()
            .map(str::trim)
            .filter(|u| !u.is_empty())
        else {
            continue;
        };
        let dist = (secs - target).abs();
        if best.as_ref().map(|(d, _)| dist < *d).unwrap_or(true) {
            best = Some((dist, url.to_string()));
        }
    }
    best.map(|(_, url)| url)
}

const THUMB_CDN: &str = "https://cdn.mangacix.net/file/tau-video/thb";
// 30 = 10. dakika (12 ve 24 dakikalık bölümlerin çoğunda geçerli),
// sonrakiler kısa bölümler için yedek.
const THUMB_INDEXES: [u32; 4] = [30, 12, 4, 0];

fn cdn_thumbnail_urls(embed_id: &str) -> Vec<String> {
    THUMB_INDEXES
        .iter()
        .map(|index| format!("{THUMB_CDN}/{embed_id}-{index}.jpg"))
        .collect()
}

fn thumb_head_ok(url: &str) -> bool {
    let Ok(client) = http() else {
        return false;
    };
    let Ok(resp) = client
        .head(url)
        .header("Referer", format!("{BASE}/"))
        .timeout(Duration::from_secs(6))
        .send()
    else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    resp.headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.starts_with("image/"))
        .unwrap_or(true)
}

fn tau_thumbnail_for_embed(embed: &str) -> Option<String> {
    let (embed_id, vid) = parse_tau_embed(embed)?;
    let mut url = format!("{TAU}/api/video/{embed_id}");
    if !vid.is_empty() {
        url.push_str(&format!("?vid={vid}"));
    }
    let resp = http()
        .ok()?
        .get(&url)
        .header("Accept", "application/json")
        .header("Referer", format!("{BASE}/"))
        .timeout(Duration::from_secs(8))
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let d: Value = resp.json().ok()?;
    pick_tau_thumbnail(&d)
}

/// Kapak adresini doğrudan TauVideo CDN'inden kurar; API kotasına takılmaz.
fn cdn_thumbnail_for_embed(embed: &str) -> Option<String> {
    let (embed_id, _) = parse_tau_embed(embed)?;
    for url in cdn_thumbnail_urls(&embed_id) {
        if thumb_head_ok(&url) {
            return Some(url);
        }
    }
    tau_thumbnail_for_embed(embed)
}

/// Bölüm kapağı olmayan kayıtlar için TauVideo kare önizlemesini bulur.
fn episode_thumbnail(
    title_id: u64,
    season: u64,
    episode: u64,
    is_movie: bool,
) -> Result<Value, String> {
    let mut candidates: Vec<String> = Vec::new();
    if is_movie {
        if let Ok(data) = fetch_movie_videos(title_id, MOVIE_VIDEO_MAX_ITEMS) {
            for item in data.iter() {
                if item["category"].as_str() == Some("full") {
                    if let Some(url) = item["url"].as_str().filter(|u| !u.is_empty()) {
                        candidates.push(url.to_string());
                    }
                }
            }
        }
    } else {
        if let Ok(list) = episode_candidates(title_id, episode, season) {
            candidates.extend(
                list.into_iter()
                    .filter(|u| parse_tau_embed(u).is_some()),
            );
        }
        if candidates.is_empty() {
            if let Ok(candidate) = best_video_candidate(title_id, episode, season) {
                candidates.push(candidate);
            }
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    for candidate in candidates {
        let Some((embed_id, _)) = parse_tau_embed(&candidate) else {
            continue;
        };
        if !seen.insert(embed_id) {
            continue;
        }
        if let Some(url) = cdn_thumbnail_for_embed(&candidate) {
            return Ok(json!({ "thumbnail": url }));
        }
    }
    Ok(json!({ "thumbnail": Value::Null }))
}

fn movie_candidates(title_id: u64) -> Result<Vec<String>, String> {
    let data = fetch_movie_videos(title_id, MOVIE_VIDEO_MAX_ITEMS)?;
    let mut full: Vec<&Value> = data
        .iter()
        .filter(|v| {
            v["category"].as_str() == Some("full")
                && !v["url"].as_str().unwrap_or("").is_empty()
        })
        .collect();
    full.sort_by(|a, b| {
        let ta = a["url"].as_str().unwrap_or("").contains("tau-video.xyz");
        let tb = b["url"].as_str().unwrap_or("").contains("tau-video.xyz");
        tb.cmp(&ta).then_with(|| {
            let va = a["positive_votes"].as_i64().unwrap_or(0);
            let vb = b["positive_votes"].as_i64().unwrap_or(0);
            vb.cmp(&va)
        })
    });
    Ok(full
        .into_iter()
        .take(10)
        .map(|v| v["url"].as_str().unwrap_or("").to_string())
        .collect())
}

fn resolve_video(
    title_id: u64,
    episode: u64,
    season: u64,
    is_movie: bool,
    prefer: &str,
) -> Result<Value, String> {
    let veilzon = if is_movie {
        None
    } else {
        veilzon_entry_for(title_id, season, episode)
    };
    let mut candidates: Vec<String> = Vec::new();
    if let Some(v) = &veilzon {
        candidates.push(v.url.clone());
    }
    if is_movie {
        candidates.extend(movie_candidates(title_id)?);
    } else {
        let anime_candidates = match episode_candidates(title_id, episode, season) {
            Ok(c) => c,
            Err(e) => {
                if candidates.is_empty() {
                    return Err(e);
                }
                Vec::new()
            }
        };
        let had_anime = !anime_candidates.is_empty();
        candidates.extend(anime_candidates);
        if !had_anime {
            match best_video_candidate(title_id, episode, season) {
                Ok(c) => candidates.push(c),
                Err(e) => {
                    if candidates.is_empty() {
                        return Err(e);
                    }
                }
            }
        }
    }
    if candidates.is_empty() {
        return Err("Video kaynağı bulunamadı".to_string());
    }
    let mut last_err: Option<String> = None;
    for embed in candidates.into_iter().take(10) {
        match resolve_embed_url(&embed, prefer) {
            Ok((url, referer, quality, qualities)) => {
                return Ok(json!({
                    "url": url,
                    "embed": embed,
                    "quality": quality,
                    "referer": referer,
                    "qualities": qualities,
                }));
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| "Video kaynağı çözülemedi".to_string()))
}

// ---------------------------------------------------------------------------
// VeilzonSubs (kendi 1080p HEVC + ASS kaynağımız)
// ---------------------------------------------------------------------------

const VEILZON_BASE: &str = "https://veilzonsubs.yasar-123-sevda.workers.dev/";
const VEILZON_KON_ID: u64 = 7889;
const VEILZON_TEMPLATE_ID: i64 = -7_889_001;
const VEILZON_TTL: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Debug)]
struct VeilzonFile {
    path: String,
    url: String,
}

static VEILZON_CACHE: OnceLock<Mutex<Option<(Instant, Vec<VeilzonFile>)>>> = OnceLock::new();

fn veilzon_cache() -> &'static Mutex<Option<(Instant, Vec<VeilzonFile>)>> {
    VEILZON_CACHE.get_or_init(|| Mutex::new(None))
}

fn parse_veilzon_catalog(html: &str) -> Vec<VeilzonFile> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = html;
    while let Some(pos) = rest.find("href") {
        let after = &rest[pos + 4..];
        let Some(eq) = after.find('=') else { break };
        let after_eq = after[eq + 1..].trim_start();
        let quote = after_eq.chars().next().unwrap_or(' ');
        if quote != '"' && quote != '\'' {
            rest = &after[eq + 1..];
            continue;
        }
        let body = &after_eq[1..];
        let Some(end) = body.find(quote) else { break };
        let raw = &body[..end];
        rest = &body[end + 1..];
        if raw.starts_with("http") {
            continue;
        }
        let decoded = percent_encoding::percent_decode_str(raw)
            .decode_utf8_lossy()
            .to_string();
        let path = decoded
            .split('?')
            .next()
            .unwrap_or(&decoded)
            .trim_start_matches('/')
            .to_string();
        let lower = path.to_ascii_lowercase();
        if !lower.ends_with(".mkv") || !seen.insert(lower) {
            continue;
        }
        let url = if raw.starts_with('/') {
            format!("{VEILZON_BASE}{}", &raw[1..])
        } else {
            format!("{VEILZON_BASE}{raw}")
        };
        out.push(VeilzonFile { path, url });
    }
    out
}

fn veilzon_catalog() -> Vec<VeilzonFile> {
    {
        let guard = veilzon_cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, files)) = guard.as_ref() {
            if at.elapsed() < VEILZON_TTL {
                return files.clone();
            }
        }
    }
    match fetch_text_timeout(VEILZON_BASE, 12) {
        Ok(html) => {
            let files = parse_veilzon_catalog(&html);
            if !files.is_empty() {
                let mut guard = veilzon_cache().lock().unwrap_or_else(|e| e.into_inner());
                *guard = Some((Instant::now(), files.clone()));
                return files;
            }
        }
        Err(_) => {}
    }
    let guard = veilzon_cache().lock().unwrap_or_else(|e| e.into_inner());
    guard
        .as_ref()
        .map(|(_, files)| files.clone())
        .unwrap_or_default()
}

fn veilzon_entry_for(title_id: u64, season: u64, episode: u64) -> Option<VeilzonFile> {
    let files = veilzon_catalog();
    if files.is_empty() {
        return None;
    }
    // Yeni eklenenler: "<animecixId>-<slug>/S01E02.mkv"
    let prefix = format!("{title_id}-");
    let suffix = format!("s{season:02}e{episode:02}.mkv");
    if let Some(f) = files.iter().find(|f| {
        let lower = f.path.to_ascii_lowercase();
        let mut parts = lower.split('/');
        let folder = parts.next().unwrap_or("");
        let file = parts.last().unwrap_or("");
        folder.starts_with(&prefix) && file == suffix
    }) {
        return Some(f.clone());
    }
    // Eski K-On!! eşlemesi (HEVC klasörü tercih edilir, yoksa VVC).
    if title_id == VEILZON_KON_ID {
        let filename: Option<String> = match season {
            1 if episode == 0 || episode == 14 => Some("S1-OVA.mkv".to_string()),
            2 if (1..=26).contains(&episode) => Some(format!("S2-{episode:02}.mkv")),
            2 => Some("S2-OVA.mkv".to_string()),
            _ => None,
        };
        if let Some(name) = filename {
            for folder in ["K-On!", "K-On-VVC"] {
                let target = format!("{folder}/{name}").to_ascii_lowercase();
                if let Some(f) = files
                    .iter()
                    .find(|f| f.path.to_ascii_lowercase() == target)
                {
                    return Some(f.clone());
                }
            }
        }
    }
    None
}

fn source_host_hint(url: &str) -> String {
    let u = url.to_lowercase();
    if u.contains("tau-video.xyz") {
        "tau-video".to_string()
    } else if u.contains("sibnet.ru") {
        "sibnet.ru".to_string()
    } else if u.contains("streamtape.com") {
        "streamtape.com".to_string()
    } else if u.contains("veilzonsubs") {
        "veilzonsubs".to_string()
    } else {
        url.split("//")
            .nth(1)
            .and_then(|s| s.split('/').next())
            .unwrap_or("kaynak")
            .to_string()
    }
}

fn translator_names() -> HashMap<i64, String> {
    let mut out = HashMap::new();
    let Ok(d) = cached_json(
        "translators:list",
        Duration::from_secs(86_400),
        &format!("{BASE}/secure/translators"),
    ) else {
        return out;
    };
    if let Some(arr) = d.as_array() {
        for t in arr {
            let Some(id) = t["id"].as_i64() else {
                continue;
            };
            let name = t["name"].as_str().unwrap_or("").trim();
            let alt = t["translator"].as_str().unwrap_or("").trim();
            let label = if !name.is_empty() { name } else { alt };
            if !label.is_empty() {
                out.insert(id, label.to_string());
            }
        }
    }
    out
}

fn mirror_json(v: &Value) -> Option<Value> {
    let url = v["url"].as_str().unwrap_or("").trim();
    if url.is_empty() {
        return None;
    }
    Some(json!({
        "id": v["id"].as_u64().unwrap_or(0),
        "url": url,
        "host": source_host_hint(url),
        "quality": v["quality"].as_str().unwrap_or(""),
        "approved": v["approved"].as_bool().unwrap_or(false),
    }))
}

fn series_sources(title_id: u64, episode: u64, season: u64) -> Result<Vec<Value>, String> {
    let key = format!("evp:{title_id}:{season}:{episode}");
    let url = format!(
        "{BASE}/secure/episode-videos-points?titleId={title_id}&episode={episode}&season={season}"
    );
    let d = cached_json(&key, Duration::from_secs(1800), &url)?;
    let videos = d["videos"].as_array().cloned().unwrap_or_default();
    if videos.is_empty() {
        return Ok(Vec::new());
    }
    let points = &d["translatorPoints"];
    let translators = translator_names();
    // (template, ad, puan, toplam oy, hepsi onaylı mı, kaynaklar)
    let mut groups: Vec<(i64, String, f64, i64, bool, Vec<Value>)> = Vec::new();
    for v in &videos {
        let tpl = v["template"].as_i64().unwrap_or(0);
        let point = points[tpl.to_string()].as_f64().unwrap_or(0.0);
        let votes = v["positive_votes"].as_i64().unwrap_or(0);
        let approved = v["approved"].as_bool().unwrap_or(false);
        let fallback_name = {
            let extra = v["extra"].as_str().unwrap_or("").trim();
            if extra.is_empty() {
                format!("Çevirmen {tpl}")
            } else {
                extra.to_string()
            }
        };
        let name = translators.get(&tpl).cloned().unwrap_or(fallback_name);
        if let Some(g) = groups.iter_mut().find(|g| g.0 == tpl) {
            if point > g.2 {
                g.2 = point;
            }
            g.3 += votes;
            if !approved {
                g.4 = false;
            }
            g.5.push(v.clone());
        } else {
            groups.push((tpl, name, point, votes, approved, vec![v.clone()]));
        }
    }
    groups.sort_by(|a, b| {
        b.4.cmp(&a.4)
            .then_with(|| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| b.3.cmp(&a.3))
    });
    let mut out = Vec::new();
    for (tpl, name, rating, votes, approved_only, mut mirrors) in groups {
        mirrors.sort_by(|a, b| {
            let aa = a["approved"].as_bool().unwrap_or(false);
            let ab = b["approved"].as_bool().unwrap_or(false);
            let ta = a["url"].as_str().unwrap_or("").contains("tau-video.xyz");
            let tb = b["url"].as_str().unwrap_or("").contains("tau-video.xyz");
            let va = a["positive_votes"].as_i64().unwrap_or(0);
            let vb = b["positive_votes"].as_i64().unwrap_or(0);
            ab.cmp(&aa).then_with(|| tb.cmp(&ta)).then_with(|| vb.cmp(&va))
        });
        let mut mirror_values = Vec::new();
        for v in mirrors {
            if let Some(m) = mirror_json(&v) {
                mirror_values.push(m);
            }
        }
        if !mirror_values.is_empty() {
            out.push(json!({
                "templateId": tpl,
                "name": name,
                "rating": rating,
                "votes": votes,
                "approvedOnly": approved_only,
                "mirrors": mirror_values,
            }));
        }
    }
    Ok(out)
}

fn movie_sources(title_id: u64) -> Result<Vec<Value>, String> {
    let data = fetch_movie_videos(title_id, MOVIE_VIDEO_MAX_ITEMS)?;
    let mut full: Vec<Value> = data
        .into_iter()
        .filter(|v| {
            v["category"].as_str() == Some("full")
                && !v["url"].as_str().unwrap_or("").is_empty()
        })
        .collect();
    if full.is_empty() {
        return Ok(Vec::new());
    }
    full.sort_by(|a, b| {
        let ta = a["url"].as_str().unwrap_or("").contains("tau-video.xyz");
        let tb = b["url"].as_str().unwrap_or("").contains("tau-video.xyz");
        let va = a["positive_votes"].as_i64().unwrap_or(0);
        let vb = b["positive_votes"].as_i64().unwrap_or(0);
        tb.cmp(&ta).then_with(|| vb.cmp(&va))
    });
    let mut mirrors = Vec::new();
    let mut votes = 0i64;
    let mut approved_only = true;
    for v in full.into_iter().take(12) {
        if let Some(m) = mirror_json(&v) {
            mirrors.push(m);
        }
        votes += v["positive_votes"].as_i64().unwrap_or(0);
        if !v["approved"].as_bool().unwrap_or(false) {
            approved_only = false;
        }
    }
    if mirrors.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![json!({
        "templateId": -1,
        "name": "Film kaynakları",
        "rating": 0.0,
        "votes": votes,
        "approvedOnly": approved_only,
        "mirrors": mirrors,
    })])
}

fn sources(title_id: u64, episode: u64, season: u64, is_movie: bool) -> Result<Value, String> {
    let veilzon = if is_movie {
        None
    } else {
        veilzon_entry_for(title_id, season, episode)
    };
    let mut groups = if is_movie {
        movie_sources(title_id)?
    } else {
        match series_sources(title_id, episode, season) {
            Ok(g) => g,
            Err(e) => {
                if veilzon.is_some() {
                    Vec::new()
                } else {
                    return Err(e);
                }
            }
        }
    };
    if let Some(v) = veilzon {
        groups.insert(
            0,
            json!({
                "templateId": VEILZON_TEMPLATE_ID,
                "name": "VeilzonSubs",
                "rating": 5.0,
                "votes": 0,
                "approvedOnly": true,
                "mirrors": [{
                    "id": 1,
                    "url": v.url,
                    "host": "veilzonsubs",
                    "quality": "1080p",
                    "approved": true,
                }],
            }),
        );
    }
    Ok(json!({ "groups": groups }))
}

fn resolve_embed_only(embed: &str, prefer: &str) -> Result<Value, String> {
    let (url, referer, quality, qualities) = resolve_embed_url(embed, prefer)?;
    Ok(json!({
        "url": url,
        "embed": embed.trim(),
        "quality": quality,
        "referer": referer,
        "qualities": qualities,
    }))
}

// ---------------------------------------------------------------------------
// İntro/outro atlama planı + şarkı bilgisi (tau most-sought)
// ---------------------------------------------------------------------------

const DEFAULT_PLAYER_SECRET: &str = "t4u_pl4y3r_s3cr3t_k3y";

fn hmac_sha256_hex(key: &str, message: &str) -> String {
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, key.as_bytes());
    let tag = ring::hmac::sign(&key, message.as_bytes());
    tag.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn valid_song_url(raw: &str) -> Option<String> {
    let url = raw.trim();
    if !url.starts_with("https://") || url.contains([' ', '\'', '"', '\n', '\r']) {
        return None;
    }
    let host = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("");
    matches!(host, "open.spotify.com" | "music.apple.com" | "lis.tn")
        .then(|| url.to_string())
}

fn parse_skip_song(v: &Value) -> Option<Value> {
    if !v.is_object() {
        return None;
    }
    let title = v["title"].as_str().unwrap_or("").trim();
    let artist = v["artist"].as_str().unwrap_or("").trim();
    if title.is_empty() && artist.is_empty() {
        return None;
    }
    let url = ["spotify_url", "apple_music_url", "song_link"]
        .iter()
        .filter_map(|key| v[*key].as_str())
        .find_map(valid_song_url);
    Some(json!({
        "title": title,
        "artist": artist,
        "url": url,
    }))
}

fn parse_skip_range(v: &Value, key: &str) -> Option<(f64, f64)> {
    let seg = &v[key];
    let from = seg["from"].as_f64()?;
    let to = seg["to"].as_f64()?;
    if from >= 0.0 && to > from && to - from >= 5.0 && to <= 86_400.0 {
        Some((from, to))
    } else {
        None
    }
}

fn parse_skip_payload(v: &Value) -> Value {
    let intro = parse_skip_range(v, "intro");
    let outro = parse_skip_range(v, "outro");
    let opening = parse_skip_song(&v["music"]);
    let ending = parse_skip_song(&v["outro_music"]);
    json!({
        "introFrom": intro.map(|x| x.0),
        "introTo": intro.map(|x| x.1),
        "outroFrom": outro.map(|x| x.0),
        "outroTo": outro.map(|x| x.1),
        "openingSong": opening,
        "endingSong": ending,
    })
}

/// Bölüm süresine göre bariz hatalı API aralıklarını eler: intro ilk %45'te,
/// outro son %55'te olmalı. (Örn. 24 dk'lık bölümde 19:35 "intro" kaydı.)
fn sanitize_skip_times(out: &mut Value, duration: f64) {
    if !(duration > 60.0) {
        return;
    }
    let late_intro = out["introFrom"]
        .as_f64()
        .map(|from| from > duration * 0.45)
        .unwrap_or(false);
    if late_intro {
        out["introFrom"] = Value::Null;
        out["introTo"] = Value::Null;
    }
    let early_outro = out["outroFrom"]
        .as_f64()
        .map(|from| from < duration * 0.45)
        .unwrap_or(false);
    if early_outro {
        out["outroFrom"] = Value::Null;
        out["outroTo"] = Value::Null;
    }
}

fn tau_skip_plan(embed: &str) -> Result<Value, String> {
    let (embed_id, vid) = parse_tau_embed(embed)
        .ok_or_else(|| "tau embed bulunamadı".to_string())?;
    let mut url = format!("{TAU}/api/video/{embed_id}");
    if !vid.is_empty() {
        url.push_str(&format!("?vid={vid}"));
    }
    let d = fetch_json_timeout(&url, 8)?;
    let str_field = |key: &str| -> String {
        d[key]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| d[key].as_u64().map(|n| n.to_string()).unwrap_or_default())
    };
    let tau_id = d["_id"].as_str().unwrap_or("").trim().to_string();
    let title_id = str_field("title_id");
    let translator = str_field("translator");
    if tau_id.is_empty() || title_id.is_empty() || translator.is_empty() {
        return Err("tau meta eksik".to_string());
    }
    let season = str_field("season_number");
    let episode = str_field("episode_number");
    let slug = format!("{title_id}_{season}_{episode}_{translator}");
    let sig = hmac_sha256_hex(DEFAULT_PLAYER_SECRET, &slug);
    let most_sought = format!("{TAU}/api/most-sought/{slug}?tauId={tau_id}");
    let resp = http()?
        .get(&most_sought)
        .header("Accept", "application/json")
        .header("x-player-sig", sig)
        .header("Referer", format!("{BASE}/"))
        .timeout(Duration::from_secs(8))
        .send()
        .map_err(|e| format!("most-sought: {e}"))?;
    let status = resp.status();
    let text = resp.text().map_err(|e| format!("most-sought yanıtı: {e}"))?;
    if !status.is_success() {
        return Err(format!("most-sought HTTP {}", status.as_u16()));
    }
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| format!("most-sought çözümlenemedi: {e}"))?;
    let mut out = parse_skip_payload(&v);
    sanitize_skip_times(&mut out, d["duration"].as_f64().unwrap_or(0.0));
    Ok(out)
}

fn skip_plan(
    title_id: u64,
    season: u64,
    episode: u64,
    is_movie: bool,
    embed: &str,
) -> Result<Value, String> {
    let mut last_err: Option<String> = None;
    let try_embed = |candidate: &str, last_err: &mut Option<String>| -> Option<Value> {
        if parse_tau_embed(candidate).is_none() {
            return None;
        }
        match tau_skip_plan(candidate) {
            Ok(plan) => Some(plan),
            Err(e) => {
                *last_err = Some(e);
                None
            }
        }
    };
    if let Some(plan) = try_embed(embed, &mut last_err) {
        return Ok(plan);
    }
    if is_movie {
        if let Ok(data) = fetch_movie_videos(title_id, MOVIE_VIDEO_MAX_ITEMS) {
            for item in data.iter().take(5) {
                let Some(candidate) = item["url"].as_str() else { continue };
                if let Some(plan) = try_embed(candidate, &mut last_err) {
                    return Ok(plan);
                }
            }
        }
    } else {
        if let Ok(candidates) = episode_candidates(title_id, episode, season) {
            for candidate in candidates.iter().take(5) {
                if let Some(plan) = try_embed(candidate, &mut last_err) {
                    return Ok(plan);
                }
            }
        }
        if let Ok(candidate) = best_video_candidate(title_id, episode, season) {
            if let Some(plan) = try_embed(&candidate, &mut last_err) {
                return Ok(plan);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| "Atlanacak zaman bulunamadı".to_string()))
}

fn calendar_with_fresh(fresh: bool) -> Result<Value, String> {
    if fresh {
        if let Ok(mut map) = cache().lock() {
            map.remove("calendar");
        }
    }
    let raw = cached_json(
        "calendar",
        Duration::from_secs(3600),
        &format!("{BASE}/secure/calendar"),
    )?;
    let mut d = raw;
    calendar_feed::dedup_calendar_json(&mut d);
    let mut days = Vec::new();
    if let Some(arr) = d["data"].as_array() {
        for day in arr {
            let date: String = day["date"].as_str().unwrap_or("").chars().take(10).collect();
            let mut eps = Vec::new();
            let mut seen = HashSet::new();
            if let Some(ears) = day["episodes"].as_array() {
                for e in ears {
                    let Some(tv) = title_json(&e["title"]) else {
                        continue;
                    };
                    let tid = tv["id"].as_u64().unwrap_or(0);
                    let season = value_u64(e, &["season_number"]).unwrap_or(1);
                    let ep = value_u64(e, &["episode_number"]).unwrap_or(0);
                    if tid == 0 || ep == 0 || !seen.insert((tid, season, ep)) {
                        continue;
                    }
                    let name = episode_display_name(
                        e["name"].as_str().unwrap_or(""),
                        e["description"].as_str().unwrap_or(""),
                        ep,
                    );
                    let aliases = e
                        .get("aliases")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let alt_title_ids = e
                        .get("alt_title_ids")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    eps.push(json!({
                        "title": tv,
                        "season": season,
                        "episode": ep,
                        "name": name,
                        "airDate": e["release_date"].as_str().unwrap_or(""),
                        "description": e["description"].as_str().unwrap_or(""),
                        "poster": e["poster"].as_str().unwrap_or(""),
                        "aliases": aliases,
                        "altTitleIds": alt_title_ids,
                    }));
                }
            }
            days.push(json!({ "date": date, "episodes": eps }));
        }
    }
    Ok(json!({ "days": days }))
}

fn calendar() -> Result<Value, String> {
    calendar_with_fresh(false)
}

// ---------------------------------------------------------------------------
// Keşfet / sayfalı katalog (/secure/titles, X-E-H imzalı)
// ---------------------------------------------------------------------------

fn sign_discover_query(query: &str) -> Result<String, String> {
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
    let engine = base64::engine::general_purpose::STANDARD;
    Ok(format!("{}.{}", engine.encode(&data), engine.encode(iv)))
}

fn discover(page: u32) -> Result<Value, String> {
    let page = page.max(1);
    let query = format!("page={page}&perPage=20");
    let key = format!("discover:{query}");
    let now = Instant::now();
    {
        let map = cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, v)) = map.get(&key) {
            if now.saturating_duration_since(*at) < Duration::from_secs(3600) {
                return Ok(v.clone());
            }
        }
    }
    let fetch = (|| -> Result<Value, String> {
        let sig = sign_discover_query(&query)?;
        let resp = http()?
            .get(format!("{BASE}/secure/titles?{query}"))
            .header("Accept", "application/json")
            .header("X-Requested-With", "XMLHttpRequest")
            .header("X-E-H", &sig)
            .timeout(Duration::from_secs(20))
            .send()
            .map_err(|e| format!("Keşfet bağlantısı kurulamadı: {e}"))?;
        let status = resp.status();
        let text = resp.text().map_err(|e| format!("Yanıt okunamadı: {e}"))?;
        if !status.is_success() {
            return Err(format!("Keşfet sunucu hatası (HTTP {})", status.as_u16()));
        }
        let d: Value =
            serde_json::from_str(&text).map_err(|e| format!("Keşfet yanıtı çözümlenemedi: {e}"))?;
        let pg = if d["pagination"].is_object() {
            &d["pagination"]
        } else {
            &d
        };
        let total = pg["total"]
            .as_u64()
            .or_else(|| pg["totalData"].as_u64())
            .or_else(|| pg["totalCount"].as_u64())
            .unwrap_or(0);
        let last = pg["last_page"]
            .as_u64()
            .or_else(|| pg["lastPage"].as_u64())
            .unwrap_or(1)
            .max(1) as u32;
        let arr = pg["data"]
            .as_array()
            .or_else(|| pg["items"].as_array())
            .or_else(|| pg["titles"].as_array());
        let mut items = Vec::new();
        if let Some(arr) = arr {
            for v in arr {
                if let Some(t) = title_json(v) {
                    items.push(t);
                }
            }
        }
        Ok(json!({
            "items": items,
            "total": total,
            "page": page,
            "lastPage": last,
        }))
    })();
    match fetch {
        Ok(v) => {
            let mut map = cache().lock().unwrap_or_else(|e| e.into_inner());
            map.insert(key, (Instant::now(), v.clone()));
            Ok(v)
        }
        Err(e) => {
            let map = cache().lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, old)) = map.get(&key) {
                Ok(old.clone())
            } else {
                Err(e)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// JNI köprüsü
// ---------------------------------------------------------------------------

fn respond(result: Result<Value, String>) -> String {
    match result {
        Ok(data) => json!({ "ok": true, "data": data }).to_string(),
        Err(error) => json!({ "ok": false, "error": error }).to_string(),
    }
}

fn jni_new_string(env: &mut JNIEnv, s: String) -> jstring {
    match env.new_string(s) {
        Ok(js) => js.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn guarded<F: FnOnce() -> Result<Value, String>>(f: F) -> String {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => respond(r),
        Err(_) => respond(Err("Beklenmeyen çekirdek hatası".to_string())),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_homeListsJson(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let out = guarded(home_lists);
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_searchJson(
    mut env: JNIEnv,
    _class: JClass,
    query: JString,
) -> jstring {
    let q: String = match env.get_string(&query) {
        Ok(s) => s.into(),
        Err(_) => {
            let out = respond(Err("Arama metni okunamadı".to_string()));
            return jni_new_string(&mut env, out);
        }
    };
    let out = guarded(move || search(&q));
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_episodesJson(
    mut env: JNIEnv,
    _class: JClass,
    title_id: jni::sys::jlong,
    season_count: jni::sys::jint,
    is_movie: jni::sys::jboolean,
) -> jstring {
    let title_id = if title_id < 0 { 0 } else { title_id as u64 };
    let season_count = if season_count < 0 { 0 } else { season_count as u32 };
    let is_movie = is_movie != 0;
    let out = guarded(move || episodes(title_id, season_count, is_movie));
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_resolveVideoJson(
    mut env: JNIEnv,
    _class: JClass,
    title_id: jni::sys::jlong,
    episode: jni::sys::jint,
    season: jni::sys::jint,
    is_movie: jni::sys::jboolean,
    quality: JString,
) -> jstring {
    let title_id = if title_id < 0 { 0 } else { title_id as u64 };
    let episode = if episode < 0 { 1 } else { episode as u64 };
    let season = if season < 1 { 1 } else { season as u64 };
    let is_movie = is_movie != 0;
    let prefer: String = env
        .get_string(&quality)
        .map(|s| s.into())
        .unwrap_or_else(|_| "best".to_string());
    let out = guarded(move || resolve_video(title_id, episode, season, is_movie, &prefer));
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_sourcesJson(
    mut env: JNIEnv,
    _class: JClass,
    title_id: jni::sys::jlong,
    episode: jni::sys::jint,
    season: jni::sys::jint,
    is_movie: jni::sys::jboolean,
) -> jstring {
    let title_id = if title_id < 0 { 0 } else { title_id as u64 };
    let episode = if episode < 0 { 1 } else { episode as u64 };
    let season = if season < 1 { 1 } else { season as u64 };
    let is_movie = is_movie != 0;
    let out = guarded(move || sources(title_id, episode, season, is_movie));
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_resolveEmbedJson(
    mut env: JNIEnv,
    _class: JClass,
    embed: JString,
    quality: JString,
) -> jstring {
    let url: String = match env.get_string(&embed) {
        Ok(s) => s.into(),
        Err(_) => {
            let out = respond(Err("Kaynak adresi okunamadı".to_string()));
            return jni_new_string(&mut env, out);
        }
    };
    let prefer: String = env
        .get_string(&quality)
        .map(|s| s.into())
        .unwrap_or_else(|_| "best".to_string());
    let out = guarded(move || resolve_embed_only(&url, &prefer));
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_skipJson(
    mut env: JNIEnv,
    _class: JClass,
    title_id: jni::sys::jlong,
    episode: jni::sys::jint,
    season: jni::sys::jint,
    is_movie: jni::sys::jboolean,
    embed: JString,
) -> jstring {
    let title_id = if title_id < 0 { 0 } else { title_id as u64 };
    let episode = if episode < 0 { 1 } else { episode as u64 };
    let season = if season < 1 { 1 } else { season as u64 };
    let is_movie = is_movie != 0;
    let embed: String = env.get_string(&embed).map(|s| s.into()).unwrap_or_default();
    let out = guarded(move || skip_plan(title_id, season, episode, is_movie, &embed));
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_episodeThumbnailJson(
    mut env: JNIEnv,
    _class: JClass,
    title_id: jni::sys::jlong,
    episode: jni::sys::jint,
    season: jni::sys::jint,
    is_movie: jni::sys::jboolean,
) -> jstring {
    let title_id = if title_id < 0 { 0 } else { title_id as u64 };
    let episode = if episode < 1 { 1 } else { episode as u64 };
    let season = if season < 1 { 1 } else { season as u64 };
    let is_movie = is_movie != 0;
    let out = guarded(move || episode_thumbnail(title_id, season, episode, is_movie));
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_calendarJson(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let out = guarded(calendar);
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_calendarFreshJson(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let out = guarded(|| calendar_with_fresh(true));
    jni_new_string(&mut env, out)
}

fn jstr_arg(env: &mut JNIEnv, value: &JString) -> String {
    env.get_string(value)
        .map(|s| s.into())
        .unwrap_or_default()
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_settingsSchemaJson(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let out = respond(Ok(settings::schema()));
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_settingsDefaultsJson(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let out = respond(Ok(settings::defaults()));
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_settingsNormalizeJson(
    mut env: JNIEnv,
    _class: JClass,
    raw: JString,
) -> jstring {
    let raw = jstr_arg(&mut env, &raw);
    let out = respond(Ok(settings::normalize(&raw)));
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_settingsUpdateJson(
    mut env: JNIEnv,
    _class: JClass,
    raw: JString,
    key: JString,
    value_json: JString,
) -> jstring {
    let raw = jstr_arg(&mut env, &raw);
    let key = jstr_arg(&mut env, &key);
    let value_json = jstr_arg(&mut env, &value_json);
    let out = respond(
        serde_json::from_str::<Value>(&value_json)
            .map_err(|e| format!("Ayar değeri okunamadı: {e}"))
            .and_then(|value| settings::update(&raw, &key, &value)),
    );
    jni_new_string(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_veilzon_animecix_core_NativeCore_discoverJson(
    mut env: JNIEnv,
    _class: JClass,
    page: jni::sys::jint,
) -> jstring {
    let page = if page < 1 { 1 } else { page as u32 };
    let out = guarded(move || discover(page));
    jni_new_string(&mut env, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_payload_filters_ranges_and_extracts_song() {
        let v = json!({
            "intro": {"from": 90, "to": 180},
            "outro": {"from": 1345, "to": 1340},
            "music": {
                "title": "Kaibutsu",
                "artist": "YOASOBI",
                "spotify_url": "https://open.spotify.com/track/x"
            },
            "outro_music": {
                "title": "Yasashii Suisei",
                "artist": "YOASOBI",
                "song_link": "https://evil.example/x"
            }
        });
        let out = parse_skip_payload(&v);
        assert_eq!(out["introFrom"], json!(90.0));
        assert_eq!(out["introTo"], json!(180.0));
        assert_eq!(out["outroFrom"], Value::Null);
        assert_eq!(out["openingSong"]["title"], json!("Kaibutsu"));
        assert_eq!(
            out["openingSong"]["url"],
            json!("https://open.spotify.com/track/x")
        );
        assert_eq!(out["endingSong"]["title"], json!("Yasashii Suisei"));
        assert_eq!(out["endingSong"]["url"], Value::Null);
    }

    #[test]
    fn hmac_signature_is_64_hex_chars() {
        let sig = hmac_sha256_hex(DEFAULT_PLAYER_SECRET, "11884_1_1_355");
        assert_eq!(sig.len(), 64);
        assert!(sig.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn tmdb_urls_resized() {
        assert_eq!(
            tmdb_sized(Some("https://image.tmdb.org/t/p/original/a.jpg"), "w500").as_deref(),
            Some("https://image.tmdb.org/t/p/w500/a.jpg")
        );
        assert_eq!(
            tmdb_sized(Some("https://example.com/a.jpg"), "w500").as_deref(),
            Some("https://example.com/a.jpg")
        );
        assert_eq!(tmdb_sized(None, "w500"), None);
    }

    #[test]
    fn placeholder_thumbnails_filtered_and_tau_frame_picked() {
        assert!(is_placeholder_thumbnail("https://animecix.com/random/53078261.png"));
        assert!(is_placeholder_thumbnail("https://animecix.tv/backgrounds/back20-min.jpg"));
        assert!(!is_placeholder_thumbnail(
            "https://cdn.mangacix.net/file/tau-video/thb/x-42.jpg"
        ));
        assert_eq!(
            clean_thumbnail(Some("https://animecix.com/random/1.png"), "w300"),
            None
        );
        assert_eq!(
            clean_thumbnail(Some("https://image.tmdb.org/t/p/original/a.jpg"), "w300").as_deref(),
            Some("https://image.tmdb.org/t/p/w300/a.jpg")
        );
        let d = json!({
            "duration": 1400.0,
            "thumbnails": {
                "0": "https://x/0.jpg",
                "680": "https://x/680.jpg",
                "700": "https://x/700.jpg",
                "1420": "https://x/1420.jpg"
            }
        });
        assert_eq!(pick_tau_thumbnail(&d).as_deref(), Some("https://x/700.jpg"));
        assert_eq!(pick_tau_thumbnail(&json!({"thumbnails": {}})), None);
        let urls = cdn_thumbnail_urls("abc");
        assert_eq!(
            urls[0],
            "https://cdn.mangacix.net/file/tau-video/thb/abc-30.jpg"
        );
        assert_eq!(urls.len(), 4);
    }

    #[test]
    fn implausible_skip_ranges_are_dropped_by_duration() {
        let mut v = json!({
            "introFrom": 1175.0,
            "introTo": 1262.0,
            "outroFrom": Value::Null,
            "outroTo": Value::Null
        });
        sanitize_skip_times(&mut v, 1470.0);
        assert_eq!(v["introFrom"], Value::Null);
        assert_eq!(v["introTo"], Value::Null);

        let mut good = json!({
            "introFrom": 104.0,
            "introTo": 195.0,
            "outroFrom": 1293.0,
            "outroTo": 1380.0
        });
        sanitize_skip_times(&mut good, 1380.0);
        assert_eq!(good["introFrom"], json!(104.0));
        assert_eq!(good["outroFrom"], json!(1293.0));
    }

    #[test]
    #[ignore]
    fn live_episode_thumbnail() {
        let out = episode_thumbnail(7889, 2, 3, false).expect("thumbnail");
        let url = out["thumbnail"].as_str().expect("thumbnail url");
        assert!(url.starts_with("http"), "{out}");
        eprintln!("thumbnail: {url}");
    }

    #[test]
    #[ignore]
    fn live_skip_plan_hotaru() {
        for embed in [
            "https://tau-video.xyz/embed/6b2ec76636761b48f773a46d",
            "https://tau-video.xyz/embed/6b2eab5e2aae77f68e041118",
        ] {
            let out = skip_plan(13562, 1, 12, false, embed).expect("skip plan");
            eprintln!("skip {embed} -> {out}");
            assert!(out["introFrom"].is_number(), "{out}");
            assert!(out["openingSong"]["title"].is_string(), "{out}");
        }
    }

    #[test]
    fn genre_translation_and_dedup() {
        let v = json!({"genres": [
            {"display_name": "Animation"},
            {"display_name": "Action & Adventure"},
            {"name": "comedy"},
            {"display_name": "Comedy"}
        ]});
        assert_eq!(
            normalized_genres(&v),
            vec!["Aksiyon & Macera".to_string(), "Komedi".to_string()]
        );
    }

    #[test]
    fn generic_episode_names_use_description() {
        assert!(is_generic_episode_name("1. Bölüm", 1));
        assert!(is_generic_episode_name("S02E03", 3));
        assert!(!is_generic_episode_name("Asta and Yuno", 1));
        assert_eq!(episode_display_name("1. Bölüm", "Asta and Yuno", 1), "Asta and Yuno");
        assert_eq!(episode_display_name("", "", 7), "Bölüm 7");
    }

    #[test]
    #[ignore]
    fn live_home_search_episodes() {
        let home = home_lists().expect("home");
        let cats = home["categories"].as_array().expect("categories");
        assert!(!cats.is_empty());
        eprintln!("home categories: {}", cats.len());
        for c in cats {
            eprintln!(
                "  {} -> {} items (first: {})",
                c["name"].as_str().unwrap_or(""),
                c["items"].as_array().map(|a| a.len()).unwrap_or(0),
                c["items"][0]["name"].as_str().unwrap_or("")
            );
        }
        let s = search("dandadan").expect("search");
        let items = s["items"].as_array().expect("items");
        assert!(!items.is_empty());
        eprintln!("search first: {} (poster: {:?})", items[0]["name"], items[0]["poster"]);
        let eps = episodes(11737, 2, false).expect("episodes");
        let eps = eps["episodes"].as_array().expect("episodes arr");
        assert!(!eps.is_empty());
        eprintln!("episodes: {} first: {}", eps.len(), eps[0]);
        let video = resolve_video(11737, 1, 1, false, "best").expect("resolve video");
        eprintln!("resolved: {video}");
        assert!(video["url"].as_str().unwrap_or("").starts_with("http"));
        let src = sources(11737, 1, 1, false).expect("sources");
        let groups = src["groups"].as_array().expect("groups");
        assert!(!groups.is_empty());
        eprintln!(
            "sources: {} groups; first: {} ({:?}) mirrors={}",
            groups.len(),
            groups[0]["name"],
            groups[0]["rating"],
            groups[0]["mirrors"].as_array().map(|a| a.len()).unwrap_or(0)
        );
        let embed = groups[0]["mirrors"][0]["url"].as_str().unwrap();
        let resolved = resolve_embed_only(embed, "best").expect("resolve embed");
        assert!(resolved["url"].as_str().unwrap_or("").starts_with("http"));
        let cal = calendar().expect("calendar");
        let days = cal["days"].as_array().expect("days");
        assert!(!days.is_empty());
        eprintln!(
            "calendar days={} first={} eps={}",
            days.len(),
            days[0]["date"],
            days[0]["episodes"].as_array().map(|a| a.len()).unwrap_or(0)
        );
        let vz = veilzon_entry_for(7980, 1, 1).expect("veilzon file");
        eprintln!("veilzon: {}", vz.url);
        let vsrc = sources(7980, 1, 1, false).expect("veilzon sources");
        assert_eq!(vsrc["groups"][0]["name"], "VeilzonSubs");
        let vres = resolve_video(7980, 1, 1, false, "best").expect("veilzon resolve");
        assert_eq!(vres["url"].as_str().unwrap_or(""), vz.url.as_str());
        let d1 = discover(1).expect("discover page 1");
        let d2 = discover(2).expect("discover page 2");
        let i1 = d1["items"].as_array().map(|a| a.len()).unwrap_or(0);
        let i2 = d2["items"].as_array().map(|a| a.len()).unwrap_or(0);
        assert!(i1 > 0 && i2 > 0);
        assert_ne!(d1["items"][0]["id"], d2["items"][0]["id"]);
        eprintln!(
            "discover: page1={} page2={} total={} last={}",
            i1, i2, d1["total"], d1["lastPage"]
        );
    }
}
