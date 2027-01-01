//! Asistanın salt okunur araçları: arama, başlık bilgisi, öneri, takvim,
//! devam edenler, kitaplık özeti ve yardım. GTK'dan bağımsızdır; arka plan
//! iş parçacığında çalışabilir.

use crate::api::{self, CalendarDay, Client, Title};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

fn arg_str<'a>(a: &'a Value, key: &str) -> Option<&'a str> {
    a.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn arg_u64(a: &Value, key: &str) -> Option<u64> {
    a.get(key).and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_i64().filter(|n| *n >= 0).map(|n| n as u64))
            .or_else(|| {
                v.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0 && f.fract() == 0.0)
                    .map(|f| f as u64)
            })
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
    })
}

fn arg_f64(a: &Value, key: &str) -> Option<f64> {
    a.get(key).and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_i64().map(|n| n as f64))
            .or_else(|| {
                v.as_str()
                    .and_then(|s| s.trim().replace(',', ".").parse().ok())
            })
    })
}

fn arg_bool(a: &Value, key: &str) -> Option<bool> {
    a.get(key).and_then(|v| {
        v.as_bool().or_else(|| {
            v.as_str().map(|s| {
                matches!(
                    s.trim().to_lowercase().as_str(),
                    "true" | "1" | "evet" | "aç" | "ac" | "on" | "var"
                )
            })
        })
    })
}

fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'İ' | 'I' | 'ı' | 'i' => out.push('i'),
            'Ş' | 'ş' => out.push('s'),
            'Ğ' | 'ğ' => out.push('g'),
            'Ü' | 'ü' => out.push('u'),
            'Ö' | 'ö' => out.push('o'),
            'Ç' | 'ç' => out.push('c'),
            other => {
                for lc in other.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out
}

