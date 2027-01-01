//! mpv atlama-şeridi mantığı: süre birleştirme, input.conf üretimi,
//! tuş/OSD komutları ve plan durumu. Ham soket ilkelleri player.rs'te,
//! API ayrıştırma api.rs'te kalır; burası ikisini mpv'ye bağlar.

use std::time::{Duration, Instant};

use crate::api::{CachedSkip, FansubInfo, SkipMeta, SkipTimes, TauVideoMeta};
use crate::music;

/// MKV chapter işareti. `end`, bir sonraki chapter'ın başlangıcı veya
/// dosya süresidir.
#[derive(Clone, Debug, PartialEq)]
pub struct ChapterMark {
    pub title: String,
    pub start: f64,
    pub end: f64,
}

/// Chapter'lardan çıkarılan plan. `named`, başlıkta OP/ED geçtiğini
/// gösterir; isimli plan API planından daha güvenilirdir.
#[derive(Clone, Debug, PartialEq)]
pub struct ChapterPlan {
    pub times: SkipTimes,
    pub named: bool,
    pub source: String,
}

/// Tek bölümün atlama durumu: süreler + şarkılar + kaynak etiketi.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SkipPlan {
    pub times: SkipTimes,
    pub music_op: Option<String>,
    pub music_ed: Option<String>,
    pub song_url: Option<String>,
    pub source: String,
}

impl SkipPlan {
    /// Resmi cevaptan plan kurar (filtreli süreler + şarkılar + bağlantı).
    pub fn from_official(sm: &SkipMeta, source: &str) -> SkipPlan {
        SkipPlan {
            times: sm.sanitized_times(),
            music_op: sm.music_line(),
            music_ed: sm.outro_music_line(),
            song_url: music::pick_song_url(sm.music.as_ref(), sm.outro_music.as_ref()),
            source: source.to_string(),
        }
    }

