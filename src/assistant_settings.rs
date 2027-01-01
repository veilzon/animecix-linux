//! Asistanın yönetebileceği güvenli ayarların tek kaynağı.
//! Sırlar (API anahtarı, çerez, resmi anahtar) ve iç `seen_*` alanları
//! bilinçli olarak dışarıda tutulur.

use crate::api::Settings;
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug)]
pub enum SettingKind {
    Bool,
    Int { min: i64, max: i64 },
    Float { min: f64, max: f64 },
    Choice(&'static [&'static str]),
    Text,
}

#[derive(Clone, Copy, Debug)]
pub struct SettingSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub kind: SettingKind,
}

const EP_SHORTCUTS: &[&str] = &["/", "Ctrl+F", "F3"];
const SEARCH_SHORTCUTS: &[&str] = &["Ctrl+S", "F2", "/"];
const ASSISTANT_SHORTCUTS: &[&str] = &["Ctrl+K", "Ctrl+Shift+K", "F4"];
const THEMES: &[&str] = &[
    "koyu",
    "bordo",
    "orman",
    "lacivert",
    "mor",
    "aurora",
    "gunbatimi",
    "neon",
    "aurora_akisi",
    "alacakaranlik",
];
const UPSCALE: &[&str] = &["off", "sharp", "hafif", "ultra", "hafif_keskin"];
const HWDEC: &[&str] = &["off", "auto"];
const NEWS_FONT: &[&str] = &["small", "normal", "large"];
const COVER_QUALITY: &[&str] = &["yuksek", "orta", "dusuk"];

