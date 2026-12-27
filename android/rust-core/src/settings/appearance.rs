use super::{GroupSpec, SettingSpec};

const THEMES: &[(&str, &str)] = &[
    ("koyu", "Mavi"),
    ("bordo", "Bordo"),
    ("orman", "Yeşil"),
    ("lacivert", "Lacivert"),
    ("mor", "Mor"),
    ("aurora", "Aurora"),
    ("gunbatimi", "Gün Batımı"),
    ("neon", "Neon"),
    ("aurora_akisi", "Turkuaz"),
    ("alacakaranlik", "Gül"),
];

pub fn groups() -> Vec<GroupSpec> {
    vec![GroupSpec::new(
        "Görünüm",
        vec![
            SettingSpec::select(
                "app_theme",
                "Uygulama Teması",
                "Açık, koyu veya AMOLED siyahı",
                "dark",
                &[("light", "Açık"), ("dark", "Koyu"), ("amoled", "AMOLED")],
            ),
            SettingSpec::select(
                "theme_palette",
                "Vurgu Rengi",
                "Düğmeler ve ilerleme çubukları için renk",
                "koyu",
                THEMES,
            ),
            SettingSpec::select(
                "text_scale",
                "Yazı Boyutu",
                "Uygulamadaki metinlerin boyutu",
                "normal",
                &[("small", "Küçük"), ("normal", "Normal"), ("large", "Büyük")],
            ),
            SettingSpec::switch(
                "show_home_hero",
                "Öne Çıkan Anime",
                "Ana sayfada büyük öne çıkan alanı göster",
                true,
            ),
            SettingSpec::switch(
                "show_continue_watching",
                "Kaldığın Yerden Satırı",
                "Ana sayfada son izlediklerini göster",
                true,
            ),
        ],
    )]
}
