//! Çalışan uygulamanın kanonik sürümü.
//!
//! `Cargo.toml` üç parçalı semver taşır; dört parçalı yayın sürümü
//! `VERSION` dosyasından `build.rs` ile `ANIMECIX_VERSION` olarak gömülür.

pub const APP_VERSION: &str = env!("ANIMECIX_VERSION");

#[allow(dead_code)] // Sürüm kapısı/araçları için ortak doğrulayıcı.
pub fn is_supported(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    if !(3..=4).contains(&parts.len()) {
        return false;
    }
    if !parts
        .iter()
        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    if parts.len() == 4 {
        let build = parts[3];
        return build.len() == 4 && build != "0000";
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_version_matches_version_source() {
        let expected = option_env!("ANIMECIX_VERSION")
            .map(str::to_string)
            .unwrap_or_else(|| include_str!("../VERSION").trim().to_string());
        assert_eq!(APP_VERSION, expected);
    }

    #[test]
    fn supported_versions_are_three_or_four_numeric_parts() {
        assert!(is_supported("1.5.0"));
        assert!(is_supported("1.5.0.0001"));
        assert!(!is_supported("1.5.0.0000"));
        assert!(!is_supported("1.5.0.1"));
        assert!(!is_supported("1.5.0.0001-rc1"));
        assert!(!is_supported("1.5"));
    }
}
