//! Android ayarları: masaüstü `Settings` alanlarının tamamı burada,
//! kategori başına ayrı dosyalarda tanımlanır ve JNI üzerinden Kotlin'e
//! şema + normalize edilmiş JSON olarak sunulur.

mod appearance;
mod downloads;
mod playback;

use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Switch,
    Select,
    Slider,
    Number,
    Text,
    Password,
    OptionalText,
    OptionalNumber,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Switch => "switch",
            Kind::Select => "select",
            Kind::Slider => "slider",
            Kind::Number => "number",
            Kind::Text => "text",
            Kind::Password => "password",
            Kind::OptionalText => "optional_text",
            Kind::OptionalNumber => "optional_number",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SettingSpec {
    pub key: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub kind: Kind,
    pub default: Value,
    pub options: &'static [(&'static str, &'static str)],
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub unit: Option<&'static str>,
    pub visible: bool,
}

impl SettingSpec {
    pub fn switch(
        key: &'static str,
        title: &'static str,
        description: &'static str,
        default: bool,
    ) -> Self {
        Self {
            key,
            title,
            description,
            kind: Kind::Switch,
            default: Value::Bool(default),
            options: &[],
            min: None,
            max: None,
            step: None,
            unit: None,
            visible: true,
        }
    }

    pub fn select(
        key: &'static str,
        title: &'static str,
        description: &'static str,
        default: &str,
        options: &'static [(&'static str, &'static str)],
    ) -> Self {
        Self {
            key,
            title,
            description,
            kind: Kind::Select,
            default: Value::String(default.to_string()),
            options,
            min: None,
            max: None,
            step: None,
            unit: None,
            visible: true,
        }
    }

    pub fn slider(
        key: &'static str,
        title: &'static str,
        description: &'static str,
        default: f64,
        min: f64,
        max: f64,
        step: f64,
        unit: Option<&'static str>,
    ) -> Self {
        Self {
            key,
            title,
            description,
            kind: Kind::Slider,
            default: Value::from(default),
            options: &[],
            min: Some(min),
            max: Some(max),
            step: Some(step),
            unit,
            visible: true,
        }
    }

    pub fn number(
        key: &'static str,
        title: &'static str,
        description: &'static str,
        default: Value,
    ) -> Self {
        Self {
            key,
            title,
            description,
            kind: Kind::Number,
            default,
            options: &[],
            min: None,
            max: None,
            step: Some(1.0),
            unit: None,
            visible: true,
        }
    }

    pub fn text(
        key: &'static str,
        title: &'static str,
        description: &'static str,
        default: &str,
        kind: Kind,
    ) -> Self {
        Self {
            key,
            title,
            description,
            kind,
            default: Value::String(default.to_string()),
            options: &[],
            min: None,
            max: None,
            step: None,
            unit: None,
            visible: true,
        }
    }

    pub fn optional_text(
        key: &'static str,
        title: &'static str,
        description: &'static str,
    ) -> Self {
        Self {
            key,
            title,
            description,
            kind: Kind::OptionalText,
            default: Value::Null,
            options: &[],
            min: None,
            max: None,
            step: None,
            unit: None,
            visible: true,
        }
    }

    pub fn optional_number(
        key: &'static str,
        title: &'static str,
        description: &'static str,
    ) -> Self {
        Self {
            key,
            title,
            description,
            kind: Kind::OptionalNumber,
            default: Value::Null,
            options: &[],
            min: None,
            max: None,
            step: Some(1.0),
            unit: None,
            visible: true,
        }
    }

    pub fn hidden(mut self) -> Self {
        self.visible = false;
        self
    }
}

#[derive(Clone, Debug)]
pub struct GroupSpec {
    pub title: &'static str,
    pub settings: Vec<SettingSpec>,
}

impl GroupSpec {
    pub fn new(title: &'static str, settings: Vec<SettingSpec>) -> Self {
        Self { title, settings }
    }
}

/// Tüm masaüstü ayar alanları (görünen + iç kullanım).
pub fn all_groups() -> Vec<GroupSpec> {
    let mut out = Vec::new();
    out.extend(appearance::groups());
    out.extend(playback::groups());
    out.extend(downloads::groups());
    out
}

fn all_specs() -> Vec<SettingSpec> {
    all_groups()
        .into_iter()
        .flat_map(|g| g.settings)
        .collect()
}

