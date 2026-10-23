use serde_json::{json, Value};
pub fn cap(s: &str) -> Result<Option<u64>, String> {
    match s {
        "sourceBest" => Ok(None),
        "cap2160" => Ok(Some(2160)),
        "cap1440" => Ok(Some(1440)),
        "cap1080" => Ok(Some(1080)),
        "cap720" => Ok(Some(720)),
        _ if s.strip_prefix("format:").is_some_and(valid_id) => Ok(None),
        _ => Err("未知画质预设".into()),
    }
}
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 160
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
}
pub fn input(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.len() > 16384 || s.chars().any(char::is_whitespace) {
        return Err("请输入单个 HTTP/HTTPS 视频链接".into());
    }
    let u = url::Url::parse(s).map_err(|_| "链接格式无效")?;
    if !matches!(u.scheme(), "http" | "https")
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return Err("仅支持不含嵌入凭据的 HTTP/HTTPS 链接".into());
    }
    Ok(s.to_owned())
}
fn num(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.)
}
fn codec(v: &Value, k: &str) -> bool {
    v[k].as_str()
        .map(|s| s != "none" && !s.is_empty())
        .unwrap_or(false)
}
fn rank(v: &Value) -> (u64, u64, u64, i64) {
    let w = v["width"].as_u64().unwrap_or(0);
    let h = v["height"].as_u64().unwrap_or(0);
    (
        w.min(h),
        w * h,
        (num(v, "fps") * 100.) as u64,
        (num(v, "quality") * 100.) as i64,
    )
}
pub fn formats(v: &Value) -> Value {
    json!(v["formats"].as_array().map(|a|a.iter().filter(|f|(codec(f,"vcodec") || (f["vcodec"].is_null() && matches!(f["ext"].as_str(),Some("mp4"|"webm"|"mkv"|"mov")))) && f["has_drm"] != true && f["format_id"].as_str().is_some_and(valid_id)).map(|f|json!({"id":f["format_id"],"width":f["width"],"height":f["height"],"fps":f["fps"],"vcodec":f["vcodec"],"acodec":f["acodec"],"ext":f["ext"]})).collect::<Vec<_>>()).unwrap_or_default())
}
pub fn select(v: &Value, preset: &str) -> Result<Value, String> {
    let limit = cap(preset)?;
    let fallback = vec![v.clone()];
    let fs = v["formats"].as_array().unwrap_or(&fallback);
    let mut videos: Vec<&Value> = fs
        .iter()
        .filter(|f| {
            (codec(f, "vcodec")
                || (f["vcodec"].is_null()
                    && matches!(f["ext"].as_str(), Some("mp4" | "webm" | "mkv" | "mov"))))
                && f["has_drm"] != true
                && preset
                    .strip_prefix("format:")
                    .map(|id| f["format_id"] == id)
                    .unwrap_or(true)
                && limit
                    .map(|l| {
                        let r = rank(f).0;
                        r > 0 && r <= l
                    })
                    .unwrap_or(true)
        })
        .collect();
    videos.sort_by_key(|v| rank(v));
    let video = videos.last().ok_or(
        "所选格式已不可用，或该画质上限内没有可下载视频；请重新解析并选择。登录、地区或站点限制可能影响格式列表。",
    )?;
    let audio = fs
        .iter()
        .filter(|f| {
            codec(f, "acodec")
                && !(codec(f, "vcodec")
                    || (f["vcodec"].is_null()
                        && matches!(f["ext"].as_str(), Some("mp4" | "webm" | "mkv" | "mov"))))
                && f["has_drm"] != true
        })
        .max_by_key(|f| {
            (
                (num(f, "language_preference") * 100.) as i64,
                (num(f, "quality") * 100.) as i64,
                num(f, "audio_channels") as i64,
                (num(f, "abr") * 100.) as i64,
            )
        });
    let id = video["format_id"].as_str().unwrap_or("best");
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
    {
        return Err("不支持的格式标识".into());
    }
    let embedded = codec(video, "acodec");
    let needs_audio = fs.iter().any(|f| codec(f, "acodec"));
    if !embedded && needs_audio && audio.is_none() {
        return Err("最高视频流缺少可组合的音轨，未自动下载无声版本".into());
    }
    let selector = if !embedded {
        if let Some(a) = audio {
            let aid = a["format_id"].as_str().ok_or("音轨缺少格式 ID")?;
            if !aid
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
            {
                return Err("不支持的音轨标识".into());
            }
            format!("{id}+{aid}")
        } else {
            id.into()
        }
    } else {
        id.into()
    };
    Ok(
        json!({"selector":selector,"width":video["width"],"height":video["height"],"fps":video["fps"],"vcodec":video["vcodec"],"acodec":if embedded{video["acodec"].clone()}else{audio.map(|a|a["acodec"].clone()).unwrap_or(json!("none"))},"container":if !embedded&&audio.is_some(){json!("mkv")}else{video["ext"].as_str().map(|s|json!(s)).unwrap_or(json!("mkv"))},"audio":embedded||audio.is_some()}),
    )
}