fn truncate_chars(s: &str, max: usize) -> String {
    let clean = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= max {
        clean
    } else {
        let mut out: String = clean.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn rounded_rating(r: Option<f64>) -> Option<f64> {
    r.filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| (v * 10.0).round() / 10.0)
}

pub fn compact_title(t: &Title) -> Value {
    let mut o = json!({
        "id": t.id,
        "name": t.name,
    });
    if let Some(y) = t.year {
        o["year"] = json!(y);
    }
    if let Some(tt) = t.title_type.as_deref().filter(|s| !s.trim().is_empty()) {
        o["type"] = json!(tt);
    }
    if let Some(r) = rounded_rating(t.rating) {
        o["rating"] = json!(r);
    }
    if let Some(g) = t.genres.as_ref().filter(|g| !g.is_empty()) {
        o["genres"] = json!(g);
    }
    if let Some(ec) = t.episode_count.filter(|n| *n > 0) {
        o["episodes"] = json!(ec);
    }
    if let Some(sc) = t.season_count.filter(|n| *n > 0) {
        o["seasons"] = json!(sc);
    }
    if let Some(d) = t.description.as_deref().map(|d| truncate_chars(d, 220)) {
        if !d.is_empty() {
            o["description"] = json!(d);
        }
    }
    if let Some(p) = t.poster.as_ref().filter(|s| !s.trim().is_empty()) {
        o["poster"] = json!(p);
    }
    o
}

fn title_from_value(v: &Value) -> Option<Title> {
    serde_json::from_value::<Title>(v.clone()).ok()
}

fn is_genre(t: &Title, wanted: &str) -> bool {
    let w = fold(wanted);
    t.genres
        .as_ref()
        .map(|gs| {
            gs.iter().any(|g| {
                let gf = fold(g);
                gf.contains(&w) || w.contains(&gf)
            })
        })
        .unwrap_or(false)
}

fn pick_best_title(list: &[Title], query: &str) -> Option<Title> {
    if list.is_empty() {
        return None;
    }
    let q = fold(query);
    list.iter()
        .find(|t| fold(&t.name) == q)
        .or_else(|| {
            list.iter()
                .find(|t| fold(&t.name).contains(&q) || q.contains(&fold(&t.name)))
        })
        .or_else(|| list.first())
        .cloned()
}

fn search_impl(client: &Client, args: &Value) -> Result<Value, String> {
    let query = arg_str(args, "query").map(str::to_string);
    let genre = arg_str(args, "genre").map(str::to_string);
    let year = arg_u64(args, "year").map(|y| y as i64);
    let year_from = arg_u64(args, "year_from").map(|y| y as i64);
    let year_to = arg_u64(args, "year_to").map(|y| y as i64);
    let min_rating = arg_f64(args, "min_rating");
    let sort = arg_str(args, "sort").unwrap_or("relevance");
    let limit = arg_u64(args, "limit").unwrap_or(8).clamp(1, 20) as usize;

    let mut list = if let Some(q) = query.as_deref() {
        client.search(q)?
    } else {
        let mut f = api::DiscoverFilter::default();
        if let Some(g) = genre.as_ref() {
            f.genres.push(g.clone());
        }
        if sort == "rating" {
            f.order = Some("user_score:desc".to_string());
        }
        client.discover(&f)?.0
    };

    if let Some(g) = genre.as_deref() {
        list.retain(|t| is_genre(t, g));
    }
    if let Some(y) = year {
        list.retain(|t| t.year == Some(y));
    }
    if let Some(yf) = year_from {
        list.retain(|t| t.year.map(|y| y >= yf).unwrap_or(false));
    }
    if let Some(yt) = year_to {
        list.retain(|t| t.year.map(|y| y <= yt).unwrap_or(false));
    }
    if let Some(mr) = min_rating {
        list.retain(|t| t.rating.unwrap_or(0.0) >= mr);
    }
    match sort {
        "rating" => {
            list.sort_by(|a, b| b.rating.unwrap_or(0.0).total_cmp(&a.rating.unwrap_or(0.0)))
        }
        "newest" => list.sort_by_key(|t| std::cmp::Reverse(t.year.unwrap_or(0))),
        _ => {}
    }
    list.truncate(limit);
    let results: Vec<Value> = list.iter().map(compact_title).collect();
    Ok(json!({
        "count": results.len(),
        "results": results
    }))
}

fn get_title_impl(client: &Client, snapshot: &Value, args: &Value) -> Result<Value, String> {
    let query = arg_str(args, "title").ok_or_else(|| "Başlık gerekli".to_string())?;
    let list = client.search(query)?;
    let picked = pick_best_title(&list, query).ok_or_else(|| "Seri bulunamadı".to_string())?;
    let title = client.enrich_title(&picked);
    let mut info = compact_title(&title);
    info["description"] = json!(title
        .description
        .as_deref()
        .map(|d| truncate_chars(d, 500))
        .unwrap_or_default());

    let saved_ids: HashSet<u64> = snapshot["saved"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.get("id").and_then(Value::as_u64))
                .collect()
        })
        .unwrap_or_default();
    let marathon_ids: HashSet<u64> = snapshot["marathon"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.pointer("/title/id").and_then(Value::as_u64))
                .collect()
        })
        .unwrap_or_default();
    let library_ids: HashSet<u64> = snapshot["library_ids"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    info["in_favorites"] = json!(saved_ids.contains(&title.id));
    info["in_marathon"] = json!(marathon_ids.contains(&title.id));
    info["followed"] = json!(library_ids.contains(&title.id) && !saved_ids.contains(&title.id));

    let include_eps = arg_bool(args, "include_episodes").unwrap_or(false);
    let season_filter = arg_u64(args, "season");
    if title.is_movie() {
        info["episodes"] = json!([]);
        info["episode_count"] = json!(1);
        return Ok(info);
    }
    let mut eps = client.episodes(&title)?;
    let total = eps.len();
    let mut seasons: Vec<u64> = eps.iter().map(|e| e.season).collect();
    seasons.sort_unstable();
    seasons.dedup();
    info["episode_count"] = json!(total);
    info["seasons"] = json!(seasons);
    if include_eps {
        if let Some(s) = season_filter {
            eps.retain(|e| e.season == s);
        }
        let eps_json: Vec<Value> = eps
            .iter()
            .take(120)
            .map(|e| {
                json!({
                    "season": e.season,
                    "episode": e.episode,
                    "name": e.name
                })
            })
            .collect();
        info["episodes"] = json!(eps_json);
    }
    Ok(info)
}

#[derive(Default)]
struct RecommendOpts {
    genre: Option<String>,
    mood_genres: Vec<String>,
    similar_genres: Vec<String>,
    short: bool,
    year_from: Option<i64>,
    min_rating: Option<f64>,
    limit: usize,
}

fn mood_genres(mood: &str) -> Vec<String> {
    let m = fold(mood);
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: &str| {
        if !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    };
    if m.contains("komik")
        || m.contains("komedi")
        || m.contains("guldur")
        || m.contains("eğlenceli")
        || m.contains("eglenceli")
    {
        push("Komedi");
    }
    if m.contains("karanlik") || m.contains("korku") || m.contains("gerilim") || m.contains("gizem")
    {
        push("Gizem");
        push("Gerilim");
        push("Korku");
    }
    if m.contains("aksiyon") || m.contains("dovus") || m.contains("macera") {
        push("Aksiyon");
    }
    if m.contains("romantik") || m.contains("ask") || m.contains("romance") {
        push("Romantik");
    }
    if m.contains("fantastik") || m.contains("fantasy") || m.contains("buyu") || m.contains("sihir")
    {
        push("Fantastik");
    }
    if m.contains("bilim kurgu")
        || m.contains("bilimkurgu")
        || m.contains("sci-fi")
        || m.contains("scifi")
    {
        push("Bilim Kurgu");
    }
    if m.contains("sakin")
        || m.contains("huzur")
        || m.contains("gunluk")
        || m.contains("slice")
        || m.contains("rahat")
    {
        push("Slice of Life");
    }
    if m.contains("spor") || m.contains("futbol") || m.contains("basketbol") {
        push("Spor");
    }
    if m.contains("dram") || m.contains("duygusal") {
        push("Dram");
    }
    if m.contains("macera") || m.contains("yolculuk") {
        push("Macera");
    }
    out
}