static SPECS: &[SettingSpec] = &[
    SettingSpec {
        key: "quick_search_enabled",
        label: "Hızlı bölüm arama",
        description: "Bölüm ekranında klavyeyle hızlı bölüm arama çubuğunu açar.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "quick_search_shortcut",
        label: "Hızlı bölüm arama kısayolu",
        description: "Bölüm sayfasında hızlı aramayı başlatan tuş.",
        kind: SettingKind::Choice(EP_SHORTCUTS),
    },
    SettingSpec {
        key: "search_shortcut",
        label: "Ana arama kısayolu",
        description: "Ana ekranda arama çubuğunu açan tuş.",
        kind: SettingKind::Choice(SEARCH_SHORTCUTS),
    },
    SettingSpec {
        key: "assistant_enabled",
        label: "AI asistanı",
        description: "Komut panelini etkinleştirir. Kapatılırsa asistan açılmaz.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "assistant_shortcut",
        label: "Asistan kısayolu",
        description: "Komut panelini açan klavye kısayolu.",
        kind: SettingKind::Choice(ASSISTANT_SHORTCUTS),
    },
    SettingSpec {
        key: "auto_fullscreen",
        label: "Otomatik tam ekran",
        description: "Bölüm oynatılırken oynatıcıyı otomatik tam ekran yapar.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "embedded_player",
        label: "Gömülü oynatıcı",
        description: "Açıksa video uygulama içinde oynar; kapalıysa harici mpv kullanılır.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "embedded_skip_button",
        label: "İntro/Outro atla düğmesi",
        description: "Gömülü oynatıcıda sağ alttaki atla düğmesini gösterir.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "embedded_song_card",
        label: "Şarkı kartı",
        description: "Gömülü oynatıcıda sol alttaki açılış/kapanış şarkı kartını gösterir.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "embedded_music_hint",
        label: "Şarkıda Shift+M ipucu",
        description: "Gömülü oynatıcıdaki şarkı kartında tarayıcı ipucunu gösterir.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "show_intro_hint",
        label: "İntro/Outro bildirimleri",
        description: "Harici mpv'de intro/outro başlayınca bilgi gösterir.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "show_music_hint",
        label: "Şarkıda Shift+M ipucu (harici mpv)",
        description: "Harici mpv'nin şarkı satırında tarayıcı ipucunu gösterir.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "auto_update",
        label: "Otomatik güncelleme",
        description: "Başlatmada yeni sürümü denetler ve güncelleme önerir.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "notify_uptodate",
        label: "Güncel sürüm bildirimi",
        description: "Başlatmada güncel sürümdeyken bilgilendirme gösterir.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "upscale",
        label: "Görüntü iyileştirme",
        description: "Yükseltme kipi: off, sharp, hafif, ultra, hafif_keskin.",
        kind: SettingKind::Choice(UPSCALE),
    },
    SettingSpec {
        key: "hwdec",
        label: "Donanım hızlandırma",
        description: "Video çözme: off (yazılım) veya auto (donanım).",
        kind: SettingKind::Choice(HWDEC),
    },
    SettingSpec {
        key: "light_mode",
        label: "Hafif mod (düşük RAM)",
        description: "Arayüzü CPU ile çizer; yeniden başlatmada geçerli olur.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "source_patience_secs",
        label: "Kaynak açılış sabrı (saniye)",
        description: "Ölü kaynakta beklenen süre; 20-120 saniye.",
        kind: SettingKind::Int { min: 20, max: 120 },
    },
    SettingSpec {
        key: "max_parallel_downloads",
        label: "Aynı anda indirilen bölüm",
        description: "Eşzamanlı indirme sayısı; 1-32.",
        kind: SettingKind::Int { min: 1, max: 32 },
    },
    SettingSpec {
        key: "mpv_cache_forward_mb",
        label: "İleri önbellek (MB)",
        description: "Oynatıcı ileri tamponu; 16-512 MB.",
        kind: SettingKind::Int { min: 16, max: 512 },
    },
    SettingSpec {
        key: "mpv_cache_back_mb",
        label: "Geri önbellek (MB)",
        description: "Oynatıcı geri sarma tamponu; 4-128 MB.",
        kind: SettingKind::Int { min: 4, max: 128 },
    },
    SettingSpec {
        key: "default_fansub_name",
        label: "Hatırlanan çeviri adı",
        description: "Varsayılan fansub/çeviri adı; boş bırakılabilir.",
        kind: SettingKind::Text,
    },
    SettingSpec {
        key: "default_fansub_template",
        label: "Hatırlanan çeviri kimliği",
        description: "Varsayılan fansub şablon kimliği (sayı) veya boş (null).",
        kind: SettingKind::Text,
    },
    SettingSpec {
        key: "fansub_ask_each_time",
        label: "Her seferinde çeviri sor",
        description: "Bölüm açılırken kaynak/çeviri seçimini her seferinde sorar.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "ui_scale",
        label: "Arayüz ölçeği",
        description: "100-125 arası yüzde; 1.0-1.25 aralığına kelepçelenir.",
        kind: SettingKind::Float {
            min: 1.0,
            max: 1.25,
        },
    },
    SettingSpec {
        key: "news_font_size",
        label: "Haber yazı boyutu",
        description: "Haber ekranı yazı boyu: small, normal, large.",
        kind: SettingKind::Choice(NEWS_FONT),
    },
    SettingSpec {
        key: "show_home_hero",
        label: "Ana sayfa vitrini",
        description: "Ana sayfadaki büyük öne çıkan alanı gösterir.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "watch_party_name",
        label: "Birlikte İzle adı",
        description: "Birlikte İzle odalarında görünen ad; boşsa 'Ben' kullanılır.",
        kind: SettingKind::Text,
    },
    SettingSpec {
        key: "theme",
        label: "Tema",
        description: "Tema kimliği: koyu, bordo, orman, lacivert, mor, aurora, gunbatimi, neon, aurora_akisi, alacakaranlik.",
        kind: SettingKind::Choice(THEMES),
    },
    SettingSpec {
        key: "theme_animation",
        label: "Animasyonlu tema",
        description: "Animasyonlu temalarda arka plan hareket etsin.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "cover_quality",
        label: "Kapak kalitesi",
        description: "Kapak çözünürlüğü: yuksek, orta, dusuk.",
        kind: SettingKind::Choice(COVER_QUALITY),
    },
    SettingSpec {
        key: "play_ask_quality",
        label: "Oynatma öncesi kalite sor",
        description: "Bölüm açmadan önce kalite sorulsun.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "keyboard_focus_ring",
        label: "Klavye odak halkası",
        description: "Klavye odağında görünür odak halkasını gösterir.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "veilzonsubs_vvc",
        label: "VeilzonSubs VVC",
        description: "VeilzonSubs bölümlerini VVC dosyalarıyla oynatmayı dener.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "auto_next",
        label: "Otomatik sonraki bölüm",
        description: "Bölüm bitince sıradaki bölüme otomatik geçer.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "auto_skip_outro",
        label: "Otomatik outro atlama",
        description: "Otomatik geçiş açıkken outro penceresini atlar.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "download_dir",
        label: "İndirme klasörü",
        description: "İndirmelerin kaydedileceği klasör yolu; boş bırakılırsa varsayılan kullanılır.",
        kind: SettingKind::Text,
    },
    SettingSpec {
        key: "discord_rpc_enabled",
        label: "Discord Rich Presence",
        description: "Discord'da ne izlediğini gösterir.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "discord_rpc_socket",
        label: "Discord RPC soketi",
        description: "Elle soket yolu; boşsa otomatik bulunur.",
        kind: SettingKind::Text,
    },
    SettingSpec {
        key: "calendar_watch",
        label: "Yeni bölüm bildirimi",
        description: "Takip edilen yapımların yeni bölümlerini denetler.",
        kind: SettingKind::Bool,
    },
    SettingSpec {
        key: "calendar_watch_interval",
        label: "Takip kontrol aralığı (dakika)",
        description: "15, 30 veya 60 dakika.",
        kind: SettingKind::Int { min: 15, max: 60 },
    },
    SettingSpec {
        key: "calendar_watch_autostart",
        label: "Uygulama kapalıyken bildir",
        description: "Hafif arka plan takipçisini oturum açılışında başlatır.",
        kind: SettingKind::Bool,
    },
];

