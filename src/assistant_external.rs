use crate::api::Title;
use serde_json::{json, Value};

/// AnimeciX site bağlantısı:
/// - film: https://animecix.tv/movies/{id}
/// - dizi + sezon/bölüm ikisi de varsa: https://animecix.tv/series/{id}/seasons/{season}/episodes/{episode}
/// - dizi (bölüm yoksa): https://animecix.tv/series/{id}
pub fn site_url(title: &Title, season: Option<u64>, episode: Option<u64>) -> String {
    if title.is_movie() {
        return format!("https://animecix.tv/movies/{}", title.id);
    }
    match (season, episode) {
        (Some(season), Some(episode)) => format!(
            "https://animecix.tv/series/{}/seasons/{}/episodes/{}",
            title.id, season, episode
        ),
        _ => format!("https://animecix.tv/series/{}", title.id),
    }
}

/// Ekran görüntüsü sonucunu modele güvenli biçimde döndürür:
/// {"file": "...png", "folder": "Resimler/AnimeciX", "copied_to_clipboard": true}
/// Tam ev yolunu asla döndürmez; dosya adı yoksa "ekran-goruntusu.png" gibi güvenli bir ad kullan.
pub fn screenshot_result(path: &str) -> Value {
    let file = std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("ekran-goruntusu.png");
    json!({
        "file": file,
        "folder": "Resimler/AnimeciX",
        "copied_to_clipboard": true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(id: u64, kind: &str) -> Title {
        Title {
            id,
            title_type: Some(kind.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn movie_url_uses_movies_path() {
        let movie = title(42, "movie");
        assert_eq!(
            site_url(&movie, Some(1), Some(2)),
            "https://animecix.tv/movies/42"
        );
    }

    #[test]
    fn series_url_without_episode_uses_series_path() {
        let series = title(7, "series");
        assert_eq!(
            site_url(&series, None, None),
            "https://animecix.tv/series/7"
        );
        assert_eq!(
            site_url(&series, Some(2), None),
            "https://animecix.tv/series/7"
        );
    }

    #[test]
    fn series_season_episode_url() {
        let series = title(7, "series");
        assert_eq!(
            site_url(&series, Some(3), Some(12)),
            "https://animecix.tv/series/7/seasons/3/episodes/12"
        );
    }

    #[test]
    fn screenshot_result_hides_full_path_and_returns_fields() {
        let result = screenshot_result("/home/kullanici/Resimler/AnimeciX/ekran.png");
        assert_eq!(result["file"], "ekran.png");
        assert_eq!(result["folder"], "Resimler/AnimeciX");
        assert_eq!(result["copied_to_clipboard"], true);
        assert!(!result.to_string().contains("/home/kullanici"));
    }

    #[test]
    fn screenshot_result_falls_back_when_filename_missing() {
        let empty = screenshot_result("");
        assert_eq!(empty["file"], "ekran-goruntusu.png");
        assert_eq!(empty["folder"], "Resimler/AnimeciX");
        assert_eq!(empty["copied_to_clipboard"], true);

        let dir_only = screenshot_result("/home/kullanici/Resimler/AnimeciX/");
        assert_eq!(dir_only["file"], "AnimeciX");
    }
}