fn profile_genres(saved: &[Title], history: &[Title], marathon: &[Title]) -> Vec<String> {
    let mut weights: HashMap<String, f64> = HashMap::new();
    let mut add = |t: &Title, w: f64| {
        if let Some(gs) = t.genres.as_ref() {
            for g in gs {
                if g.trim().is_empty() {
                    continue;
                }
                *weights.entry(g.clone()).or_insert(0.0) += w;
            }
        }
    };
    for t in saved {
        add(t, 3.0);
    }
    for t in marathon {
        add(t, 2.0);
    }
    for t in history.iter().take(12) {
        add(t, 1.5);
    }
    let mut v: Vec<(String, f64)> = weights.into_iter().collect();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    v.into_iter().map(|(g, _)| g).collect()
}

fn rank_recommendations(
    candidates: &[Title],
    saved: &[Title],
    history: &[Title],
    marathon: &[Title],
    watched_ids: &HashSet<u64>,
    opts: &RecommendOpts,
) -> (Vec<String>, Vec<Value>) {
    let prof = profile_genres(saved, history, marathon);
    let mut preferred = prof.clone();
    if let Some(g) = opts.genre.as_ref() {
        preferred.retain(|x| fold(x) != fold(g));
        preferred.insert(0, g.clone());
    }
    for g in &opts.similar_genres {
        if !preferred.iter().any(|x| fold(x) == fold(g)) {
            preferred.push(g.clone());
        }
    }
    for g in &opts.mood_genres {
        if !preferred.iter().any(|x| fold(x) == fold(g)) {
            preferred.push(g.clone());
        }
    }
    preferred.truncate(6);

    let exclude: HashSet<u64> = saved
        .iter()
        .chain(marathon.iter())
        .chain(history.iter())
        .map(|t| t.id)
        .chain(watched_ids.iter().copied())
        .collect();

    let mut scored: Vec<(f64, Title)> = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    for t in candidates {
        if !seen.insert(t.id) || exclude.contains(&t.id) {
            continue;
        }
        if let Some(yf) = opts.year_from {
            if t.year.unwrap_or(0) < yf {
                continue;
            }
        }
        if let Some(mr) = opts.min_rating {
            if t.rating.unwrap_or(0.0) < mr {
                continue;
            }
        }
        if let Some(g) = opts.genre.as_ref() {
            if !is_genre(t, g) {
                continue;
            }
        }
        let ep_count = t.episode_count.filter(|n| *n > 0);
        if opts.short {
            if let Some(ec) = ep_count {
                if ec > 13 {
                    continue;
                }
            }
        }
        let mut score = t.rating.unwrap_or(0.0) * 0.4;
        if t.genres.is_some() {
            for (i, g) in preferred.iter().enumerate() {
                if is_genre(t, g) {
                    score += if i == 0 {
                        3.0
                    } else {
                        2.0 - (i as f64 * 0.2).min(1.5)
                    };
                }
            }
        }
        if opts.short {
            if let Some(ec) = ep_count {
                if ec <= 13 {
                    score += 2.0;
                }
            }
        }
        if let Some(y) = t.year {
            if y >= 2024 {
                score += 0.5;
            }
        }
        scored.push((score, t.clone()));
    }
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.name.cmp(&b.1.name))
    });

    let results: Vec<Value> = scored
        .into_iter()
        .take(opts.limit.clamp(1, 6))
        .map(|(_, t)| {
            let mut reasons: Vec<String> = Vec::new();
            if let Some(gs) = t.genres.as_ref() {
                let matched: Vec<&String> = preferred
                    .iter()
                    .filter(|g| gs.iter().any(|x| fold(x) == fold(g)))
                    .collect();
                if let Some(g) = matched.first() {
                    if opts.genre.is_some()
                        || opts.similar_genres.iter().any(|x| fold(x) == fold(g))
                    {
                        reasons.push(format!("{g} türüne uygun"));
                    } else if opts.mood_genres.iter().any(|x| fold(x) == fold(g)) {
                        reasons.push(format!("{g} isteğine uygun"));
                    } else {
                        reasons.push(format!("Favorilerindeki {g} türüne yakın"));
                    }
                }
            }
            if let Some(r) = rounded_rating(t.rating) {
                if r >= 7.5 {
                    reasons.push(format!("Katalog puanı {r:.1}"));
                }
            }
            if let Some(ec) = t.episode_count.filter(|n| *n > 0) {
                if ec <= 13 && (opts.short || ec <= 12) {
                    reasons.push(format!("{ec} bölüm, kısa"));
                }
            }
            if t.year.unwrap_or(0) >= 2025 {
                reasons.push("Yeni sezon".to_string());
            }
            if reasons.is_empty() {
                reasons.push("Popüler bir seçenek".to_string());
            }
            let mut v = compact_title(&t);
            v["reasons"] = json!(reasons);
            v
        })
        .collect();
    (preferred, results)
}