pub fn keys() -> Vec<&'static str> {
    SPECS.iter().map(|s| s.key).collect()
}

pub fn spec_for(key: &str) -> Option<&'static SettingSpec> {
    SPECS.iter().find(|s| s.key == key)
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

fn parse_bool_checked(v: &Value) -> Option<bool> {
    if let Some(b) = v.as_bool() {
        return Some(b);
    }
    if let Some(n) = v.as_i64() {
        return Some(n != 0);
    }
    let s = v.as_str()?;
    match fold(s.trim()).as_str() {
        "true" | "1" | "evet" | "ac" | "on" | "var" | "aktif" | "acik" => Some(true),
        "false" | "0" | "hayir" | "kapat" | "kapali" | "off" | "yok" | "pasif" => Some(false),
        _ => None,
    }
}

fn parse_i64(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| {
        v.as_f64()
            .filter(|f| f.is_finite())
            .map(|f| f.round() as i64)
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
    })
}

fn parse_f64(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| {
        v.as_i64().map(|n| n as f64).or_else(|| {
            v.as_str().and_then(|s| {
                s.trim()
                    .trim_end_matches('%')
                    .replace(',', ".")
                    .parse::<f64>()
                    .ok()
            })
        })
    })
}

fn match_choice(choices: &'static [&'static str], v: &Value) -> Option<&'static str> {
    let s = match v {
        Value::String(s) => s.trim().to_string(),
        other => other.to_string(),
    };
    let sf = fold(&s);
    for c in choices {
        if s == *c || sf == fold(c) {
            // Statik seçenek listesindeki referansı döndür.
            return Some(*c);
        }
    }
    None
}

fn map_theme(v: &Value) -> Option<&'static str> {
    let s = v.as_str()?;
    let f = fold(s.trim());
    let id = match f.as_str() {
        "dark" | "koyu" => "koyu",
        "bordo" | "burgundy" | "maroon" => "bordo",
        "orman" | "forest" | "yesil" => "orman",
        "lacivert" | "navy" | "mavi" => "lacivert",
        "mor" | "purple" => "mor",
        "aurora" => "aurora",
        "gunbatimi" | "gun batimi" | "sunset" => "gunbatimi",
        "neon" => "neon",
        "aurora akisi" | "aurora_akisi" | "auroraakisi" => "aurora_akisi",
        "alacakaranlik" | "twilight" => "alacakaranlik",
        _ => return None,
    };
    THEMES.iter().copied().find(|t| *t == id)
}