pub fn defaults() -> Value {
    let mut map = Map::new();
    for spec in all_specs() {
        map.insert(spec.key.to_string(), spec.default.clone());
    }
    Value::Object(map)
}

fn parse_object(raw: &str) -> Map<String, Value> {
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

fn as_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().replace(',', ".").parse::<f64>().ok(),
        _ => None,
    }
}

fn as_bool(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "açık" | "acik" | "on" => Some(true),
            "false" | "0" | "kapalı" | "kapali" | "off" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn is_integer_spec(spec: &SettingSpec) -> bool {
    spec.kind == Kind::Number
        || spec.kind == Kind::OptionalNumber
        || (spec.kind == Kind::Slider
            && spec.step.is_some_and(|s| s >= 1.0)
            && spec.default.as_f64().is_some_and(|d| d.fract() == 0.0))
}

/// Bir değeri şemaya göre güvenli hale getirir; geçersizse varsayılana döner.
pub fn normalize_value(spec: &SettingSpec, value: &Value) -> Value {
    match spec.kind {
        Kind::Switch => Value::Bool(as_bool(value).unwrap_or_else(|| {
            spec.default.as_bool().unwrap_or(false)
        })),
        Kind::Select => {
            let text = match value {
                Value::String(s) => s.trim().to_string(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            };
            if spec.options.iter().any(|(v, _)| *v == text) {
                Value::String(text)
            } else {
                spec.default.clone()
            }
        }
        Kind::Slider | Kind::Number => {
            let fallback = spec.default.as_f64().unwrap_or(0.0);
            let mut n = as_number(value).unwrap_or(fallback);
            if let Some(min) = spec.min {
                n = n.max(min);
            }
            if let Some(max) = spec.max {
                n = n.min(max);
            }
            if is_integer_spec(spec) {
                Value::from(n.round() as i64)
            } else {
                // Kayan noktalarda taşma gürültüsünü azalt (ui_scale gibi).
                Value::from((n * 1000.0).round() / 1000.0)
            }
        }
        Kind::OptionalNumber => {
            if value.is_null() || value.as_str().is_some_and(|s| s.trim().is_empty()) {
                Value::Null
            } else {
                match as_number(value) {
                    Some(n) => Value::from(n.round() as i64),
                    None => spec.default.clone(),
                }
            }
        }
        Kind::Text | Kind::Password => match value {
            Value::String(s) => Value::String(s.clone()),
            Value::Null => Value::String(String::new()),
            other => Value::String(other.to_string()),
        },
        Kind::OptionalText => match value {
            Value::String(s) => {
                let trimmed = s.trim().to_string();
                if trimmed.is_empty() {
                    Value::Null
                } else {
                    Value::String(trimmed)
                }
            }
            Value::Null => Value::Null,
            other => Value::String(other.to_string()),
        },
    }
}

/// Kayıt edilmiş JSON'u normalize eder; eksik/bozuk alanlar varsayılana döner.
pub fn normalize(raw: &str) -> Value {
    let stored = parse_object(raw);
    let mut out = Map::new();
    for spec in all_specs() {
        let value = stored.get(spec.key).unwrap_or(&spec.default);
        out.insert(spec.key.to_string(), normalize_value(&spec, value));
    }
    Value::Object(out)
}

/// Tek bir ayarı günceller ve normalize edilmiş tam ayar nesnesini döner.
pub fn update(raw: &str, key: &str, value: &Value) -> Result<Value, String> {
    let spec = all_specs()
        .into_iter()
        .find(|s| s.key == key)
        .ok_or_else(|| format!("Bilinmeyen ayar: {key}"))?;
    let normalized = normalize_value(&spec, value);
    let mut current = normalize(raw)
        .as_object()
        .cloned()
        .unwrap_or_default();
    current.insert(key.to_string(), normalized);
    Ok(Value::Object(current))
}

/// Kotlin ayar ekranı için gruplanmış şema.
pub fn schema() -> Value {
    let groups: Vec<Value> = all_groups()
        .into_iter()
        .filter_map(|group| {
            let settings: Vec<Value> = group
                .settings
                .into_iter()
                .filter(|s| s.visible)
                .map(|spec| {
                    let options: Vec<Value> = spec
                        .options
                        .iter()
                        .map(|(value, label)| {
                            serde_json::json!({ "value": value, "label": label })
                        })
                        .collect();
                    serde_json::json!({
                        "key": spec.key,
                        "title": spec.title,
                        "description": spec.description,
                        "kind": spec.kind.as_str(),
                        "default": spec.default,
                        "options": options,
                        "min": spec.min,
                        "max": spec.max,
                        "step": spec.step,
                        "unit": spec.unit,
                    })
                })
                .collect();
            if settings.is_empty() {
                None
            } else {
                Some(serde_json::json!({ "title": group.title, "settings": settings }))
            }
        })
        .collect();
    serde_json::json!({ "groups": groups })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOBILE_KEYS: &[&str] = &[
        "app_theme",
        "theme_palette",
        "text_scale",
        "show_home_hero",
        "show_continue_watching",
        "auto_next",
        "auto_resume",
        "preferred_quality",
        "keep_screen_on",
        "double_tap_seek",
        "brightness_volume_gestures",
        "subtitle_size",
        "wifi_only_downloads",
        "download_quality",
        "download_connections",
    ];

    #[test]
    fn every_mobile_setting_is_present_once() {
        let specs = all_specs();
        let mut keys: Vec<&str> = specs.iter().map(|s| s.key).collect();
        let before = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(before, keys.len(), "ayar anahtarı iki kez tanımlanmamalı");
        for key in MOBILE_KEYS {
            assert!(keys.contains(key), "mobil ayar eksik: {key}");
        }
        let defaults = defaults();
        let map = defaults.as_object().expect("defaults object");
        for key in MOBILE_KEYS {
            assert!(map.contains_key(*key), "varsayılan eksik: {key}");
        }
        assert!(!keys.contains(&"embedded_player"));
        assert!(!keys.contains(&"discord_rpc_socket"));
    }

    #[test]
    fn normalize_repairs_missing_and_bad_values() {
        let raw = r#"{
            "subtitle_size": 999,
            "preferred_quality": "gecersiz",
            "auto_next": "false",
            "app_theme": "light",
            "theme_palette": "mor",
            "wifi_only_downloads": "true"
        }"#;
        let got = normalize(raw);
        assert_eq!(got["subtitle_size"], serde_json::json!(90));
        assert_eq!(got["preferred_quality"], serde_json::json!("best"));
        assert_eq!(got["auto_next"], serde_json::json!(false));
        assert_eq!(got["app_theme"], serde_json::json!("light"));
        assert_eq!(got["theme_palette"], serde_json::json!("mor"));
        assert_eq!(got["wifi_only_downloads"], serde_json::json!(true));
        assert_eq!(got["text_scale"], serde_json::json!("normal"));
        assert_eq!(got["download_connections"], serde_json::json!(4));
    }

    #[test]
    fn update_changes_only_validated_setting() {
        let base = defaults().to_string();
        let updated = update(&base, "preferred_quality", &serde_json::json!("720p"))
            .expect("update");
        assert_eq!(updated["preferred_quality"], serde_json::json!("720p"));
        assert_eq!(updated["auto_next"], serde_json::json!(true));
        let clamped = update(&base, "subtitle_size", &serde_json::json!(200))
            .expect("clamped");
        assert_eq!(clamped["subtitle_size"], serde_json::json!(90));
        let clamped_conn = update(&base, "download_connections", &serde_json::json!(99))
            .expect("clamped conn");
        assert_eq!(clamped_conn["download_connections"], serde_json::json!(16));
        assert!(update(&base, "olmayan_ayar", &serde_json::json!(1)).is_err());
    }

    #[test]
    fn schema_has_mobile_groups() {
        let s = schema();
        let groups = s["groups"].as_array().expect("groups");
        assert_eq!(groups.len(), 3, "Görünüm, Oynatma ve İndirmeler");
        let visible_keys: Vec<String> = groups
            .iter()
            .flat_map(|g| {
                let list: Vec<String> = g["settings"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|x| x["key"].as_str().unwrap_or("").to_string())
                            .collect()
                    })
                    .unwrap_or_else(Vec::new);
                list
            })
            .collect();
        assert_eq!(visible_keys.len(), MOBILE_KEYS.len());
        assert!(visible_keys.contains(&"app_theme".to_string()));
        assert!(visible_keys.contains(&"wifi_only_downloads".to_string()));
    }
}
