//! Asistanın kullanıcı isteğiyle kaydettiği özel görev tarifleri (skill).
//! Rastgele kod çalıştırmaz; yalnızca izinli araçlardan oluşan adımları saklar.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_STEPS: usize = 8;
pub const MAX_SKILLS: usize = 60;

const BANNED_SKILL_TOOLS: &[&str] = &[
    "save_skill",
    "list_skills",
    "delete_skill",
    "run_action",
    "find_action",
    "clarify",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillParam {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub default: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillStep {
    pub tool: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub parameters: Vec<SkillParam>,
    pub steps: Vec<SkillStep>,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct SkillFile {
    #[serde(default)]
    skills: Vec<Skill>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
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

fn slugify(name: &str) -> String {
    let folded = fold(name);
    let mut out = String::new();
    let mut last_us = false;
    for c in folded.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            last_us = false;
        } else if !last_us && !out.is_empty() {
            out.push('_');
            last_us = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out.truncate(40);
    if out.is_empty() {
        format!("skill_{}", now_secs())
    } else {
        out
    }
}

pub fn default_path() -> PathBuf {
    let mut p = crate::api::Client::settings_path();
    p.set_file_name("assistant_skills.json");
    p
}

fn load_from(path: &Path) -> Vec<Skill> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<SkillFile>(&s).ok())
        .map(|f| f.skills)
        .unwrap_or_default()
}

fn store_to(path: &Path, skills: &[Skill]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Yetenek klasörü oluşturulamadı: {e}"))?;
    }
    let file = SkillFile {
        skills: skills.to_vec(),
    };
    crate::follow_store::write_json_atomic(path, &file)
        .map_err(|e| format!("Yetenekler kaydedilemedi: {e}"))
}

pub fn load_skills() -> Vec<Skill> {
    load_from(&default_path())
}

fn placeholders_in(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        let name = after[..end].trim();
        if !name.is_empty() {
            out.push(name.to_string());
        }
        rest = &after[end + 2..];
    }
    out
}

fn collect_placeholders(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.extend(placeholders_in(s)),
        Value::Array(a) => {
            for x in a {
                collect_placeholders(x, out);
            }
        }
        Value::Object(m) => {
            for x in m.values() {
                collect_placeholders(x, out);
            }
        }
        _ => {}
    }
}

fn valid_param_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 24
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && s.chars()
            .next()
            .map(|c| c.is_ascii_lowercase())
            .unwrap_or(false)
}

pub fn validate_skill(skill: &Skill) -> Result<(), String> {
    let name = skill.name.trim();
    if name.is_empty() {
        return Err("Yetenek adı gerekli".to_string());
    }
    if name.chars().count() > 60 {
        return Err("Yetenek adı en fazla 60 karakter olabilir".to_string());
    }
    if skill.description.chars().count() > 240 {
        return Err("Açıklama en fazla 240 karakter olabilir".to_string());
    }
    if skill.triggers.len() > 5 {
        return Err("En fazla 5 tetikleyici ifade eklenebilir".to_string());
    }
    for t in &skill.triggers {
        if t.trim().is_empty() || t.chars().count() > 40 {
            return Err("Tetikleyici ifade 1-40 karakter olmalı".to_string());
        }
    }
    if skill.steps.is_empty() {
        return Err("Yetenek en az bir adım içermeli".to_string());
    }
    if skill.steps.len() > MAX_STEPS {
        return Err(format!("Yetenek en fazla {MAX_STEPS} adım içerebilir"));
    }
    if skill.parameters.len() > 6 {
        return Err("En fazla 6 parametre tanımlanabilir".to_string());
    }
    let mut param_names: Vec<&str> = Vec::new();
    for p in &skill.parameters {
        if !valid_param_name(&p.name) {
            return Err(format!(
                "Geçersiz parametre adı '{}'; küçük harf, sayı ve _ kullanın",
                p.name
            ));
        }
        if param_names.contains(&p.name.as_str()) {
            return Err(format!("Parametre adı tekrar ediyor: {}", p.name));
        }
        param_names.push(&p.name);
        if p.description.chars().count() > 120 {
            return Err("Parametre açıklaması en fazla 120 karakter olabilir".to_string());
        }
    }
    let mut used_placeholders: Vec<String> = Vec::new();
    for (i, step) in skill.steps.iter().enumerate() {
        if !crate::assistant::ALLOWED_TOOLS.contains(&step.tool.as_str()) {
            return Err(format!(
                "Adım {}: '{}' izinli bir araç değil",
                i + 1,
                step.tool
            ));
        }
        if BANNED_SKILL_TOOLS.contains(&step.tool.as_str()) {
            return Err(format!(
                "Adım {}: '{}' yetenek içinde kullanılamaz",
                i + 1,
                step.tool
            ));
        }
        if !step.arguments.is_object() {
            return Err(format!("Adım {}: argümanlar nesne olmalı", i + 1));
        }
        collect_placeholders(&step.arguments, &mut used_placeholders);
    }
    for ph in &used_placeholders {
        if !param_names.contains(&ph.as_str()) {
            return Err(format!(
                "Adımlarda tanımsız parametre kullanılıyor: {{{{{ph}}}}}"
            ));
        }
    }
    Ok(())
}

