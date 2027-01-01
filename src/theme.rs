//! Tam-uygulama tema katmanı: sabit palet + gradyan CSS üretimi.
//! Baz CSS (main.rs) taşınmaz; bu katman window/accent üzerine eklenir.

use gtk::prelude::*;

/// (id, görünen ad). Sıra ComboRow indeksleriyle eşleşir.
/// Yalnızca koyu aile: açık tema kaldırıldı.
pub const THEMES: [(&str, &str); 10] = [
    ("koyu", "Koyu"),
    ("bordo", "Bordo"),
    ("orman", "Orman"),
    ("lacivert", "Lacivert"),
    ("mor", "Mor"),
    ("aurora", "Aurora"),
    ("gunbatimi", "Gün Batımı"),
    ("neon", "Neon"),
    ("aurora_akisi", "Aurora Akışı"),
    ("alacakaranlik", "Alacakaranlık"),
];

pub const DEFAULT_THEME: &str = "koyu";

struct Palette {
    base: &'static str,
    over1: &'static str,
    over2: &'static str,
    accent: &'static str,
    /// Geniş yüzey boyası (bölüm satırları): koyu temada nötr, renklilerde accent.
    row_tint: &'static str,
}

fn palette(id: &str) -> Palette {
    match id {
        "bordo" => Palette {
            base: "#1A0E12",
            over1: "rgba(229,72,77,0.24)",
            over2: "rgba(124,20,40,0.22)",
            accent: "#E5484D",
            row_tint: "#E5484D",
        },
        "orman" => Palette {
            base: "#0D1A13",
            over1: "rgba(46,194,126,0.22)",
            over2: "rgba(20,80,50,0.24)",
            accent: "#2EC27E",
            row_tint: "#2EC27E",
        },
        "lacivert" => Palette {
            base: "#0E1626",
            over1: "rgba(98,160,234,0.26)",
            over2: "rgba(30,60,110,0.24)",
            accent: "#62A0EA",
            row_tint: "#62A0EA",
        },
        "mor" => Palette {
            base: "#170F2B",
            over1: "rgba(124,58,237,0.26)",
            over2: "rgba(219,39,119,0.20)",
            accent: "#7C3AED",
            row_tint: "#7C3AED",
        },
        "aurora" => Palette {
            base: "#08111F",
            over1: "rgba(56,189,248,0.26)",
            over2: "rgba(168,85,247,0.24)",
            accent: "#38BDF8",
            row_tint: "#38BDF8",
        },
        "gunbatimi" => Palette {
            base: "#1A0D0A",
            over1: "rgba(251,146,60,0.28)",
            over2: "rgba(190,24,93,0.24)",
            accent: "#FB923C",
            row_tint: "#FB923C",
        },
        "neon" => Palette {
            base: "#070A12",
            over1: "rgba(34,211,238,0.28)",
            over2: "rgba(217,70,239,0.22)",
            accent: "#22D3EE",
            row_tint: "#22D3EE",
        },
        "aurora_akisi" => Palette {
            base: "#060A16",
            over1: "rgba(94,234,212,0.20)",
            over2: "rgba(139,92,246,0.24)",
            accent: "#5EEAD4",
            row_tint: "#5EEAD4",
        },
        "alacakaranlik" => Palette {
            base: "#140A12",
            over1: "rgba(251,113,133,0.22)",
            over2: "rgba(168,85,247,0.22)",
            accent: "#FB7185",
            row_tint: "#FB7185",
        },
        "koyu" => Palette {
            base: "#1E1E1E",
            over1: "rgba(255,255,255,0.04)",
            over2: "rgba(0,0,0,0.0)",
            accent: "#3584E4",
            row_tint: "#FFFFFF",
        },
        _ => Palette {
            // Bilinmeyen: güvenli varsayılan = koyu.
            base: "#1E1E1E",
            over1: "rgba(255,255,255,0.04)",
            over2: "rgba(0,0,0,0.0)",
            accent: "#3584E4",
            row_tint: "#FFFFFF",
        },
    }
}

