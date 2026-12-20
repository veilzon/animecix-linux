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
        let n: u32 = build.parse().unwrap_or(0);
        return build.len() <= 4 && n > 0 && n <= 9999;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_version_matches_version_file() {
        // build.rs'in VERSION dosyasını gerçekten okuduğunu doğrular.
        assert_eq!(APP_VERSION, include_str!("../VERSION").trim());
    }

    #[test]
    fn supported_versions_are_three_or_four_numeric_parts() {
        assert!(is_supported("1.5.0"));
        assert!(is_supported("1.5.0.0001"));
        assert!(is_supported("1.5.0.0004"));
        assert!(is_supported("1.5.0.0005"));
        assert!(is_supported("1.5.0.0006"));
        assert!(is_supported("1.5.0.0007"));
        assert!(is_supported("1.5.0.0008"));
        assert!(is_supported("1.5.0.0009"));
        assert!(is_supported("1.5.0.0015"));
        assert!(is_supported("1.5.0.0016"));
        assert!(!is_supported("1.5.0.0000"));
        assert!(!is_supported("1.5.0.0"));
        assert!(is_supported("1.5.0.1"));
        assert!(!is_supported("1.5.0.0001-rc1"));
        assert!(!is_supported("1.5"));
    }
}