fn parse_skill_args(args: &Value) -> Result<Skill, String> {
    let name = args
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Yetenek adı gerekli".to_string())?
        .to_string();
    let description = args
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let triggers = match args.get("triggers") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>(),
        Some(Value::String(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        _ => Vec::new(),
    };
    let mut parameters = Vec::new();
    if let Some(arr) = args.get("parameters").and_then(Value::as_array) {
        for p in arr {
            let Some(pname) = p.get("name").and_then(Value::as_str) else {
                continue;
            };
            let default = p.get("default").and_then(|v| match v {
                Value::Null => None,
                Value::String(s) => Some(s.clone()),
                other => Some(other.to_string()),
            });
            parameters.push(SkillParam {
                name: pname.trim().to_string(),
                description: p
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                required: p
                    .get("required")
                    .map(|v| {
                        v.as_bool().unwrap_or_else(|| {
                            matches!(
                                fold(&v.to_string()).as_str(),
                                "true" | "evet" | "1" | "aç" | "ac"
                            )
                        })
                    })
                    .unwrap_or(false),
                default,
            });
        }
    }
    let steps_arr = args
        .get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| "Adımlar (steps) listesi gerekli".to_string())?;
    let mut steps = Vec::new();
    for s in steps_arr {
        let tool = s
            .get("tool")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Her adımda tool adı gerekli".to_string())?
            .to_string();
        let arguments = s.get("arguments").cloned().unwrap_or_else(|| json!({}));
        steps.push(SkillStep { tool, arguments });
    }
    let now = now_secs();
    let skill = Skill {
        id: String::new(),
        name,
        description,
        triggers,
        parameters,
        steps,
        created_at: now,
        updated_at: now,
    };
    validate_skill(&skill)?;
    Ok(skill)
}

fn save_skill_to(path: &Path, args: &Value) -> Result<Skill, String> {
    let mut skill = parse_skill_args(args)?;
    let mut skills = load_from(path);
    let folded_name = fold(skill.name.trim());
    let existing_pos = skills
        .iter()
        .position(|s| fold(s.name.trim()) == folded_name || s.id == skill.id);
    if let Some(pos) = existing_pos {
        skill.id = skills[pos].id.clone();
        skill.created_at = skills[pos].created_at;
        skills[pos] = skill.clone();
    } else {
        let mut base = slugify(&skill.name);
        let mut candidate = base.clone();
        let mut n = 2;
        while skills.iter().any(|s| s.id == candidate) {
            candidate = format!("{base}_{n}");
            n += 1;
        }
        base = candidate;
        skill.id = base;
        if skills.len() >= MAX_SKILLS {
            return Err(format!("En fazla {MAX_SKILLS} yetenek kaydedilebilir"));
        }
        skills.push(skill.clone());
    }
    store_to(path, &skills)?;
    Ok(skill)
}

fn delete_skill_from(path: &Path, key: &str) -> Result<Skill, String> {
    let q = key.trim();
    if q.is_empty() {
        return Err("Silinecek yetenek adı gerekli".to_string());
    }
    let qf = fold(q);
    let mut skills = load_from(path);
    let pos = skills
        .iter()
        .position(|s| s.id == q || fold(&s.name) == qf || fold(&s.id) == qf)
        .or_else(|| {
            skills
                .iter()
                .position(|s| s.triggers.iter().any(|t| fold(t) == qf))
        });
    let Some(pos) = pos else {
        return Err("Yetenek bulunamadı".to_string());
    };
    let removed = skills.remove(pos);
    store_to(path, &skills)?;
    Ok(removed)
}

pub fn save_skill(args: &Value) -> Result<Skill, String> {
    save_skill_to(&default_path(), args)
}

