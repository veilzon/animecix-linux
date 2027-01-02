//! Asistanın medya indirme araçları için saf yardımcılar.
//! GTK'dan bağımsızdır; yalnızca indirme kayıtları üzerinde seçim yapar.

use crate::download::{DownloadRecord, DownloadStatus};

pub struct DownloadQuery<'a> {
    /// Kullanıcının araç argümanındaki başlık sorgusu (varsa)
    pub title: Option<&'a str>,
    /// Uygulamada açık seri adı/varsa
    pub current_title: Option<&'a str>,
    pub current_title_id: Option<u64>,
    /// Açık/oynayan bölüm
    pub current_season: Option<u64>,
    pub current_episode: Option<u64>,
    /// Araç argümanındaki sezon/bölüm (varsa)
    pub season: Option<u64>,
    pub episode: Option<u64>,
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

fn name_contains(haystack: &str, needle: &str) -> bool {
    let h = fold(haystack);
    let n = fold(needle);
    !n.is_empty() && h.contains(&n)
}

/// Tekil indirme kontrolü için hedef kayıt id'sini seçer.
/// `resume == false` ise pause_item (Queued/Downloading), `true` ise resume_item (Paused/Error).
/// Kurallar:
/// - Başlık filtresi: query.title doluysa fold/Türkçe duyarsız içerme eşleşmesi; boşsa current_title_id eşleşmesi veya current_title ad eşleşmesi kullanılır. İkisi de yoksa Err("Hangi indirme? Seri adı belirt").
/// - Sezon/bölüm: argümandaki season/episode öncelikli; yoksa ve başlık açık seriyle eşleşiyorsa current_season/current_episode kullanılır.
/// - Durum filtresi: pause için DownloadStatus::Queued | Downloading, resume için DownloadStatus::Paused | Error(_).
/// - Uygun kayıt yoksa Err("Uygun indirme bulunamadı").
/// - Birden fazla uygun kayıt varsa Err("Birden fazla indirme eşleşti; sezon ve bölüm belirt") (tek hedef zorunlu).
/// - Tam bir eşleşme varsa kaydın id'sini döndürür.
pub fn select_download_target(
    records: &[DownloadRecord],
    query: &DownloadQuery<'_>,
    resume: bool,
) -> Result<String, String> {
    let title_query = query.title.map(str::trim).filter(|s| !s.is_empty());
    let current_title = query.current_title.map(str::trim).filter(|s| !s.is_empty());

    // Başlık filtresi ve "açık seriyle eşleşiyor mu" bilgisi.
    let uses_current_title = if let Some(q) = title_query {
        current_title.map(|c| name_contains(c, q)).unwrap_or(false)
    } else if query.current_title_id.is_some() || current_title.is_some() {
        true
    } else {
        return Err("Hangi indirme? Seri adı belirt".to_string());
    };
    let title_matches = |r: &DownloadRecord| -> bool {
        if let Some(q) = title_query {
            name_contains(&r.title, q)
        } else if let Some(id) = query.current_title_id {
            r.title_id == id
        } else if let Some(c) = current_title {
            name_contains(&r.title, c)
        } else {
            false
        }
    };

    let season = query
        .season
        .or_else(|| uses_current_title.then_some(query.current_season).flatten());
    let episode = query.episode.or_else(|| {
        uses_current_title
            .then_some(query.current_episode)
            .flatten()
    });

    let status_ok = |status: &DownloadStatus| {
        if resume {
            matches!(status, DownloadStatus::Paused | DownloadStatus::Error(_))
        } else {
            matches!(status, DownloadStatus::Queued | DownloadStatus::Downloading)
        }
    };

    let matches: Vec<&DownloadRecord> = records
        .iter()
        .filter(|r| {
            title_matches(r)
                && status_ok(&r.status)
                && season.map(|s| r.season == s).unwrap_or(true)
                && episode.map(|e| r.episode == e).unwrap_or(true)
        })
        .collect();

    match matches.as_slice() {
        [] => Err("Uygun indirme bulunamadı".to_string()),
        [only] => Ok(only.id.clone()),
        _ => Err("Birden fazla indirme eşleşti; sezon ve bölüm belirt".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn record(
        id: &str,
        title_id: u64,
        title: &str,
        season: u64,
        episode: u64,
        status: DownloadStatus,
    ) -> DownloadRecord {
        DownloadRecord {
            id: id.to_string(),
            title_id,
            title: title.to_string(),
            season,
            episode,
            is_movie: false,
            ep_name: format!("Bölüm {episode}"),
            fansub: "TestSub".to_string(),
            quality: "1080p".to_string(),
            url: "https://example.com/episode.mkv".to_string(),
            referer: None,
            dest: PathBuf::from(format!("/tmp/{id}.mkv")),
            total: 1000,
            have: 500,
            status,
            skip: None,
        }
    }

    fn empty_query() -> DownloadQuery<'static> {
        DownloadQuery {
            title: None,
            current_title: None,
            current_title_id: None,
            current_season: None,
            current_episode: None,
            season: None,
            episode: None,
        }
    }

    #[test]
    fn selects_single_matching_paused_record_for_resume() {
        let records = vec![record("a", 1, "Frieren", 1, 3, DownloadStatus::Paused)];
        let q = DownloadQuery {
            title: Some("frieren"),
            season: Some(1),
            episode: Some(3),
            ..empty_query()
        };
        assert_eq!(select_download_target(&records, &q, true).unwrap(), "a");
    }

    #[test]
    fn selects_single_matching_active_record_for_pause() {
        let records = vec![
            record("a", 1, "Frieren", 1, 3, DownloadStatus::Queued),
            record("b", 1, "Frieren", 1, 3, DownloadStatus::Downloading),
        ];
        let q = DownloadQuery {
            title: Some("Frieren"),
            season: Some(1),
            episode: Some(3),
            ..empty_query()
        };
        assert_eq!(
            select_download_target(&records, &q, false),
            Err("Birden fazla indirme eşleşti; sezon ve bölüm belirt".to_string())
        );
    }

    #[test]
    fn wrong_status_is_rejected() {
        let records = vec![
            record("a", 1, "Frieren", 1, 3, DownloadStatus::Done),
            record("b", 1, "Frieren", 1, 4, DownloadStatus::Paused),
        ];
        let q = DownloadQuery {
            title: Some("Frieren"),
            season: Some(1),
            episode: Some(3),
            ..empty_query()
        };
        assert_eq!(
            select_download_target(&records, &q, true),
            Err("Uygun indirme bulunamadı".to_string())
        );
        assert_eq!(
            select_download_target(&records, &q, false),
            Err("Uygun indirme bulunamadı".to_string())
        );
    }

    #[test]
    fn multiple_matches_require_season_and_episode() {
        let records = vec![
            record("a", 1, "Frieren", 1, 1, DownloadStatus::Paused),
            record("b", 1, "Frieren", 1, 2, DownloadStatus::Error("ağ".into())),
        ];
        let q = DownloadQuery {
            title: Some("Frieren"),
            ..empty_query()
        };
        assert_eq!(
            select_download_target(&records, &q, true),
            Err("Birden fazla indirme eşleşti; sezon ve bölüm belirt".to_string())
        );
    }

    #[test]
    fn missing_title_returns_error() {
        let records = vec![record("a", 1, "Frieren", 1, 1, DownloadStatus::Paused)];
        let q = empty_query();
        assert_eq!(
            select_download_target(&records, &q, true),
            Err("Hangi indirme? Seri adı belirt".to_string())
        );
    }

    #[test]
    fn uses_current_title_and_episode_context() {
        let records = vec![
            record("a", 7, "Mob Psycho", 2, 4, DownloadStatus::Paused),
            record("b", 7, "Mob Psycho", 2, 5, DownloadStatus::Paused),
            record("c", 8, "Başka Seri", 2, 4, DownloadStatus::Paused),
        ];
        let q = DownloadQuery {
            current_title: Some("Mob Psycho"),
            current_title_id: Some(7),
            current_season: Some(2),
            current_episode: Some(4),
            ..empty_query()
        };
        assert_eq!(select_download_target(&records, &q, true).unwrap(), "a");

        // Türkçe duyarsız başlık sorgusu açık seriyle eşleşirse bölüm bağlamı kullanılır.
        let q = DownloadQuery {
            title: Some("mob pyscho"),
            current_title: Some("Mob Psycho"),
            current_title_id: Some(7),
            current_season: Some(2),
            current_episode: None,
            ..empty_query()
        };
        // Yazım farkı eşleşmediğinden başlık filtresi kayıt dışı kalır.
        assert_eq!(
            select_download_target(&records, &q, true),
            Err("Uygun indirme bulunamadı".to_string())
        );

        let q = DownloadQuery {
            title: Some("mob"),
            current_title: Some("Mob Psycho"),
            current_title_id: Some(7),
            current_season: Some(2),
            current_episode: Some(5),
            ..empty_query()
        };
        assert_eq!(select_download_target(&records, &q, true).unwrap(), "b");
    }

    #[test]
    fn turkish_fold_title_match_works() {
        let records = vec![record(
            "a",
            1,
            "Şirinler Gizemi",
            1,
            1,
            DownloadStatus::Queued,
        )];
        let q = DownloadQuery {
            title: Some("şirinler gizemi"),
            ..empty_query()
        };
        assert_eq!(select_download_target(&records, &q, false).unwrap(), "a");
        let q = DownloadQuery {
            title: Some("SIRINLER"),
            ..empty_query()
        };
        assert_eq!(select_download_target(&records, &q, false).unwrap(), "a");
    }
}
