use super::{GroupSpec, SettingSpec};

pub fn groups() -> Vec<GroupSpec> {
    vec![GroupSpec::new(
        "İndirmeler",
        vec![
            SettingSpec::switch(
                "wifi_only_downloads",
                "Yalnızca Wi-Fi ile İndir",
                "Mobil veri kullanılırken indirmeler duraklar",
                false,
            ),
            SettingSpec::select(
                "download_quality",
                "İndirme Kalitesi",
                "İndirilen bölümler için tercih edilen kalite",
                "best",
                &[
                    ("best", "Otomatik"),
                    ("1080p", "1080p"),
                    ("720p", "720p"),
                    ("480p", "480p"),
                ],
            ),
            SettingSpec::slider(
                "download_connections",
                "İndirme Bağlantıları",
                "Aynı anda kullanılacak en fazla bağlantı",
                4.0,
                1.0,
                16.0,
                1.0,
                None,
            ),
        ],
    )]
}