fn recommend_impl(client: &Client, snapshot: &Value, args: &Value) -> Result<Value, String> {
    let saved: Vec<Title> = snapshot["saved"]
        .as_array()
        .map(|a| a.iter().filter_map(title_from_value).collect())
        .unwrap_or_default();
    let history: Vec<Title> = snapshot["history"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.get("title").and_then(title_from_value))
                .collect()
        })
        .unwrap_or_default();
    let marathon: Vec<Title> = snapshot["marathon"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|v| !v["completed"].as_bool().unwrap_or(false))
                .filter_map(|v| v.get("title").and_then(title_from_value))
                .collect()
        })
        .unwrap_or_default();
    let watched_ids: HashSet<u64> = snapshot["watched_ids"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    v.as_u64()
                        .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
                })
                .collect()
        })
        .unwrap_or_default();

    let genre = arg_str(args, "genre").map(str::to_string);
    let mood = arg_str(args, "mood")
        .map(str::to_string)
        .unwrap_or_default();
    let short = arg_bool(args, "short").unwrap_or(false)
        || fold(&mood).contains("kisa")
        || fold(&mood).contains("short");
    let year_from = arg_u64(args, "year_from").map(|y| y as i64);
    let min_rating = arg_f64(args, "min_rating");
    let limit = arg_u64(args, "limit").unwrap_or(3).clamp(1, 6) as usize;

    let mut similar_genres = Vec::new();
    let mut similar_id = None;
    if let Some(sim) = arg_str(args, "similar_to") {
        if let Ok(list) = client.search(sim) {
            if let Some(t) = pick_best_title(&list, sim) {
                let t = client.enrich_title(&t);
                similar_id = Some(t.id);
                if let Some(gs) = t.genres.as_ref() {
                    similar_genres.extend(gs.iter().cloned());
                }
            }
        }
    }
    let mg = mood_genres(&mood);
    let opts = RecommendOpts {
        genre: genre.clone(),
        mood_genres: mg,
        similar_genres: similar_genres.clone(),
        short,
        year_from,
        min_rating,
        limit,
    };

    // Aday havuzu: istek türü/benzer tür/ruh hâli, yoksa profil türleri.
    let mut preferred = profile_genres(&saved, &history, &marathon);
    if let Some(g) = genre.as_ref() {
        preferred.insert(0, g.clone());
    }
    for g in similar_genres.iter().chain(opts.mood_genres.iter()) {
        if !preferred.iter().any(|x| fold(x) == fold(g)) {
            preferred.push(g.clone());
        }
    }
    preferred.truncate(5);

    let discover = |genres: Vec<String>, order: Option<&str>| -> Vec<Title> {
        let f = api::DiscoverFilter {
            genres,
            order: order.map(str::to_string),
            page: 1,
            ..Default::default()
        };
        client
            .discover(&f)
            .map(|(list, _, _)| list)
            .unwrap_or_default()
    };
    let mut candidates: Vec<Title> = Vec::new();
    for g in preferred.iter().take(3) {
        candidates.extend(discover(vec![g.clone()], Some("user_score:desc")));
    }
    if candidates.is_empty() {
        candidates.extend(discover(Vec::new(), None));
    }
    if candidates.is_empty() {
        let m = arg_str(args, "mood").unwrap_or("");
        if !m.trim().is_empty() {
            if let Ok(list) = client.search(m) {
                candidates.extend(list);
            }
        }
    }
    if let Some(id) = similar_id {
        candidates.retain(|t| t.id != id);
    }

    let (preferred, mut results) = rank_recommendations(
        &candidates,
        &saved,
        &history,
        &marathon,
        &watched_ids,
        &opts,
    );

    // Sonuç azsa filtreleri gevşetip popüler katalogdan ekle.
    if results.len() < limit && !preferred.is_empty() {
        let mut more = candidates;
        more.extend(discover(Vec::new(), None));
        let relaxed = RecommendOpts {
            genre: None,
            mood_genres: Vec::new(),
            similar_genres: Vec::new(),
            short: false,
            year_from: None,
            min_rating: None,
            limit: limit.saturating_sub(results.len()),
        };
        let (_, extra) =
            rank_recommendations(&more, &saved, &history, &marathon, &watched_ids, &relaxed);
        for e in extra {
            if let Some(id) = e["id"].as_u64() {
                if !results.iter().any(|r| r["id"].as_u64() == Some(id)) {
                    results.push(e);
                }
            }
        }
    }
    results.truncate(limit);

    Ok(json!({
        "profile_genres": preferred,
        "count": results.len(),
        "results": results
    }))
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