fn map_upscale(v: &Value) -> Option<&'static str> {
    let raw = v.as_str().map(fold).unwrap_or_default();
    let id = match raw.trim() {
        "off" | "kapali" | "yok" | "none" => "off",
        "hafif" | "light" | "soft" | "yumusak" => "hafif",
        "sharp" | "keskin" | "keskinlestir" | "keskinlestirme" => "sharp",
        "ultra" => "ultra",
        "hafif_keskin" | "hafif keskin" | "hafif+keskinlestirme" | "hafif keskinlestirme" => {
            "hafif_keskin"
        }
        _ => return None,
    };
    UPSCALE.iter().copied().find(|x| *x == id)
}

fn map_hwdec(v: &Value) -> Option<&'static str> {
    let raw = v.as_str().map(fold).unwrap_or_default();
    match raw.trim() {
        "off" | "kapali" | "yok" | "none" | "yazilim" => Some("off"),
        "auto" | "otomatik" | "donanim" => Some("auto"),
        _ => None,
    }
}

fn map_news_font(v: &Value) -> Option<&'static str> {
    let raw = v.as_str().map(fold).unwrap_or_default();
    match raw.trim() {
        "small" | "kucuk" => Some("small"),
        "normal" | "orta" => Some("normal"),
        "large" | "buyuk" => Some("large"),
        _ => None,
    }
}

fn map_cover_quality(v: &Value) -> Option<&'static str> {
    let raw = v.as_str().map(fold).unwrap_or_default();
    match raw.trim() {
        "yuksek" | "high" => Some("yuksek"),
        "orta" | "medium" | "normal" => Some("orta"),
        "dusuk" | "low" => Some("dusuk"),
        _ => None,
    }
}

fn parse_optional_i64(v: &Value) -> Result<Option<i64>, String> {
    if v.is_null() {
        return Ok(None);
    }
    if let Some(s) = v.as_str() {
        let t = s.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("null") {
            return Ok(None);
        }
    }
    parse_i64(v)
        .filter(|n| *n >= 0)
        .map(Some)
        .ok_or_else(|| "Geçersiz sayısal değer".to_string())
}