/// #RRGGBB renginin WCAG 2.x göreli parlaklığı.
pub fn relative_luminance(hex: &str) -> f64 {
    let h = hex.trim_start_matches('#');
    if h.len() < 6 || !h[..6].is_ascii() {
        return 0.0;
    }
    let channel = |i: usize| {
        let v = u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4)
}

/// İki renk arasındaki WCAG kontrast oranı (1..21).
pub fn contrast_ratio(a: &str, b: &str) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// `bg` dolgusu üzerinde daha yüksek kontrast veren ön plan rengi
/// (beyaz veya koyu) otomatik seçilir. Açık mavinin üzerine siyah,
/// koyu zemine beyaz gibi; elle sabit değer tutulmaz.
pub fn contrast_fg(bg: &str) -> &'static str {
    const LIGHT: &str = "#FFFFFF";
    const DARK: &str = "#10131A";
    if contrast_ratio(LIGHT, bg) >= contrast_ratio(DARK, bg) {
        LIGHT
    } else {
        DARK
    }
}

/// Animasyonlu tema arka planı için renk ve hareket tanımı.
/// Statik temalarda `None` döner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimatedSpec {
    pub base: &'static str,
    pub blobs: [&'static str; 4],
    pub period_secs: f64,
}

/// Animasyonlu tema kimlikleri: Aurora Akışı, Alacakaranlık.
pub fn animated_spec(theme_id: &str) -> Option<AnimatedSpec> {
    match theme_id {
        "aurora_akisi" => Some(AnimatedSpec {
            base: "#060A16",
            blobs: ["#34D399", "#22D3EE", "#8B5CF6", "#F472B6"],
            period_secs: 20.0,
        }),
        "alacakaranlik" => Some(AnimatedSpec {
            base: "#140A12",
            blobs: ["#FB7185", "#F59E0B", "#A855F7", "#EC4899"],
            period_secs: 24.0,
        }),
        _ => None,
    }
}

pub fn is_animated_theme(theme_id: &str) -> bool {
    animated_spec(theme_id).is_some()
}

/// Koyu zorunluluğu: tüm temalar koyu ailedendir (açık tema kaldırıldı).
pub fn wants_force_dark(_theme_id: &str) -> bool {
    true
}

/// Tema accent rengini Cairo grafikleri için RGB'ye çevirir.
pub fn accent_rgb(theme_id: &str) -> (u8, u8, u8) {
    let hex = palette(theme_id).accent.trim_start_matches('#');
    let parse = |s: &str| u8::from_str_radix(s, 16).unwrap_or(0);
    if hex.len() == 6 {
        (parse(&hex[0..2]), parse(&hex[2..4]), parse(&hex[4..6]))
    } else {
        (0x35, 0x84, 0xE4)
    }
}

/// Kullanıcı hareketi azaltmayı seçtiyse animasyonlar kapalıdır
/// (GTK `gtk-enable-animations` ayarı). Test ortamında varsayılan açık.
pub fn animations_enabled() -> bool {
    let Some(settings) = gtk::Settings::default() else {
        return true;
    };
    settings.property::<bool>("gtk-enable-animations")
}