pub fn date_in_tsi(epoch_secs: i64) -> String {
    let days = (epoch_secs + 3 * 3600).div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn now_epoch_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn filter_calendar_days(
    days: &[CalendarDay],
    when: &str,
    today: &str,
    library_ids: &HashSet<u64>,
    library_only: bool,
    limit: usize,
) -> Value {
    let today_days = {
        let base = parse_date_key(today);
        (0..7)
            .filter_map(|i| base.map(|d| d + i))
            .collect::<Vec<i64>>()
    };
    let allowed: HashSet<String> = match when {
        "today" => today_days
            .first()
            .copied()
            .map(|d| [date_key(d)].into_iter().collect())
            .unwrap_or_default(),
        "tomorrow" => today_days
            .get(1)
            .copied()
            .map(|d| [date_key(d)].into_iter().collect())
            .unwrap_or_default(),
        "week" => today_days.iter().map(|d| date_key(*d)).collect(),
        _ => HashSet::new(),
    };

    let mut count = 0usize;
    let mut out_days: Vec<Value> = Vec::new();
    for day in days {
        let key = day.date.split('T').next().unwrap_or(&day.date).to_string();
        if when != "all" && !allowed.contains(&key) {
            continue;
        }
        let mut eps: Vec<Value> = Vec::new();
        for ce in &day.episodes {
            if count >= limit {
                break;
            }
            if library_only && !library_ids.contains(&ce.title.id) {
                let alt = ce.alt_title_ids.iter().any(|id| library_ids.contains(id));
                if !alt {
                    continue;
                }
            }
            let time = crate::api::split_iso(&ce.release_date)
                .map(|(_, _, _, hh, mm)| format!("{hh:02}:{mm:02}"))
                .unwrap_or_default();
            eps.push(json!({
                "title_id": ce.title.id,
                "name": ce.title.name,
                "type": ce.title.title_type,
                "season": ce.season,
                "episode": ce.episode,
                "episode_name": ce.name,
                "time": time,
            }));
            count += 1;
        }
        if !eps.is_empty() {
            out_days.push(json!({"date": key, "episodes": eps}));
        }
        if count >= limit {
            break;
        }
    }
    json!({
        "today": today,
        "count": count,
        "days": out_days
    })
}

fn parse_date_key(s: &str) -> Option<i64> {
    let p: Vec<&str> = s.split('-').collect();
    if p.len() != 3 {
        return None;
    }
    let y = p[0].parse::<i64>().ok()?;
    let m = p[1].parse::<u32>().ok()?;
    let d = p[2].parse::<u32>().ok()?;
    Some(days_from_civil(y, m, d))
}

fn date_key(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn calendar_impl(client: &Client, snapshot: &Value, args: &Value) -> Result<Value, String> {
    let when = arg_str(args, "when").unwrap_or("week");
    let library_only = arg_bool(args, "library_only").unwrap_or(false);
    let limit = arg_u64(args, "limit").unwrap_or(30).clamp(1, 50) as usize;
    let library_ids: HashSet<u64> = snapshot["library_ids"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    let days = client.calendar()?;
    let today = date_in_tsi(now_epoch_secs());
    Ok(filter_calendar_days(
        &days,
        when,
        &today,
        &library_ids,
        library_only,
        limit,
    ))
}

fn continue_impl(snapshot: &Value, args: &Value) -> Result<Value, String> {
    let limit = arg_u64(args, "limit").unwrap_or(5).clamp(1, 10) as usize;
    let items: Vec<Value> = snapshot["continue"]
        .as_array()
        .map(|a| a.iter().take(limit).cloned().collect())
        .unwrap_or_default();
    Ok(json!({
        "count": items.len(),
        "items": items
    }))
}

fn library_impl(snapshot: &Value, args: &Value) -> Result<Value, String> {
    let section = arg_str(args, "section").unwrap_or("summary");
    let limit = arg_u64(args, "limit").unwrap_or(10).clamp(1, 50) as usize;
    match section {
        "favorites" => {
            let list: Vec<Value> = snapshot["saved"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(title_from_value)
                        .take(limit)
                        .map(|t| compact_title(&t))
                        .collect()
                })
                .unwrap_or_default();
            Ok(
                json!({"section": "favorites", "total": snapshot["saved"].as_array().map(|a| a.len()).unwrap_or(0), "items": list}),
            )
        }
        "marathon" => {
            let all = snapshot["marathon"].as_array().cloned().unwrap_or_default();
            let items: Vec<Value> = all
                .iter()
                .take(limit)
                .map(|m| {
                    let title = m
                        .get("title")
                        .and_then(title_from_value)
                        .unwrap_or_default();
                    json!({
                        "title": compact_title(&title),
                        "completed": m["completed"].as_bool().unwrap_or(false),
                        "progress": m["progress"].as_f64(),
                    })
                })
                .collect();
            Ok(json!({"section": "marathon", "total": all.len(), "items": items}))
        }
        "history" => {
            let all = snapshot["history"].as_array().cloned().unwrap_or_default();
            let items: Vec<Value> = all
                .iter()
                .take(limit)
                .map(|h| {
                    let title = h
                        .get("title")
                        .and_then(title_from_value)
                        .unwrap_or_default();
                    json!({
                        "title": compact_title(&title),
                        "season": h.pointer("/episode/season").and_then(Value::as_u64),
                        "episode": h.pointer("/episode/episode").and_then(Value::as_u64),
                        "episode_name": h.pointer("/episode/name").and_then(Value::as_str),
                        "ts": h["ts"].as_u64(),
                    })
                })
                .collect();
            Ok(json!({"section": "history", "total": all.len(), "items": items}))
        }
        _ => Ok(json!({
            "section": "summary",
            "favorites": snapshot["saved"].as_array().map(|a| a.len()).unwrap_or(0),
            "marathon": snapshot["marathon"].as_array().map(|a| a.len()).unwrap_or(0),
            "history": snapshot["history"].as_array().map(|a| a.len()).unwrap_or(0),
            "follows": snapshot["follows"].as_array().map(|a| a.len()).unwrap_or(0),
            "watched_titles": snapshot["watched_ids"].as_array().map(|a| a.len()).unwrap_or(0),
            "watched_episodes": snapshot["watched_episodes"].as_u64().unwrap_or(0),
            "continue_count": snapshot["continue"].as_array().map(|a| a.len()).unwrap_or(0),
        })),
    }
}

const HELP_TOPICS: &[(&[&str], &str)] = &[
    (
        &["indirme", "download", "indirilen"],
        "İndirmeleri İndirilenler sayfasından yönetebilirsin; Ayarlar > İndirmeler bölümünden aynı anda indirme sayısını değiştirebilirsin.",
    ),
    (
        &["takvim", "yayin", "calendar"],
        "Yayın Takvimi'nde günlere göre yayınlanan bölümleri görebilir, arama yapabilir ve 'Sadece kitaplığım' ile favori, maraton ve takiplerine daraltabilirsin.",
    ),
    (
        &["tema", "gorunum", "görünüm", "tema"],
        "Ayarlar > Görünüm bölümünden 10 temadan birini seçebilirsin; iki temada animasyonlu arka plan bulunur.",
    ),
    (
        &["birlikte", "oda", "izle"],
        "Birlikte İzle ile en fazla 4 kişilik senkron oda kurabilir, sohbet edebilir ve davet bağlantısı paylaşabilirsin.",
    ),
    (
        &["esitle", "eşitle", "telefon", "qr"],
        "Telefon ile eşitleme için Ayarlar'daki QR kodunu telefon uygulamasından okutman yeterli.",
    ),
    (
        &["kisayol", "kısayol", "shortcut"],
        "Ctrl+K komut asistanını, Ctrl+S aramayı, F1 kısayol yardımını açar.",
    ),
    (
        &["oynatici", "oynatıcı", "kalite", "kaynak", "intro", "outro"],
        "Uygulama içi oynatıcıda intro/outro atlama, şarkı kartı, kalite ve kaynak seçimi bulunur; Ayarlar > Gömülü Oynatıcı'dan tercihleri değiştirebilirsin.",
    ),
    (
        &["bildirim", "takip"],
        "Yeni bölüm bildirimlerini takip ettiğin seriler ve Ayarlar üzerinden yönetebilirsin.",
    ),
    (
        &["favori", "liste", "maraton", "gecmis", "geçmiş"],
        "Bir seriyi favorilere eklemek için detay sayfasındaki kalp düğmesini kullanabilir veya asistanan 'favorilere ekle' diyebilirsin.",
    ),
];

fn help_impl(args: &Value) -> Result<Value, String> {
    let query = arg_str(args, "query").unwrap_or("");
    let q = fold(query);
    let mut matches: Vec<Value> = Vec::new();
    if !q.is_empty() {
        for (keys, answer) in HELP_TOPICS {
            if keys
                .iter()
                .any(|k| q.contains(&fold(k)) || fold(k).contains(&q))
            {
                matches.push(json!({"answer": answer}));
            }
        }
    }
    if matches.is_empty() {
        matches.push(json!({"answer": "Uygulamada arama, keşfet, indirme, takvim, favoriler, maraton, tema ve Birlikte İzle özellikleri var. Hangi konuda yardım istediğini yazabilirsin."}));
    }
    Ok(json!({"query": query, "answers": matches}))
}

pub fn execute_read_tool(
    name: &str,
    args: &Value,
    client: &Client,
    snapshot: &Value,
) -> Result<Value, String> {
    match name {
        "search_titles" => search_impl(client, args),
        "get_title" => get_title_impl(client, snapshot, args),
        "recommend" => recommend_impl(client, snapshot, args),
        "calendar" => calendar_impl(client, snapshot, args),
        "continue_watching" => continue_impl(snapshot, args),
        "library_info" => library_impl(snapshot, args),
        "app_help" => help_impl(args),
        "find_action" => {
            let query = arg_str(args, "query").unwrap_or("");
            let limit = arg_u64(args, "limit").unwrap_or(6).clamp(1, 12) as usize;
            let mut actions: Vec<Value> = crate::assistant_skills::search_skills(query, limit)
                .into_iter()
                .map(|s| {
                    let params: Vec<String> = s
                        .parameters
                        .iter()
                        .map(|p| {
                            if p.required {
                                format!("{} (zorunlu): {}", p.name, p.description)
                            } else {
                                format!("{}: {}", p.name, p.description)
                            }
                        })
                        .collect();
                    json!({
                        "id": format!("skill:{}", s.id),
                        "label": s.name,
                        "description": s.description,
                        "params": params.join("; "),
                        "kind": "skill",
                    })
                })
                .collect();
            let remaining = limit.saturating_sub(actions.len());
            if remaining > 0 {
                actions.extend(
                    crate::assistant::find_actions(query, remaining)
                        .into_iter()
                        .map(|a| {
                            json!({
                                "id": a.id,
                                "label": a.label,
                                "description": a.description,
                                "params": a.params,
                                "kind": "action",
                            })
                        }),
                );
            }
            Ok(json!({"count": actions.len(), "actions": actions}))
        }
        _ => Err("Bu araç arka planda çalıştırılamıyor".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(id: u64, name: &str, year: i64, rating: f64, genres: &[&str], eps: i64) -> Title {
        Title {
            id,
            name: name.into(),
            year: Some(year),
            rating: Some(rating),
            genres: Some(genres.iter().map(|s| s.to_string()).collect()),
            episode_count: Some(eps),
            ..Default::default()
        }
    }

    #[test]
    fn compact_title_truncates_and_keeps_metadata() {
        let mut t = title(1, "Frieren", 2023, 8.94, &["Fantastik"], 28);
        t.description = Some("a ".repeat(400));
        let v = compact_title(&t);
        assert_eq!(v["id"], 1);
        assert_eq!(v["rating"], 8.9);
        assert_eq!(v["genres"][0], "Fantastik");
        assert!(v["description"].as_str().unwrap().chars().count() <= 221);
    }

    #[test]
    fn recommendation_excludes_library_and_respects_short_filter() {
        let saved = vec![title(1, "Favori", 2023, 8.0, &["Komedi"], 12)];
        let history = vec![title(2, "Geçmiş", 2022, 7.5, &["Komedi"], 12)];
        let marathon = Vec::new();
        let watched: HashSet<u64> = [2u64].into_iter().collect();
        let candidates = vec![
            title(1, "Favori", 2023, 8.0, &["Komedi"], 12),
            title(3, "Kısa Komedi", 2025, 8.1, &["Komedi"], 10),
            title(4, "Uzun Komedi", 2025, 8.2, &["Komedi"], 24),
            title(5, "Fantastik", 2024, 8.0, &["Fantastik"], 12),
        ];
        let opts = RecommendOpts {
            genre: Some("Komedi".into()),
            mood_genres: Vec::new(),
            similar_genres: Vec::new(),
            short: true,
            year_from: None,
            min_rating: None,
            limit: 3,
        };
        let (pref, results) =
            rank_recommendations(&candidates, &saved, &history, &marathon, &watched, &opts);
        assert_eq!(pref[0], "Komedi");
        let ids: Vec<u64> = results.iter().filter_map(|v| v["id"].as_u64()).collect();
        assert_eq!(ids, vec![3]);
        assert!(results[0]["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r.as_str().unwrap_or("").contains("Komedi")));
    }

    #[test]
    fn recommendation_reason_mentions_favorite_genre() {
        let saved = vec![title(1, "A", 2020, 7.0, &["Fantastik"], 12)];
        let candidates = vec![title(2, "B", 2025, 8.4, &["Fantastik"], 12)];
        let opts = RecommendOpts {
            limit: 1,
            ..Default::default()
        };
        let (_, results) =
            rank_recommendations(&candidates, &saved, &[], &[], &HashSet::new(), &opts);
        assert!(results[0]["reasons"].as_array().unwrap().iter().any(|r| r
            .as_str()
            .unwrap_or("")
            .contains("Favorilerindeki Fantastik")));
    }

    #[test]
    fn mood_genres_are_turkish_fold_aware() {
        let mg = mood_genres("kısa ve komik bir şey");
        assert!(mg.iter().any(|g| g == "Komedi"));
        let mg = mood_genres("karanlık gerilim");
        assert!(mg.iter().any(|g| g == "Gerilim"));
    }

    #[test]
    fn tsi_date_conversion_rolls_over_midnight() {
        let dec31_22 = days_from_civil(2026, 12, 31) * 86_400 + 22 * 3600;
        assert_eq!(date_in_tsi(dec31_22), "2027-01-01");
        assert_eq!(date_in_tsi(dec31_22 - 3 * 3600 - 1), "2026-12-31");
        let (y, m, d) = civil_from_days(days_from_civil(2027, 1, 1));
        assert_eq!((y, m, d), (2027, 1, 1));
    }

    #[test]
    fn calendar_filters_by_when_and_library() {
        let t1 = title(10, "A", 2026, 8.0, &["Komedi"], 12);
        let t2 = title(20, "B", 2026, 8.0, &["Komedi"], 12);
        let days = vec![
            CalendarDay {
                date: "2027-01-01T00:00:00.000Z".into(),
                episodes: vec![
                    api::CalendarEpisode {
                        title: t1.clone(),
                        season: 1,
                        episode: 2,
                        name: "Bölüm 2".into(),
                        description: String::new(),
                        poster: None,
                        release_date: "2027-01-01T17:00:00.000Z".into(),
                        aliases: Vec::new(),
                        alt_title_ids: Vec::new(),
                    },
                    api::CalendarEpisode {
                        title: t2.clone(),
                        season: 1,
                        episode: 5,
                        name: "Bölüm 5".into(),
                        description: String::new(),
                        poster: None,
                        release_date: "2027-01-01T18:30:00.000Z".into(),
                        aliases: Vec::new(),
                        alt_title_ids: Vec::new(),
                    },
                ],
            },
            CalendarDay {
                date: "2027-01-02T00:00:00.000Z".into(),
                episodes: vec![api::CalendarEpisode {
                    title: t1.clone(),
                    season: 1,
                    episode: 3,
                    name: "Bölüm 3".into(),
                    description: String::new(),
                    poster: None,
                    release_date: "2027-01-02T17:00:00.000Z".into(),
                    aliases: Vec::new(),
                    alt_title_ids: Vec::new(),
                }],
            },
        ];
        let lib: HashSet<u64> = [10u64].into_iter().collect();
        let all = filter_calendar_days(&days, "today", "2027-01-01", &lib, false, 50);
        assert_eq!(all["count"], 2);
        assert_eq!(all["days"][0]["episodes"][0]["time"], "20:00");
        let lib_only = filter_calendar_days(&days, "today", "2027-01-01", &lib, true, 50);
        assert_eq!(lib_only["count"], 1);
        assert_eq!(lib_only["days"][0]["episodes"][0]["title_id"], 10);
        let tomorrow = filter_calendar_days(&days, "tomorrow", "2027-01-01", &lib, false, 50);
        assert_eq!(tomorrow["count"], 1);
        let week = filter_calendar_days(&days, "week", "2027-01-01", &lib, false, 1);
        assert_eq!(week["count"], 1);
    }

    #[test]
    fn help_and_continue_library_read_snapshot() {
        let snapshot = json!({
            "saved": [title(1, "A", 2020, 8.0, &["Komedi"], 12)],
            "marathon": [],
            "history": [],
            "follows": [],
            "watched_ids": [],
            "continue": [{"title_id": 1, "name": "A", "season": 1, "episode": 4, "progress": 0.4}],
            "watched_episodes": 3
        });
        let cont = continue_impl(&snapshot, &json!({"limit": 5})).unwrap();
        assert_eq!(cont["count"], 1);
        let lib = library_impl(&snapshot, &json!({"section": "summary"})).unwrap();
        assert_eq!(lib["favorites"], 1);
        assert_eq!(lib["watched_episodes"], 3);
        let help = help_impl(&json!({"query": "indirme klasörü"})).unwrap();
        assert!(help["answers"][0]["answer"]
            .as_str()
            .unwrap()
            .contains("İndirilenler"));
        let help = help_impl(&json!({"query": "bilinmeyen konu"})).unwrap();
        assert!(help["answers"][0]["answer"]
            .as_str()
            .unwrap()
            .contains("özellikleri"));
    }
}