pub fn delete_skill(key: &str) -> Result<Skill, String> {
    delete_skill_from(&default_path(), key)
}

pub fn skills_snapshot() -> Value {
    let skills = load_skills();
    let items: Vec<Value> = skills
        .iter()
        .map(|s| {
            json!({
                "id": s.id,
                "name": s.name,
                "description": s.description,
                "triggers": s.triggers,
                "parameters": s.parameters.iter().map(|p| json!({
                    "name": p.name,
                    "description": p.description,
                    "required": p.required,
                    "default": p.default,
                })).collect::<Vec<_>>(),
                "steps": s.steps.iter().map(|st| json!({
                    "tool": st.tool,
                    "arguments": st.arguments,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({"count": items.len(), "skills": items})
}

fn score_skill(s: &Skill, tokens: &[String]) -> usize {
    if tokens.is_empty() {
        return 1;
    }
    let hay = fold(&format!(
        "{} {} {} {} {}",
        s.id,
        s.name,
        s.description,
        s.triggers.join(" "),
        s.steps
            .iter()
            .map(|x| x.tool.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    ));
    let mut score = 0usize;
    for t in tokens {
        if hay.contains(t) {
            score += 1;
        } else {
            return 0;
        }
    }
    score
}

pub fn search_skills(query: &str, limit: usize) -> Vec<Skill> {
    let tokens: Vec<String> = fold(query).split_whitespace().map(str::to_string).collect();
    let mut scored: Vec<(usize, Skill)> = load_skills()
        .into_iter()
        .filter_map(|s| {
            let score = score_skill(&s, &tokens);
            (score > 0).then_some((score, s))
        })
        .collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored
        .into_iter()
        .take(limit.clamp(1, 20))
        .map(|(_, s)| s)
        .collect()
}

fn find_skill_in(path: &Path, key: &str) -> Option<Skill> {
    let q = key.trim();
    if q.is_empty() {
        return None;
    }
    let qf = fold(q);
    load_from(path)
        .into_iter()
        .find(|s| s.id == q || fold(&s.name) == qf || s.triggers.iter().any(|t| fold(t) == qf))
}

fn substitute_string(s: &str, params: &HashMap<String, String>) -> Result<String, String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    loop {
        let Some(start) = rest.find("{{") else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            break;
        };
        let name = after[..end].trim();
        let Some(val) = params.get(name) else {
            return Err(format!("Eksik parametre: {name}"));
        };
        out.push_str(val);
        rest = &after[end + 2..];
    }
    Ok(out)
}

fn substitute_value(v: &Value, params: &HashMap<String, String>) -> Result<Value, String> {
    match v {
        Value::String(s) => Ok(Value::String(substitute_string(s, params)?)),
        Value::Array(a) => {
            let mut out = Vec::with_capacity(a.len());
            for x in a {
                out.push(substitute_value(x, params)?);
            }
            Ok(Value::Array(out))
        }
        Value::Object(m) => {
            let mut out = serde_json::Map::new();
            for (k, x) in m {
                out.insert(k.clone(), substitute_value(x, params)?);
            }
            Ok(Value::Object(out))
        }
        other => Ok(other.clone()),
    }
}

fn value_to_param_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn resolve_params(skill: &Skill, provided: &Value) -> Result<HashMap<String, String>, String> {
    let obj = match provided {
        Value::Null => None,
        Value::Object(m) => Some(m),
        _ => return Err("Parametreler nesne olmalı".to_string()),
    };
    let mut map = HashMap::new();
    let mut missing = Vec::new();
    for p in &skill.parameters {
        let raw = obj.and_then(|m| m.get(&p.name));
        let value = raw
            .and_then(value_to_param_string)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| p.default.clone());
        let Some(val) = value else {
            if p.required {
                missing.push(p.name.clone());
            }
            continue;
        };
        map.insert(p.name.clone(), val);
    }
    if !missing.is_empty() {
        return Err(format!("Eksik parametre: {}", missing.join(", ")));
    }
    Ok(map)
}

fn prepare_run_from(path: &Path, skill_key: &str, provided: &Value) -> Result<Value, String> {
    let skill = find_skill_in(path, skill_key).ok_or_else(|| "Yetenek bulunamadı".to_string())?;
    validate_skill(&skill)?;
    let params = resolve_params(&skill, provided)?;
    let mut steps = Vec::new();
    for st in &skill.steps {
        let args = substitute_value(&st.arguments, &params)?;
        steps.push(json!({"tool": st.tool, "arguments": args}));
    }
    Ok(json!({
        "kind": "skill_steps",
        "skill_id": skill.id,
        "name": skill.name,
        "description": skill.description,
        "steps": steps,
        "note": "Bu adımları sırayla araç çağrılarıyla şimdi uygula. Silme, toplu indirme ve ayar değişiklikleri için onay istenir. Sonuçları kullanıcıya kısaca özetle."
    }))
}

pub fn prepare_run(skill_key: &str, provided: &Value) -> Result<Value, String> {
    prepare_run_from(&default_path(), skill_key, provided)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "animecix-skills-{}-{}-{}.json",
            std::process::id(),
            tag,
            now_secs()
        ));
        let _ = std::fs::remove_file(&p);
        p
    }

    fn sample_args() -> Value {
        json!({
            "name": "Akşam Rutini",
            "description": "İndirmeleri duraklat, kısa komedi öner",
            "triggers": ["akşam rutini", "gece modu"],
            "steps": [
                {"tool": "download_control", "arguments": {"action": "pause_all"}},
                {"tool": "recommend", "arguments": {"mood": "komik", "short": true, "limit": 3}}
            ]
        })
    }

    #[test]
    fn save_update_list_and_delete_roundtrip() {
        let path = temp_path("roundtrip");
        let skill = save_skill_to(&path, &sample_args()).unwrap();
        assert_eq!(skill.id, "aksam_rutini");
        assert_eq!(skill.name, "Akşam Rutini");
        let all = load_from(&path);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].steps.len(), 2);

        let updated = save_skill_to(
            &path,
            &json!({
                "name": "akşam rutini",
                "description": "Güncel",
                "triggers": ["akşam rutini", "gece modu"],
                "steps": [{"tool": "calendar", "arguments": {"when": "today"}}]
            }),
        )
        .unwrap();
        assert_eq!(updated.id, "aksam_rutini");
        assert_eq!(load_from(&path).len(), 1);
        assert_eq!(load_from(&path)[0].description, "Güncel");

        let removed = delete_skill_from(&path, "gece modu").unwrap();
        assert_eq!(removed.id, "aksam_rutini");
        assert!(load_from(&path).is_empty());
        assert!(delete_skill_from(&path, "yok").is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn validation_rejects_recursive_or_unknown_steps() {
        let mut args = sample_args();
        args["steps"] = json!([{"tool": "run_action", "arguments": {"action": "page.home"}}]);
        assert!(parse_skill_args(&args).is_err());

        let mut args = sample_args();
        args["steps"] = json!([{"tool": "shell_exec", "arguments": {}}]);
        assert!(parse_skill_args(&args).is_err());

        let mut args = sample_args();
        args["steps"] = json!([]);
        assert!(parse_skill_args(&args).is_err());

        let mut args = sample_args();
        args["steps"] = (0..9)
            .map(|_| json!({"tool": "calendar", "arguments": {"when": "today"}}))
            .collect::<Vec<_>>()
            .into();
        assert!(parse_skill_args(&args).is_err());
    }

    #[test]
    fn placeholders_require_declared_parameters_and_substitute() {
        let path = temp_path("params");
        let args = json!({
            "name": "Bölüm Aç",
            "description": "Belirli bölümü açar",
            "parameters": [
                {"name": "title", "description": "Seri adı", "required": true},
                {"name": "episode", "description": "Bölüm", "required": false, "default": "1"}
            ],
            "steps": [
                {"tool": "play_episode", "arguments": {"title": "{{title}}", "episode": "{{episode}}"}}
            ]
        });
        let skill = save_skill_to(&path, &args).unwrap();
        assert_eq!(skill.id, "bolum_ac");

        let run = prepare_run_from(&path, "bölüm aç", &json!({"title": "Frieren"})).unwrap();
        assert_eq!(run["kind"], "skill_steps");
        assert_eq!(run["steps"][0]["tool"], "play_episode");
        assert_eq!(run["steps"][0]["arguments"]["title"], "Frieren");
        assert_eq!(run["steps"][0]["arguments"]["episode"], "1");

        let missing = prepare_run_from(&path, "bolum_ac", &json!({}));
        assert!(missing.is_err());
        assert!(missing.unwrap_err().contains("title"));

        let bad_args = json!({
            "name": "Hatalı",
            "steps": [{"tool": "calendar", "arguments": {"when": "{{gun}}"}}]
        });
        assert!(parse_skill_args(&bad_args).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