    /// Önbellekten plan kurar.
    pub fn from_cached(cs: &CachedSkip, source: &str) -> SkipPlan {
        SkipPlan {
            times: cs.times.clone(),
            music_op: cs.music_op.clone(),
            music_ed: cs.music_ed.clone(),
            song_url: cs.song_url.clone(),
            source: source.to_string(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.times.op_end.is_none() && self.times.ed_end.is_none()
    }

    /// Önbelleğe giren veri (ömür bağımsız).
    pub fn cached(&self) -> CachedSkip {
        CachedSkip {
            times: self.times.clone(),
            music_op: self.music_op.clone(),
            music_ed: self.music_ed.clone(),
            song_url: self.song_url.clone(),
        }
    }
}

/// libmpv `chapter-list` JSON'undan chapter işaretleri üretir.
/// mpv nesnesi: `[{"title":"...", "time":12.3}, ...]`.
pub fn chapters_from_mpv_json(raw: &str, duration: f64) -> Vec<ChapterMark> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    let mut starts: Vec<(String, f64)> = arr
        .iter()
        .map(|c| {
            (
                c["title"].as_str().unwrap_or("").to_string(),
                c["time"].as_f64().unwrap_or(0.0).max(0.0),
            )
        })
        .collect();
    starts.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::with_capacity(starts.len());
    for (i, (title, start)) in starts.iter().enumerate() {
        let end = starts
            .get(i + 1)
            .map(|(_, t)| *t)
            .unwrap_or(duration)
            .max(*start);
        out.push(ChapterMark {
            title: title.clone(),
            start: *start,
            end,
        });
    }
    out
}

fn chapter_name(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn has_op_name(title: &str) -> bool {
    let n = chapter_name(title);
    n == "op"
        || n.contains("opening")
        || n.contains("intro")
        || n.contains("acilis")
        || n.contains("オープニング")
}

fn has_ed_name(title: &str) -> bool {
    let n = chapter_name(title);
    n == "ed"
        || n.contains("ending")
        || n.contains("outro")
        || n.contains("kapanis")
        || n.contains("エンディング")
}

fn range_ok(start: f64, end: f64) -> bool {
    start >= 0.0 && end > start && end - start >= 5.0
}

/// Chapter listesinden OP/ED çıkarır. Önce isimli chapter'lar, yoksa
/// VeilzonSubs dosyalarındaki doğrulanmış konum deseni kullanılır:
/// 2. chapter ~90 sn OP, sondan önceki ~90 sn chapter ED.
pub fn plan_from_chapters(chapters: &[ChapterMark], duration: f64) -> Option<ChapterPlan> {
    if chapters.len() < 3 || !(duration > 0.0) {
        return None;
    }
    let named_op = chapters
        .iter()
        .find(|c| has_op_name(&c.title) && range_ok(c.start, c.end));
    let named_ed = chapters
        .iter()
        .rev()
        .find(|c| has_ed_name(&c.title) && range_ok(c.start, c.end));
    let named = named_op.is_some() || named_ed.is_some();

    let (op, ed) = if let (Some(op), Some(ed)) = (named_op, named_ed) {
        (Some((op.start, op.end)), Some((ed.start, ed.end)))
    } else {
        // Konumsal yedek: yalnız güvenli desende uygula.
        let op = chapters.iter().enumerate().find_map(|(i, c)| {
            let d = c.end - c.start;
            (i >= 1
                && (60.0..=120.0).contains(&d)
                && c.start < duration * 0.25
                && c.start < duration * 0.5)
                .then_some((c.start, c.end))
        });
        let ed = chapters.iter().rev().find_map(|c| {
            let d = c.end - c.start;
            (c.start > duration * 0.70 && (60.0..=120.0).contains(&d)).then_some((c.start, c.end))
        });
        let (op, ed) = match (op, ed) {
            (Some(op), Some(ed)) if ed.0 > op.1 => (Some(op), Some(ed)),
            _ => (
                named_op.map(|c| (c.start, c.end)),
                named_ed.map(|c| (c.start, c.end)),
            ),
        };
        (op, ed)
    };

    let times = SkipTimes {
        op_start: op.map(|v| v.0),
        op_end: op.map(|v| v.1),
        ed_start: ed.map(|v| v.0),
        ed_end: ed.map(|v| v.1),
    };
    if times.op_end.is_none() && times.ed_end.is_none() {
        return None;
    }
    Some(ChapterPlan {
        times,
        named,
        source: if named {
            "MKV bölümleri".to_string()
        } else {
            "MKV bölümleri (konum)".to_string()
        },
    })
}

fn fill_times(base: &mut SkipTimes, fallback: &SkipTimes) {
    if base.op_start.is_none() {
        base.op_start = fallback.op_start;
        base.op_end = fallback.op_end;
    }
    if base.ed_start.is_none() {
        base.ed_start = fallback.ed_start;
        base.ed_end = fallback.ed_end;
    }
}

/// Chapter planı ile API planını birleştirir. İsimli chapter en güvenilir,
/// sonra API, sonra konumsal chapter gelir. Müzik her zaman API'den korunur.
pub fn merge_plans(api: Option<SkipPlan>, chapter: Option<ChapterPlan>) -> Option<SkipPlan> {
    match (api, chapter) {
        (None, None) => None,
        (Some(api), None) => Some(api),
        (None, Some(chapter)) => Some(SkipPlan {
            times: chapter.times,
            music_op: None,
            music_ed: None,
            song_url: None,
            source: chapter.source,
        }),
        (Some(api), Some(chapter)) => {
            let mut times = if chapter.named {
                chapter.times.clone()
            } else {
                api.times.clone()
            };
            fill_times(
                &mut times,
                if chapter.named {
                    &api.times
                } else {
                    &chapter.times
                },
            );
            Some(SkipPlan {
                times,
                music_op: api.music_op,
                music_ed: api.music_ed,
                song_url: api.song_url,
                source: if chapter.named {
                    chapter.source
                } else {
                    api.source
                },
            })
        }
    }
}

/// Video açılmadan önce atlama planını çözer (resolve worker'ında çağrılır).
/// Sıra: sır → meta (aynalar, yedek best-video) → önbellek → most-sought (retry).
/// Başarısızlıkta None + stderr'e sebep (ağ-hatası vs boş-DB ayrımıyla).
pub fn fetch_plan_for_embeds(
    client: &crate::api::Client,
    title_id: u64,
    season: u64,
    episode: u64,
    fast_embeds: &[String],
    fallback_embeds: &[String],
    manual_secret: &str,
) -> Option<SkipPlan> {
    fetch_plan_for_embeds_with_sources(
        client,
        title_id,
        season,
        episode,
        fast_embeds,
        fallback_embeds,
        &[],
        manual_secret,
    )
}

/// Seçili kaynağın planı yoksa diğer fansub kaynaklarının aynalarını da
/// dener. Her kaynakta yalnız tau embed'leri taranır; plan DB'si zaten
/// tau meta üzerinden çözülür.
pub fn fetch_plan_for_embeds_with_sources(
    client: &crate::api::Client,
    title_id: u64,
    season: u64,
    episode: u64,
    fast_embeds: &[String],
    fallback_embeds: &[String],
    other_sources: &[FansubInfo],
    manual_secret: &str,
) -> Option<SkipPlan> {
    // Sır sırası: el girdisi → kasa → gömülü varsayılan (hiçbiri yoksa
    // imzasız denenir; intro/outro herkese açık, müzik imzada gelebilir).
    let (secret, src) = match client.resolve_skip_secret(manual_secret) {
        Some((s, src)) => (Some(s), src),
        None => {
            eprintln!("[SKIP-RESMI] sır yok, imzasız devam ediliyor");
            (None, "imzasiz")
        }
    };
    let mut seen: Vec<String> = Vec::new();

    // 1) Seçili kalite/fansub aynaları (sırayla yedek aynalar dahil).
    for embeds in [fast_embeds, fallback_embeds] {
        if let Some(meta) = client.tau_meta_from_embeds(embeds) {
            if let Some(plan) = plan_from_meta(client, &meta, secret.as_deref(), src, &mut seen) {
                return Some(plan);
            }
        }
    }

    // 2) Sunucunun "en iyi video" seçimi.
    match client.resolve_best_video_full(title_id, episode, season) {
        Ok((_, Some(meta))) => {
            if let Some(plan) =
                plan_from_meta(client, &meta, secret.as_deref(), "en iyi video", &mut seen)
            {
                return Some(plan);
            }
        }
        Ok((_, None)) => eprintln!("[SKIP-RESMI] best-video meta döndürmedi"),
        Err(e) => eprintln!("[SKIP-RESMI] best-video: {e}"),
    }

    // 3) Diğer fansub kaynakları. Ağ isteği birikmesin diye kaynak ve
    // ayna sayısı sınırlı; toplam tarama 8 saniyede kesilir.
    let deadline = Instant::now() + Duration::from_secs(8);
    for fs in other_sources {
        if Instant::now() >= deadline {
            eprintln!("[SKIP-RESMI] diğer kaynak taraması zaman aşımı");
            break;
        }
        let tau_urls: Vec<String> = fs
            .mirrors
            .iter()
            .map(|m| m.url.clone())
            .filter(|u| crate::api::parse_tau_embed(u).is_some())
            .take(3)
            .collect();
        if tau_urls.is_empty() {
            continue;
        }
        eprintln!("[SKIP-RESMI] diğer kaynak deneniyor: {}", fs.name);
        if let Some(meta) = client.tau_meta_from_embeds(&tau_urls) {
            if let Some(plan) =
                plan_from_meta(client, &meta, secret.as_deref(), &fs.name, &mut seen)
            {
                eprintln!("[SKIP-RESMI] plan diğer kaynaktan alındı: {}", fs.name);
                return Some(plan);
            }
        }
    }
    None
}

/// Bölüm süresine göre bariz hatalı API aralıklarını eler: intro ilk %45'te,
/// outro son %55'te olmalı. (Örn. 24 dk'lık bölümde 19:35 "intro" kaydı.)
fn sanitize_api_plan(mut plan: SkipPlan, duration: f64) -> SkipPlan {
    if !(duration > 60.0) {
        return plan;
    }
    if plan
        .times
        .op_start
        .is_some_and(|from| from > duration * 0.45)
    {
        plan.times.op_start = None;
        plan.times.op_end = None;
    }
    if plan
        .times
        .ed_start
        .is_some_and(|from| from < duration * 0.45)
    {
        plan.times.ed_start = None;
        plan.times.ed_end = None;
    }
    plan
}

/// Tek bir tau meta için önbellek + resmi most-sought çözümü. Aynı slug
/// birden çok kaynakta geçerse ikinci kez ağ isteği atılmaz.
fn plan_from_meta(
    client: &crate::api::Client,
    meta: &TauVideoMeta,
    secret: Option<&str>,
    label: &str,
    seen: &mut Vec<String>,
) -> Option<SkipPlan> {
    let slug = meta.most_sought_slug();
    if seen.iter().any(|s| s == &slug) {
        return None;
    }
    seen.push(slug.clone());
    if let Some(cs) = client.skip_cache_get(&slug) {
        eprintln!("[SKIP-RESMI] (önbellek) slug={slug}");
        let plan = sanitize_api_plan(SkipPlan::from_cached(&cs, "kasa (önbellek)"), meta.duration);
        if !plan.is_empty() {
            return Some(plan);
        }
    }
    match client.fetch_official_skip(meta, secret) {
        Ok(sm) => {
            let plan = sanitize_api_plan(SkipPlan::from_official(&sm, label), meta.duration);
            if plan.is_empty() {
                eprintln!("[SKIP-RESMI] (kaynak={label}) slug={slug} resmi boş (DB'de yok)");
                return None;
            }
            eprintln!(
                "[SKIP-RESMI] (kaynak={label}) slug={slug} op={:?}-{:?} ed={:?}-{:?}",
                plan.times.op_start, plan.times.op_end, plan.times.ed_start, plan.times.ed_end
            );
            client.skip_cache_put(&slug, &plan.cached());
            Some(plan)
        }
        Err(e) => {
            eprintln!("[SKIP-RESMI] slug={slug} alınamadı: {e:?}");
            None
        }
    }
}

/// Harici mpv'de chapter planı sonradan geldiğinde `s`/`e` tuşlarını
/// güncellemek için IPC komutları üretir.
pub fn keybind_cmds(t: &SkipTimes, source: &str) -> Vec<String> {
    input_conf(t, source)
        .lines()
        .filter_map(|line| {
            let (key, cmd) = line.split_once(' ')?;
            (key == "s" || key == "e").then(|| {
                format!(
                    "{}\n",
                    serde_json::json!({"command": ["keybind", key, cmd]})
                )
            })
        })
        .collect()
}

/// mpv input.conf içeriği. Boş sürelerde "bulunamadı" metni yazar
/// (ebedi placeholder yerine dürüst durum).
/// Atlama OSD'leri sol-alta sabitlenir (M tuşu sağ-üste taşımış olabilir).
pub fn input_conf(t: &SkipTimes, source: &str) -> String {
    let fmt_sec = |sec: f64| -> String {
        let s = sec as u64;
        format!("{:02}:{:02}", s / 60, s % 60)
    };
    let align =
        "set osd-align-x left; set osd-align-y bottom; set osd-margin-x 30; set osd-margin-y 30;";
    let skip_cmd = if let (Some(st), Some(et)) = (t.op_start, t.op_end) {
        format!("s seek {et:.1} absolute; {align} show-text \"⏩ İntro Atlandı ({source}: {} → {})\" 3000\n", fmt_sec(st), fmt_sec(et))
    } else {
        format!("s {align} show-text \"⚠️ İntro zamanı bulunamadı\" 2500\n")
    };
    let outro_cmd = if let (Some(st), Some(et)) = (t.ed_start, t.ed_end) {
        format!("e seek {et:.1} absolute; {align} show-text \"⏩ Outro Atlandı ({source}: {} → {})\" 3000\n", fmt_sec(st), fmt_sec(et))
    } else {
        format!("e {align} show-text \"⚠️ Outro zamanı bulunamadı\" 2500\n")
    };
    format!("{skip_cmd}{outro_cmd}S seek -30; {align} show-text \"⏪ 30s Geri\" 2000\nEnd ignore\nn quit 42\np quit 43\nCtrl+RIGHT quit 42\n")
}

/// mpv IPC JSON'una gömülecek metni güvenli yapar (tırnak/tersbölü kırar).
pub fn mpv_safe_text(s: &str) -> String {
    s.replace('\\', "/").replace('"', "'")
}

/// Tek noktadan OSD komutu kurar (kaçış dahil).
pub fn show_text_cmd(text: &str, ms: u32) -> String {
    let safe = mpv_safe_text(text);
    format!("{{\"command\":[\"show-text\", \"{safe}\", {ms}]}}\n")
}

/// Atlama OSD dizisi: önce sol-alt hizayı ilan eder (M tuşu sağ-üste
/// taşımış olabilir), sonra metni gösterir. Kendini iyileştirir.
pub fn skip_osd_cmds(text: &str, ms: u32) -> Vec<String> {
    vec![
        "{\"command\":[\"set_property\", \"osd-align-x\", \"left\"]}\n".to_string(),
        "{\"command\":[\"set_property\", \"osd-align-y\", \"bottom\"]}\n".to_string(),
        "{\"command\":[\"set_property\", \"osd-margin-x\", 30]}\n".to_string(),
        "{\"command\":[\"set_property\", \"osd-margin-y\", 30]}\n".to_string(),
        show_text_cmd(text, ms),
    ]
}

/// İntro başlangıç bildirimi (şarkı varsa eklenir).
pub fn prompt_op(music: Option<&str>) -> String {
    let mut msg = "⏩ İntro Başladı ('s' ile atlayabilirsiniz)".to_string();
    if let Some(m) = music {
        msg.push_str(&format!(" • {m}"));
    }
    msg
}

/// Outro başlangıç bildirimi (şarkı varsa eklenir).
pub fn prompt_ed(music: Option<&str>) -> String {
    let mut msg = "🏁 Outro Başladı".to_string();
    if let Some(m) = music {
        msg.push_str(&format!(" • {m}"));
    }
    msg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::SkipTimes;

    fn chapters(v: &[(f64, f64, &str)]) -> Vec<ChapterMark> {
        v.iter()
            .map(|(s, e, t)| ChapterMark {
                title: (*t).to_string(),
                start: *s,
                end: *e,
            })
            .collect()
    }

    #[test]
    fn named_chapters_map_to_op_ed() {
        let c = chapters(&[
            (0.0, 90.007, "Avant"),
            (90.007, 179.888, "Opening"),
            (179.888, 641.933, "A Part"),
            (641.933, 1329.912, "B Part"),
            (1329.912, 1421.929, "Ending"),
        ]);
        let p = plan_from_chapters(&c, 1421.927).unwrap();
        assert!(p.named);
        assert_eq!(
            (p.times.op_start, p.times.op_end),
            (Some(90.007), Some(179.888))
        );
        assert_eq!(
            (p.times.ed_start, p.times.ed_end),
            (Some(1329.912), Some(1421.929))
        );
    }

    #[test]
    fn generic_veilzon_chapters_use_positional_pattern() {
        let s2 = chapters(&[
            (0.0, 124.999, "Chapter 01"),
            (124.999, 214.839, "Chapter 02"),
            (214.839, 749.832, "Chapter 03"),
            (749.832, 1329.828, "Chapter 04"),
            (1329.828, 1419.835, "Chapter 05"),
            (1419.835, 1452.055, "Chapter 06"),
        ]);
        let p = plan_from_chapters(&s2, 1451.709).unwrap();
        assert!(!p.named);
        assert_eq!(
            (p.times.op_start, p.times.op_end),
            (Some(124.999), Some(214.839))
        );
        assert_eq!(
            (p.times.ed_start, p.times.ed_end),
            (Some(1329.828), Some(1419.835))
        );
    }

    #[test]
    fn chapter_json_is_sorted_and_clamped() {
        let raw =
            r#"[{"title":"B","time":90.0},{"title":"A","time":-0.083},{"title":"C","time":120.0}]"#;
        let c = chapters_from_mpv_json(raw, 200.0);
        assert_eq!(c[0].start, 0.0);
        assert_eq!(c[0].end, 90.0);
        assert_eq!(c[2].end, 200.0);
    }

    #[test]
    fn merge_prefers_named_chapters_and_keeps_music() {
        let chapter = ChapterPlan {
            times: SkipTimes {
                op_start: Some(90.0),
                op_end: Some(180.0),
                ed_start: Some(1329.0),
                ed_end: Some(1420.0),
            },
            named: true,
            source: "MKV bölümleri".into(),
        };
        let api = SkipPlan {
            times: SkipTimes {
                op_start: Some(63.0),
                op_end: Some(147.0),
                ed_start: None,
                ed_end: None,
            },
            music_op: Some("🎵 Açılış".into()),
            music_ed: None,
            song_url: None,
            source: "kasa".into(),
        };
        let p = merge_plans(Some(api), Some(chapter)).unwrap();
        assert_eq!(
            (p.times.op_start, p.times.op_end),
            (Some(90.0), Some(180.0))
        );
        assert_eq!(p.music_op.as_deref(), Some("🎵 Açılış"));
    }

    #[test]
    fn merge_positional_chapter_only_fills_api_gaps() {
        let chapter = ChapterPlan {
            times: SkipTimes {
                op_start: Some(90.0),
                op_end: Some(180.0),
                ed_start: Some(1329.0),
                ed_end: Some(1420.0),
            },
            named: false,
            source: "MKV bölümleri (konum)".into(),
        };
        let api = SkipPlan {
            times: SkipTimes {
                op_start: Some(60.0),
                op_end: Some(150.0),
                ed_start: None,
                ed_end: None,
            },
            music_op: None,
            music_ed: None,
            song_url: None,
            source: "kasa".into(),
        };
        let p = merge_plans(Some(api), Some(chapter)).unwrap();
        assert_eq!(
            (p.times.op_start, p.times.op_end),
            (Some(60.0), Some(150.0))
        );
        assert_eq!(
            (p.times.ed_start, p.times.ed_end),
            (Some(1329.0), Some(1420.0))
        );
    }

    #[test]
    fn implausible_api_times_are_dropped_by_duration() {
        let plan = SkipPlan {
            times: SkipTimes {
                op_start: Some(1175.0),
                op_end: Some(1262.0),
                ed_start: None,
                ed_end: None,
            },
            music_op: None,
            music_ed: None,
            song_url: None,
            source: "kasa".into(),
        };
        let p = sanitize_api_plan(plan, 1470.0);
        assert!(p.times.op_start.is_none() && p.times.op_end.is_none());
        assert!(p.is_empty());
    }

    #[test]
    fn plan_from_official_jjk_case() {
        let sm = crate::api::parse_skip_meta(&serde_json::json!({
            "intro": {"from": 63, "to": 147},
            "outro": {"from": 8, "to": 4},
        }));
        let p = SkipPlan::from_official(&sm, "kasa");
        assert_eq!(
            (p.times.op_start, p.times.op_end),
            (Some(63.0), Some(147.0))
        );
        assert!(
            p.times.ed_start.is_none() && p.times.ed_end.is_none(),
            "çöp outro elenmeli"
        );
        assert!(!p.is_empty());
        assert!(p.music_op.is_none() && p.music_ed.is_none());
        assert_eq!(SkipPlan::default().is_empty(), true);
    }

    #[test]
    fn skip_osd_cmds_pin_bottom_left() {
        let cmds = skip_osd_cmds("⏩ İntro", 4000);
        assert_eq!(cmds.len(), 5, "4 hiza + 1 metin");
        assert!(cmds[0].contains("osd-align-x") && cmds[0].contains("left"));
        assert!(cmds[1].contains("osd-align-y") && cmds[1].contains("bottom"));
        assert!(cmds[4].contains("show-text") && cmds[4].contains("4000"));
    }

    #[test]
    fn input_conf_shapes() {
        let t = SkipTimes {
            op_start: Some(43.0),
            op_end: Some(133.0),
            ed_start: None,
            ed_end: None,
        };
        let c = input_conf(&t, "resmi kaynak");
        assert!(c.contains("s seek 133.0 absolute"), "tuş: {c}");
        assert!(
            c.contains("resmi kaynak: 00:43 → 02:13"),
            "kaynak+aralık: {c}"
        );
        assert!(c.contains("Outro zamanı bulunamadı"), "eksik çift: {c}");
        let empty = input_conf(&SkipTimes::default(), "x");
        assert!(
            empty.contains("İntro zamanı bulunamadı") && empty.contains("Outro zamanı bulunamadı"),
            "boş conf dürüst olmalı: {empty}"
        );
        assert!(empty.contains("S seek -30"), "geri tuşu korunmalı");
        assert!(c.contains("n quit 42"), "sonraki bölüm tuşu: {c}");
        assert!(c.contains("p quit 43"), "önceki bölüm tuşu: {c}");
        assert!(c.contains("Ctrl+RIGHT quit 42"), "klavye sonraki: {c}");
    }

    #[test]
    fn keybind_cmds_update_s_and_e() {
        let t = SkipTimes {
            op_start: Some(90.0),
            op_end: Some(180.0),
            ed_start: Some(1329.0),
            ed_end: Some(1420.0),
        };
        let cmds = keybind_cmds(&t, "MKV bölümleri");
        assert_eq!(cmds.len(), 2);
        assert!(cmds[0].contains("\"keybind\""));
        assert!(cmds[0].contains("\"s\""));
        assert!(cmds[1].contains("\"e\""));
        assert!(cmds[0].contains("seek 180.0 absolute"));
    }

    #[test]
    fn mpv_safe_text_neutralizes_json_breakers() {
        let out = mpv_safe_text("🎵 \"Quoted\" \\ Title — A");
        assert!(!out.contains('"'), "tırnak kalmamalı: {out}");
        assert!(!out.contains('\\'), "tersbölü kalmamalı: {out}");
        assert!(
            out.contains("Quoted") && out.contains("Title"),
            "içerik korunmalı: {out}"
        );
    }

    #[test]
    fn show_text_and_prompts() {
        let cmd = show_text_cmd("a \"b\" c", 8000);
        assert!(
            cmd.contains("a 'b' c") && cmd.contains("8000"),
            "cmd: {cmd}"
        );
        let v: serde_json::Value =
            serde_json::from_str(cmd.trim()).expect("IPC JSON geçerli olmalı");
        assert_eq!(v["command"][0], "show-text");
        assert!(prompt_op(None).contains("İntro Başladı"));
        assert!(
            prompt_op(Some("🎵 X — Y")).contains("🎵 X — Y"),
            "şarkı eklenmeli"
        );
        assert!(prompt_ed(None).contains("Outro Başladı"));
        assert!(prompt_ed(Some("🎵 Z")).contains("🎵 Z"));
    }

    #[test]
    fn cached_roundtrip_preserves_music() {
        let sm = crate::api::parse_skip_meta(&serde_json::json!({
            "intro": {"from": 134, "to": 225, "count": 11},
            "music": {
                "title": "KICK BACK",
                "artist": "Kenshi Yonezu",
                "spotify_url": "https://open.spotify.com/track/3khEEPRyBeOUabbmOPJzAG",
                "song_link": "https://lis.tn/vxTbeD"
            }
        }));
        let p = SkipPlan::from_official(&sm, "varsayılan");
        assert!(!p.is_empty());
        assert!(p.music_op.as_deref().unwrap_or("").contains("KICK BACK"));
        assert_eq!(
            p.song_url.as_deref(),
            Some("https://open.spotify.com/track/3khEEPRyBeOUabbmOPJzAG")
        );
        let back = SkipPlan::from_cached(&p.cached(), "kasa (önbellek)");
        assert_eq!(back.music_op, p.music_op);
        assert_eq!(back.music_ed, p.music_ed);
        assert_eq!(back.song_url, p.song_url);
        assert_eq!(back.times, p.times);
    }
}