pub fn apply_value(s: &mut Settings, key: &str, value: &Value) -> Result<(), String> {
    let spec = spec_for(key)
        .ok_or_else(|| "Bu ayar bilinmiyor veya asistan tarafından yönetilemez".to_string())?;
    match key {
        "theme" => {
            let id = map_theme(value).ok_or_else(|| "Geçersiz tema".to_string())?;
            s.theme = id.to_string();
            return Ok(());
        }
        "upscale" => {
            let id =
                map_upscale(value).ok_or_else(|| "Geçersiz görüntü iyileştirme".to_string())?;
            s.upscale = id.to_string();
            return Ok(());
        }
        "hwdec" => {
            let id = map_hwdec(value).ok_or_else(|| "Geçersiz donanım hızlandırma".to_string())?;
            s.hwdec = id.to_string();
            return Ok(());
        }
        "news_font_size" => {
            let id =
                map_news_font(value).ok_or_else(|| "Geçersiz haber yazı boyutu".to_string())?;
            s.news_font_size = id.to_string();
            return Ok(());
        }
        "cover_quality" => {
            let id =
                map_cover_quality(value).ok_or_else(|| "Geçersiz kapak kalitesi".to_string())?;
            s.cover_quality = id.to_string();
            return Ok(());
        }
        "default_fansub_template" => {
            s.default_fansub_template = parse_optional_i64(value)?;
            return Ok(());
        }
        "download_dir" => {
            let text = value
                .as_str()
                .ok_or_else(|| "İndirme klasörü metin olmalı".to_string())?
                .trim()
                .to_string();
            s.download_dir = if text.is_empty() { None } else { Some(text) };
            return Ok(());
        }
        "discord_rpc_socket" => {
            let text = value
                .as_str()
                .ok_or_else(|| "Soket yolu metin olmalı".to_string())?
                .trim()
                .to_string();
            s.discord_rpc_socket = if text.is_empty() { None } else { Some(text) };
            return Ok(());
        }
        "watch_party_name" => {
            let text = value
                .as_str()
                .ok_or_else(|| "Ad metin olmalı".to_string())?
                .trim();
            s.watch_party_name = text.chars().take(60).collect();
            return Ok(());
        }
        "default_fansub_name" => {
            let text = value
                .as_str()
                .ok_or_else(|| "Çeviri adı metin olmalı".to_string())?
                .trim();
            s.default_fansub_name = text.chars().take(80).collect();
            return Ok(());
        }
        "quick_search_shortcut" | "search_shortcut" | "assistant_shortcut" => {
            let choices = match spec.kind {
                SettingKind::Choice(c) => c,
                _ => return Err("Geçersiz ayar türü".to_string()),
            };
            let chosen = match_choice(choices, value)
                .ok_or_else(|| format!("Geçersiz kısayol: {}", choices.join(", ")))?;
            match key {
                "quick_search_shortcut" => s.quick_search_shortcut = chosen.to_string(),
                "search_shortcut" => s.search_shortcut = chosen.to_string(),
                _ => s.assistant_shortcut = chosen.to_string(),
            }
            return Ok(());
        }
        _ => {}
    }
    match spec.kind {
        SettingKind::Bool => {
            let b =
                parse_bool_checked(value).ok_or_else(|| "Geçersiz mantıksal değer".to_string())?;
            match key {
                "quick_search_enabled" => s.quick_search_enabled = b,
                "assistant_enabled" => s.assistant_enabled = b,
                "auto_fullscreen" => s.auto_fullscreen = b,
                "embedded_player" => s.embedded_player = b,
                "embedded_skip_button" => s.embedded_skip_button = b,
                "embedded_song_card" => s.embedded_song_card = b,
                "embedded_music_hint" => s.embedded_music_hint = b,
                "show_intro_hint" => s.show_intro_hint = b,
                "show_music_hint" => s.show_music_hint = b,
                "auto_update" => s.auto_update = b,
                "notify_uptodate" => s.notify_uptodate = b,
                "light_mode" => s.light_mode = b,
                "fansub_ask_each_time" => s.fansub_ask_each_time = b,
                "show_home_hero" => s.show_home_hero = b,
                "theme_animation" => s.theme_animation = b,
                "play_ask_quality" => s.play_ask_quality = b,
                "keyboard_focus_ring" => s.keyboard_focus_ring = b,
                "veilzonsubs_vvc" => s.veilzonsubs_vvc = b,
                "auto_next" => s.auto_next = b,
                "auto_skip_outro" => s.auto_skip_outro = b,
                "discord_rpc_enabled" => s.discord_rpc_enabled = b,
                "calendar_watch" => s.calendar_watch = b,
                "calendar_watch_autostart" => s.calendar_watch_autostart = b,
                _ => return Err("Bu ayar desteklenmiyor".to_string()),
            }
        }
        SettingKind::Int { min, max } => {
            let n = parse_i64(value).ok_or_else(|| "Geçersiz sayısal değer".to_string())?;
            if key == "calendar_watch_interval" && !matches!(n, 15 | 30 | 60) {
                return Err("Kontrol aralığı 15, 30 veya 60 dakika olmalı".to_string());
            }
            let n = n.clamp(min, max);
            match key {
                "source_patience_secs" => s.source_patience_secs = n.max(0) as u64,
                "max_parallel_downloads" => s.max_parallel_downloads = n.max(0) as u64,
                "mpv_cache_forward_mb" => s.mpv_cache_forward_mb = n.max(0) as u64,
                "mpv_cache_back_mb" => s.mpv_cache_back_mb = n.max(0) as u64,
                "calendar_watch_interval" => s.calendar_watch_interval = n.max(0) as u64,
                _ => return Err("Bu ayar desteklenmiyor".to_string()),
            }
        }
        SettingKind::Float { min, max } => {
            let mut n = parse_f64(value).ok_or_else(|| "Geçersiz sayısal değer".to_string())?;
            if n > 2.0 {
                n /= 100.0;
            }
            match key {
                "ui_scale" => s.ui_scale = (n as f32).clamp(min as f32, max as f32),
                _ => return Err("Bu ayar desteklenmiyor".to_string()),
            }
        }
        SettingKind::Choice(choices) => {
            let chosen = match_choice(choices, value)
                .ok_or_else(|| format!("Geçersiz değer: {}", choices.join(", ")))?;
            match key {
                "quick_search_shortcut" => s.quick_search_shortcut = chosen.to_string(),
                "search_shortcut" => s.search_shortcut = chosen.to_string(),
                "assistant_shortcut" => s.assistant_shortcut = chosen.to_string(),
                "news_font_size" => s.news_font_size = chosen.to_string(),
                "cover_quality" => s.cover_quality = chosen.to_string(),
                "upscale" => s.upscale = chosen.to_string(),
                "hwdec" => s.hwdec = chosen.to_string(),
                "theme" => s.theme = chosen.to_string(),
                _ => return Err("Bu ayar desteklenmiyor".to_string()),
            }
        }
        SettingKind::Text => {
            return Err("Bu ayar desteklenmiyor".to_string());
        }
    }
    Ok(())
}