/// Tema CSS'i. Bilinmeyen id → koyu (güvenli varsayılan).
static KEYBOARD_FOCUS_RING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Klavye odak halkası ayarı (varsayılan kapalı). `apply_theme`
/// çağrılmadan önce ayarlar yüklenince/ kaydedilince güncellenir.
pub fn set_keyboard_focus_ring(enabled: bool) {
    KEYBOARD_FOCUS_RING.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

pub fn theme_css(theme_id: &str) -> String {
    theme_css_inner(
        theme_id,
        KEYBOARD_FOCUS_RING.load(std::sync::atomic::Ordering::Relaxed),
    )
}

fn theme_css_inner(theme_id: &str, focus_enabled: bool) -> String {
    let id = if THEMES.iter().any(|(i, _)| *i == theme_id) {
        theme_id
    } else {
        DEFAULT_THEME
    };
    let p = palette(id);
    let on_accent = contrast_fg(p.accent);
    let mut css = format!(
        "window {{ background-color: {base}; \
         background-image: linear-gradient(135deg, {o1}, {o2}); }}\n\
         @define-color accent_bg_color {a};\n\
         @define-color accent_fg_color {fg};\n\
         @define-color accent_color {a};\n\
         @define-color row_tint {r};\n\
         @define-color headerbar_bg_color {hb};\n\
         @define-color headerbar_fg_color #FFFFFF;\n\
         @define-color surface_bg_color alpha({a}, 0.08);\n\
         @define-color raised_bg_color alpha(#FFFFFF, 0.055);\n\
         @define-color card_border_color alpha(#FFFFFF, 0.14);\n\
         button.flat.suggested-action {{ color: #FFFFFF; }}\n\
         headerbar {{ background-color: {base}; \
         background-image: linear-gradient(135deg, {o1}, {o2}); \
         border: none; box-shadow: none; }}\n\
         headerbar button.flat {{ color: #FFFFFF; }}\n\
         headerbar button.titlebutton {{ background-color: alpha(#FFFFFF, 0.07); \
         border: 1px solid alpha(#FFFFFF, 0.10); border-radius: 999px; \
         box-shadow: 0 2px 8px alpha(black, 0.25); }}\n\
         headerbar button.titlebutton:hover {{ background-color: alpha({a}, 0.35); }}\n\
         .poster-lift {{ border-radius: 12px; \
         border: 1px solid @card_border_color; \
         box-shadow: 0 4px 14px alpha(black, 0.25); }}\n\
         .poster-lift.lifted {{ border-color: alpha({a}, 0.65); \
         box-shadow: 0 10px 26px alpha(black, 0.40); }}\n\
         .card-progress {{ background-color: transparent; }}\n\
         .card-progress trough {{ min-height: 5px; border: none; \
         border-radius: 999px; background-color: transparent; }}\n\
         .card-progress progress {{ min-height: 5px; border: none; \
         border-radius: 999px; background-color: @accent_bg_color; }}\n",
        base = p.base,
        o1 = p.over1,
        o2 = p.over2,
        a = p.accent,
        fg = on_accent,
        r = p.row_tint,
        hb = p.base,
    );
    // Komut paleti ayrı bir toplevel; tema sağlayıcısı sonra eklendiği için
    // genel `window` gradyanını burada (aynı sağlayıcı içinde) ezmek gerekir.
    css.push_str(
        "window.assistant-window { background-color: transparent; background-image: none; }\n",
    );
    if is_animated_theme(id) {
        // Animasyonlu temalarda arka plan katmanı headerbar'ın altından görünür.
        css.push_str(
            "headerbar { background-color: transparent; background-image: none; \
             border: none; box-shadow: none; }\n",
        );
    }
    if focus_enabled {
        css.push_str(
            "button:focus-visible { outline: 2px solid alpha(@accent_color, 0.85); \
             outline-offset: 2px; }\n",
        );
    }
    css
}

/// Tek kalıcı provider ile temayı uygular (birikim yok; ana thread).
/// Koyu temalarda `theme-dark` sınıfı takılır (sabit okunaklı yazılar için).
pub fn apply_theme(window: &adw::ApplicationWindow, theme_id: &str) {
    use std::sync::OnceLock;
    static ADDED: OnceLock<bool> = OnceLock::new();
    thread_local! {
        static PROVIDER: gtk::CssProvider = gtk::CssProvider::new();
    }
    ADDED.get_or_init(|| {
        if let Some(display) = gtk::gdk::Display::default() {
            PROVIDER.with(|p| {
                gtk::style_context_add_provider_for_display(
                    &display,
                    p,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
            });
        }
        true
    });
    PROVIDER.with(|p| p.load_from_data(&theme_css(theme_id)));
    if wants_force_dark(theme_id) {
        window.add_css_class("theme-dark");
    } else {
        window.remove_css_class("theme-dark");
    }
    adw::StyleManager::default().set_color_scheme(if wants_force_dark(theme_id) {
        adw::ColorScheme::ForceDark
    } else {
        adw::ColorScheme::Default
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_themes_produce_contrast_safe_base() {
        assert_eq!(THEMES.len(), 10, "8 sabit + 2 animasyonlu koyu tema");
        for (id, _) in THEMES {
            let css = theme_css(id);
            assert!(!css.is_empty(), "{id}: css boş olamaz");
            assert!(css.contains("background-color: #"), "{id}: baz yok");
            assert!(css.contains("linear-gradient"), "{id}: gradyan yok");
            assert!(
                css.contains("@define-color accent_bg_color"),
                "{id}: vurgu yok"
            );
            assert!(
                css.contains("@define-color row_tint"),
                "{id}: satır boyası yok"
            );
            assert!(
                css.contains("@define-color card_border_color"),
                "{id}: kart kenarlığı yok"
            );
            assert!(css.contains(".poster-lift"), "{id}: poster çerçevesi yok");
            assert!(
                css.contains(".card-progress"),
                "{id}: ilerleme çubuğu kuralı yok"
            );
            assert!(
                css.contains("window.assistant-window"),
                "{id}: komut paleti şeffaflık kuralı yok"
            );
        }
    }

    #[test]
    fn gradient_themes_are_available() {
        for id in ["aurora", "gunbatimi", "neon"] {
            assert!(
                THEMES.iter().any(|(theme, _)| *theme == id),
                "{id}: gradyan tema eksik"
            );
        }
    }

    #[test]
    fn unknown_theme_falls_back_to_dark() {
        assert_eq!(theme_css("uzay"), theme_css("koyu"));
    }

    #[test]
    fn accent_rgb_matches_palette() {
        assert_eq!(accent_rgb("koyu"), (0x35, 0x84, 0xE4));
        assert_eq!(accent_rgb("bordo"), (0xE5, 0x48, 0x4D));
        assert_eq!(accent_rgb("bilinmeyen"), accent_rgb("koyu"));
    }

    #[test]
    fn all_themes_force_dark() {
        for (id, _) in THEMES {
            assert!(wants_force_dark(id), "{id}");
        }
    }

    #[test]
    fn headerbar_follows_theme() {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for (id, _) in THEMES {
            let css = theme_css(id);
            assert!(
                css.contains("@define-color headerbar_bg_color #"),
                "{id}: başlık rengi yok"
            );
            assert!(css.contains("headerbar {"), "{id}: headerbar kuralı yok");
            assert!(
                css.contains("headerbar button.flat"),
                "{id}: başlık buton rengi yok"
            );
            let hb = css
                .lines()
                .find(|l| l.starts_with("@define-color headerbar_bg_color"))
                .unwrap()
                .to_string();
            assert!(
                seen.insert(hb.clone()),
                "iki tema aynı başlık rengini kullanmamalı: {hb}"
            );
        }
    }

    #[test]
    fn koyu_rows_are_neutral() {
        let css = theme_css("koyu");
        assert!(
            css.contains("@define-color row_tint #FFFFFF"),
            "koyu satırlar nötr olmalı"
        );
        assert!(
            !css.contains("98,160,234"),
            "koyu zeminde mavi ışıltı kalmamalı"
        );
    }

    #[test]
    fn accent_contrasts_with_every_base() {
        fn lum(hex: &str) -> f64 {
            let h = hex.trim_start_matches('#');
            let chan = |i: usize| {
                let c = u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * chan(0) + 0.7152 * chan(2) + 0.0722 * chan(4)
        }
        for (id, _) in THEMES {
            let p = palette(id);
            let (la, lb) = (lum(p.accent), lum(p.base));
            let ratio = (la.max(lb) + 0.05) / (la.min(lb) + 0.05);
            assert!(ratio >= 3.0, "{id}: accent/base kontrastı {ratio:.2} < 3.0");
        }
    }

    #[test]
    fn accent_foreground_uses_best_contrast() {
        for (id, _) in THEMES {
            let p = palette(id);
            let fg = contrast_fg(p.accent);
            let ratio = contrast_ratio(fg, p.accent);
            assert!(
                ratio >= 4.5,
                "{id}: accent/ön plan kontrastı {ratio:.2} < 4.5"
            );
            let css = theme_css(id);
            assert!(
                css.contains(&format!("accent_fg_color {fg};")),
                "{id}: hesaplanan ön plan CSS'e girmeli"
            );
            assert!(
                css.contains("button.flat.suggested-action { color: #FFFFFF; }"),
                "{id}: şeffaf suggested-action ikon rengi kuralı yok"
            );
            let base_ratio = contrast_ratio("#FFFFFF", p.base);
            assert!(
                base_ratio >= 4.5,
                "{id}: açık ikon/koyu zemin kontrastı {base_ratio:.2} < 4.5"
            );
        }
    }

    #[test]
    fn contrast_ratio_matches_wcag() {
        assert!((contrast_ratio("#FFFFFF", "#000000") - 21.0).abs() < 0.01);
        assert!((contrast_ratio("#FFFFFF", "#FFFFFF") - 1.0).abs() < 0.01);
        assert_eq!(contrast_fg("#0E1626"), "#FFFFFF");
        assert_eq!(contrast_fg("#62A0EA"), "#10131A");
    }

    #[test]
    fn animated_themes_have_specs_and_readable_base() {
        let animated: Vec<_> = THEMES
            .iter()
            .filter(|(id, _)| is_animated_theme(id))
            .collect();
        assert_eq!(animated.len(), 2, "iki animasyonlu tema olmalı");
        for (id, _) in &animated {
            let spec = animated_spec(id).expect("animasyon spec");
            let p = palette(id);
            assert_eq!(spec.base, p.base, "{id}: spec tabanı paletle aynı olmalı");
            assert!(
                spec.period_secs >= 20.0,
                "{id}: döngü yavaş olmalı ({})",
                spec.period_secs
            );
            for c in spec.blobs {
                assert!(
                    c.starts_with('#') && c.len() == 7,
                    "{id}: geçersiz blob rengi {c}"
                );
            }
            assert!(
                contrast_ratio(p.accent, p.base) >= 4.5,
                "{id}: aksan/taban kontrastı yetersiz"
            );
            let css = theme_css(id);
            assert!(
                !css.contains("border-bottom: 1px solid alpha(#FFFFFF"),
                "{id}: headerbar alt çizgisi olmamalı"
            );
            assert!(
                css.contains("headerbar { background-color: transparent;"),
                "{id}: headerbar şeffaf olmalı"
            );
        }
        for static_id in ["koyu", "lacivert", "aurora", "neon"] {
            assert!(animated_spec(static_id).is_none());
            assert!(!theme_css(static_id).contains("headerbar { background-color: transparent;"));
        }
    }

    #[test]
    fn focus_ring_rule_only_when_enabled() {
        assert!(!theme_css_inner("koyu", false).contains("button:focus-visible"));
        assert!(theme_css_inner("koyu", true).contains("button:focus-visible"));
    }

    #[test]
    fn theme_index_roundtrip() {
        assert_eq!(THEMES.len(), 10);
        assert_eq!(THEMES[0].0, "koyu");
        assert!(THEMES.iter().any(|(i, _)| *i == "mor"));
        assert!(THEMES.iter().any(|(i, _)| *i == "aurora_akisi"));
        assert!(THEMES.iter().any(|(i, _)| *i == "alacakaranlik"));
        assert!(
            !THEMES.iter().any(|(i, _)| *i == "acik"),
            "açık tema kaldırıldı"
        );
    }
}
