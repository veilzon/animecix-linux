use super::{GroupSpec, SettingSpec};

pub fn groups() -> Vec<GroupSpec> {
    vec![GroupSpec::new(
        "Oynatma",
        vec![
            SettingSpec::switch(
                "auto_next",
                "Otomatik Sonraki Bölüm",
                "Bölüm bitince sıradaki bölüme geç",
                true,
            ),
            SettingSpec::switch(
                "auto_resume",
                "Kaldığın Yerden Devam",
                "Bölümü kaldığın saniyeden aç",
                true,
            ),
            SettingSpec::select(
                "preferred_quality",
                "Video Kalitesi",
                "Yeni bölümler için tercih edilen kalite",
                "best",
                &[
                    ("best", "Otomatik"),
                    ("1080p", "1080p"),
                    ("720p", "720p"),
                    ("480p", "480p"),
                ],
            ),
            SettingSpec::switch(
                "keep_screen_on",
                "Ekranı Açık Tut",
                "Oynatma sırasında ekran kapanmasın",
                true,
            ),
            SettingSpec::switch(
                "double_tap_seek",
                "Çift Dokunarak Sarma",
                "Ekrana çift dokununca 10 saniye ileri veya geri sar",
                true,
            ),
            SettingSpec::switch(
                "brightness_volume_gestures",
                "Parlaklık ve Ses Hareketleri",
                "Ekranın solunu yukarı/aşağı kaydırarak parlaklığı, sağını kaydırarak sesi ayarla",
                true,
            ),
            SettingSpec::slider(
                "subtitle_size",
                "Altyazı Boyutu",
                "Altyazı yazılarının büyüklüğü",
                55.0,
                25.0,
                90.0,
                5.0,
                Some("%"),
            ),
        ],
    )]
}