pub fn describe_settings(settings: &Settings, query: Option<&str>) -> Value {
    let all = serde_json::to_value(settings).unwrap_or_else(|_| json!({}));
    let q = query.map(fold).unwrap_or_default();
    let tokens: Vec<&str> = q.split_whitespace().collect();
    let mut items = Vec::new();
    for spec in SPECS {
        let hay = fold(&format!("{} {} {}", spec.key, spec.label, spec.description));
        if !tokens.is_empty() && !tokens.iter().all(|t| hay.contains(t)) {
            continue;
        }
        let mut item = json!({
            "key": spec.key,
            "label": spec.label,
            "description": spec.description,
            "value": all.get(spec.key).cloned().unwrap_or(Value::Null),
        });
        match spec.kind {
            SettingKind::Bool => item["kind"] = json!("bool"),
            SettingKind::Int { min, max } => {
                item["kind"] = json!("int");
                item["min"] = json!(min);
                item["max"] = json!(max);
            }
            SettingKind::Float { min, max } => {
                item["kind"] = json!("float");
                item["min"] = json!(min);
                item["max"] = json!(max);
            }
            SettingKind::Choice(choices) => {
                item["kind"] = json!("choice");
                item["choices"] = json!(choices);
            }
            SettingKind::Text => item["kind"] = json!("text"),
        }
        items.push(item);
    }
    json!({
        "count": items.len(),
        "settings": items
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Settings;

    fn defaults() -> Settings {
        Settings::default()
    }

    #[test]
    fn all_safe_settings_have_specs_and_secrets_are_not_listed() {
        let keys = keys();
        assert!(keys.contains(&"theme"));
        assert!(keys.contains(&"ui_scale"));
        assert!(keys.contains(&"calendar_watch_autostart"));
        assert!(keys.contains(&"discord_rpc_socket"));
        assert!(keys.contains(&"download_dir"));
        assert!(!keys.contains(&"assistant_api_key"));
        assert!(!keys.contains(&"cf_clearance"));
        assert!(!keys.contains(&"official_skip_secret"));
        assert!(!keys.contains(&"seen_changelog"));
        assert!(keys.len() >= 38);
    }

    #[test]
    fn bool_and_number_settings_validate_and_clamp() {
        let mut s = defaults();
        apply_value(&mut s, "auto_next", &json!(true)).unwrap();
        assert!(s.auto_next);
        apply_value(&mut s, "auto_next", &json!("kapat")).unwrap();
        assert!(!s.auto_next);
        apply_value(&mut s, "auto_next", &json!("evet")).unwrap();
        assert!(s.auto_next);

        apply_value(&mut s, "max_parallel_downloads", &json!(999)).unwrap();
        assert_eq!(s.max_parallel_downloads, 32);
        apply_value(&mut s, "max_parallel_downloads", &json!("8")).unwrap();
        assert_eq!(s.max_parallel_downloads, 8);

        apply_value(&mut s, "ui_scale", &json!(110)).unwrap();
        assert!((s.ui_scale - 1.10).abs() < 0.001);
        apply_value(&mut s, "ui_scale", &json!("130%")).unwrap();
        assert!((s.ui_scale - 1.25).abs() < 0.001);

        assert!(apply_value(&mut s, "calendar_watch_interval", &json!(45)).is_err());
        apply_value(&mut s, "calendar_watch_interval", &json!(30)).unwrap();
        assert_eq!(s.calendar_watch_interval, 30);
    }

    #[test]
    fn choices_accept_turkish_aliases() {
        let mut s = defaults();
        apply_value(&mut s, "theme", &json!("Gün Batımı")).unwrap();
        assert_eq!(s.theme, "gunbatimi");
        apply_value(&mut s, "upscale", &json!("Keskinleştir")).unwrap();
        assert_eq!(s.upscale, "sharp");
        apply_value(&mut s, "hwdec", &json!("otomatik")).unwrap();
        assert_eq!(s.hwdec, "auto");
        apply_value(&mut s, "news_font_size", &json!("büyük")).unwrap();
        assert_eq!(s.news_font_size, "large");
        apply_value(&mut s, "cover_quality", &json!("düşük")).unwrap();
        assert_eq!(s.cover_quality, "dusuk");
        apply_value(&mut s, "quick_search_shortcut", &json!("ctrl+f")).unwrap();
        assert_eq!(s.quick_search_shortcut, "Ctrl+F");
        assert!(apply_value(&mut s, "theme", &json!("bilinmeyen")).is_err());
    }

    #[test]
    fn text_and_optional_fields_validate() {
        let mut s = defaults();
        apply_value(&mut s, "download_dir", &json!("/tmp/anime")).unwrap();
        assert_eq!(s.download_dir.as_deref(), Some("/tmp/anime"));
        apply_value(&mut s, "download_dir", &json!("  ")).unwrap();
        assert!(s.download_dir.is_none());
        apply_value(
            &mut s,
            "discord_rpc_socket",
            &json!("/run/user/1000/discord-ipc-0"),
        )
        .unwrap();
        assert_eq!(
            s.discord_rpc_socket.as_deref(),
            Some("/run/user/1000/discord-ipc-0")
        );
        apply_value(&mut s, "default_fansub_template", &json!(42)).unwrap();
        assert_eq!(s.default_fansub_template, Some(42));
        apply_value(&mut s, "default_fansub_template", &Value::Null).unwrap();
        assert_eq!(s.default_fansub_template, None);
        apply_value(&mut s, "watch_party_name", &json!("  Ali  ")).unwrap();
        assert_eq!(s.watch_party_name, "Ali");
        assert!(apply_value(&mut s, "download_dir", &json!(123)).is_err());
        assert!(apply_value(&mut s, "assistant_api_key", &json!("x")).is_err());
        assert!(apply_value(&mut s, "cf_clearance", &json!("x")).is_err());
    }

    #[test]
    fn describe_settings_filters_and_returns_current_value() {
        let mut s = defaults();
        s.theme = "neon".into();
        s.max_parallel_downloads = 6;
        let v = describe_settings(&s, Some("tema"));
        let arr = v["settings"].as_array().unwrap();
        assert!(arr
            .iter()
            .any(|x| x["key"] == "theme" && x["value"] == "neon"));
        assert!(arr.iter().all(|x| x["key"] != "assistant_api_key"));
        let v = describe_settings(&s, Some("indirme"));
        let arr = v["settings"].as_array().unwrap();
        assert!(arr.iter().any(|x| x["key"] == "download_dir"));
        assert!(arr.iter().any(|x| x["key"] == "max_parallel_downloads"));
        let all = describe_settings(&s, None);
        assert_eq!(all["count"].as_u64().unwrap() as usize, keys().len());
        let item = all["settings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["key"] == "ui_scale")
            .unwrap();
        assert_eq!(item["kind"], "float");
        assert_eq!(item["min"], 1.0);
    }
}
