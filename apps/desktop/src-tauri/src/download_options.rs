use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Subtitle {
    pub language: String,
    pub automatic: bool,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Options {
    #[serde(default)]
    pub description: bool,
    #[serde(default)]
    pub subtitles: Vec<Subtitle>,
}
pub fn language_valid(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
}
impl Options {
    pub fn parse(v: &Value) -> Result<Self, String> {
        let mut o: Self = if v.is_null() {
            Self::default()
        } else {
            serde_json::from_value(v.clone()).map_err(|_| "下载选项无效")?
        };
        if o.subtitles.len() > 12 || o.subtitles.iter().any(|s| !language_valid(&s.language)) {
            return Err("最多选择 12 条字幕，语言标识须来自解析结果".into());
        }
        o.subtitles.sort();
        o.subtitles.dedup();
        Ok(o)
    }
}
pub fn validate_defaults(v: &Value) -> Result<(), String> {
    if let Some(s) = v.get("defaultSubtitles") {
        if !matches!(s.as_str(), Some("off" | "zh" | "en" | "zh,en")) {
            return Err("默认字幕语言无效".into());
        }
    }
    for key in ["defaultDescription", "defaultAutoSubtitles"] {
        if v.get(key).is_some_and(|b| !b.is_boolean()) {
            return Err("默认下载选项无效".into());
        }
    }
    Ok(())
}
pub fn defaults(v: &Value) -> Value {
    json!({"languages":v["defaultSubtitles"].as_str().unwrap_or("off"),"automatic":v["defaultAutoSubtitles"].as_bool().unwrap_or(false)})
}
pub fn tracks(info: &Value) -> Value {
    let mut result = vec![];
    for (key, automatic) in [("subtitles", false), ("automatic_captions", true)] {
        if let Some(map) = info[key].as_object() {
            for (lang, formats) in map {
                if !language_valid(lang)
                    || !formats.as_array().is_some_and(|a| !a.is_empty())
                    || lang == "live_chat"
                {
                    continue;
                }
                let name = formats
                    .as_array()
                    .and_then(|a| a.iter().find_map(|v| v["name"].as_str()))
                    .unwrap_or(lang);
                result.push(json!({"language":lang,"automatic":automatic,"name":name}));
            }
        }
    }
    json!(result)
}
pub fn from_defaults(settings: &Value, available: &Value) -> Options {
    let prefs = settings["languages"].as_str().unwrap_or("off");
    let all = available.as_array().cloned().unwrap_or_default();
    let mut subtitles = vec![];
    for t in &all {
        let lang = t["language"].as_str().unwrap_or("");
        if !prefs
            .split(',')
            .any(|p| lang == p || lang.starts_with(&format!("{p}-")))
        {
            continue;
        }
        let automatic = t["automatic"] == true;
        if automatic
            && (settings["automatic"] != true
                || all
                    .iter()
                    .any(|m| m["language"] == lang && m["automatic"] == false))
        {
            continue;
        }
        subtitles.push(Subtitle {
            language: lang.into(),
            automatic,
        });
    }
    subtitles.sort();
    subtitles.dedup();
    subtitles.truncate(12);
    Options {
        description: false,
        subtitles,
    }
}
pub fn requested_key(job: &Value) -> Value {
    let o = Options::parse(&job["requestedOptions"])
        .or_else(|_| Options::parse(&job["options"]))
        .unwrap_or_default();
    // Old records have neither field and retain the no-extras semantics.
    let o = if job.get("requestedOptions").is_none() {
        Options::parse(&job["options"]).unwrap_or_default()
    } else {
        o
    };
    let defaults = if job["subtitleDefaults"]["languages"]
        .as_str()
        .is_some_and(|s| s != "off")
    {
        job["subtitleDefaults"].clone()
    } else {
        Value::Null
    };
    json!({"preset":job["preset"],"options":o,"defaults":defaults,"directory":destination(job)})
}
pub fn effective_key(job: &Value) -> Value {
    json!({"preset":job["preset"],"options":Options::parse(&job["options"]).unwrap_or_default(),"directory":destination(job)})
}
pub fn resolved(job: &Value) -> bool {
    job["optionsResolved"] == true
        || !job["subtitleDefaults"]["languages"]
            .as_str()
            .is_some_and(|s| s != "off")
}
fn destination(job: &Value) -> String {
    use std::path::PathBuf;
    let p = job["downloadDir"].as_str().map(PathBuf::from).or_else(|| {
        job["outputPath"]
            .as_str()
            .and_then(|p| PathBuf::from(p).parent().map(|p| p.to_path_buf()))
    });
    p.map(|p| {
        p.canonicalize()
            .unwrap_or(p)
            .to_string_lossy()
            .replace('/', "\\")
            .to_lowercase()
    })
    .unwrap_or_default()
}
pub fn missing_defaults(defaults: &Value, options: &Options) -> Vec<String> {
    defaults["languages"]
        .as_str()
        .unwrap_or("off")
        .split(',')
        .filter(|p| {
            *p != "off"
                && !options
                    .subtitles
                    .iter()
                    .any(|s| s.language == *p || s.language.starts_with(&format!("{p}-")))
        })
        .map(|p| format!("未找到符合默认设置的 {p} 字幕；可能未提供，或仅有未启用的自动字幕。"))
        .collect()
}
