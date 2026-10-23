//! Only backend-selected official release assets can be staged. Activation is next launch.
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent("FlowVideo/0.1")
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|e| e.to_string())
}
pub fn offer() -> Result<Value, String> {
    let r: Value = client()?
        .get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest")
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())?;
    let a = r["assets"]
        .as_array()
        .ok_or("发布信息无资产")?
        .iter()
        .find(|v| v["name"] == "yt-dlp.exe")
        .ok_or("发布缺少 Windows 引擎")?;
    let version = r["tag_name"].as_str().ok_or("发布缺少版本")?;
    if !version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err("发布版本格式异常".into());
    }
    let url = a["browser_download_url"].as_str().ok_or("缺少下载地址")?;
    if url != format!("https://github.com/yt-dlp/yt-dlp/releases/download/{version}/yt-dlp.exe") {
        return Err("拒绝未知发布源".into());
    }
    let digest = a["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .ok_or("发布未提供 SHA256，拒绝更新")?;
    if digest.len() != 64 || !digest.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("发布摘要格式异常".into());
    }
    Ok(
        json!({"version":version,"sha256":digest,"url":url,"notes":"官方 yt-dlp Windows 版本；包含 EJS。安装后下次启动生效，依赖预检失败时回退内置版本。"}),
    )
}
pub fn install(data: &Path, bin: &Path, o: Value) -> Result<String, String> {
    let version = o["version"].as_str().unwrap();
    let dest = data
        .join("engines")
        .join(format!("{}-{}", version, uuid::Uuid::new_v4()));
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let mut response = client()?
        .get(o["url"].as_str().unwrap())
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let mut file = fs::File::create(dest.join("yt-dlp.exe")).map_err(|e| e.to_string())?;
    response.copy_to(&mut file).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    if crate::engine::hash(&dest.join("yt-dlp.exe"))? != o["sha256"] {
        return Err("更新摘要不匹配，保留原引擎".into());
    }
    for name in ["ffmpeg.exe", "ffprobe.exe", "deno.exe"] {
        fs::copy(bin.join(name), dest.join(name)).map_err(|e| e.to_string())?;
    }
    crate::engine::check(&dest)?;
    let mut manifest = json!({"files":{}});
    for name in ["yt-dlp.exe", "ffmpeg.exe", "ffprobe.exe", "deno.exe"] {
        manifest["files"][name] = json!({"sha256":crate::engine::hash(&dest.join(name))?})
    }
    fs::write(dest.join("manifest.json"), manifest.to_string()).map_err(|e| e.to_string())?;
    fs::write(
        data.join("engine-next.json"),
        json!({"directory":dest.file_name().unwrap().to_string_lossy()}).to_string(),
    )
    .map_err(|e| e.to_string())?;
    Ok(format!(
        "{version} 已验证并准备好。完全退出后重新启动生效；旧版本保留。"
    ))
}
pub fn resolve(data: &Path, bundled: &Path) -> (PathBuf, Option<String>) {
    let attempt = || -> Result<PathBuf, String> {
        let pointer: Value = serde_json::from_slice(
            &fs::read(data.join("engine-next.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let name = pointer["directory"].as_str().ok_or("无效引擎指针")?;
        if name.contains(['/', '\\', ':']) || name.contains("..") {
            return Err("无效引擎目录".into());
        }
        let dir = data.join("engines").join(name);
        crate::engine::integrity(&dir, &dir.join("manifest.json"))?;
        crate::engine::check(&dir)?;
        Ok(dir)
    };
    if !data.join("engine-next.json").exists() {
        return (bundled.into(), None);
    }
    match attempt() {
        Ok(dir) => (dir, None),
        Err(e) => (
            bundled.into(),
            Some(format!("更新预检失败，已回退内置引擎：{e}")),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_pointer_rolls_back_without_touching_bundled() {
        let d = tempfile::tempdir().unwrap();
        let bundle = d.path().join("bundled");
        fs::create_dir(&bundle).unwrap();
        fs::write(bundle.join("keep"), b"original").unwrap();
        fs::write(
            d.path().join("engine-next.json"),
            r#"{"directory":"../untrusted"}"#,
        )
        .unwrap();
        let (actual, reason) = resolve(d.path(), &bundle);
        assert_eq!(actual, bundle);
        assert!(reason.is_some());
        assert_eq!(fs::read(bundle.join("keep")).unwrap(), b"original");
    }
    #[test]
    fn hash_mismatch_never_activates() {
        let d = tempfile::tempdir().unwrap();
        let dest = d.path().join("engines/bad");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("yt-dlp.exe"), b"broken").unwrap();
        fs::write(
            dest.join("manifest.json"),
            r#"{"files":{"yt-dlp.exe":{"sha256":"wrong"}}}"#,
        )
        .unwrap();
        fs::write(d.path().join("engine-next.json"), r#"{"directory":"bad"}"#).unwrap();
        let bundle = d.path().join("bundled");
        let (actual, reason) = resolve(d.path(), &bundle);
        assert_eq!(actual, bundle);
        assert!(reason.unwrap().contains("完整性"));
    }
    #[test]
    #[ignore = "downloads official yt-dlp and requires bundled engines"]
    fn official_staging_and_failure_rollback() {
        let d = tempfile::tempdir().unwrap();
        let bin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/bin");
        let offered = offer().unwrap();
        let message = install(d.path(), &bin, offered).unwrap();
        assert!(message.contains("已验证"));
        let (staged, reason) = resolve(d.path(), &bin);
        assert_ne!(staged, bin);
        assert!(reason.is_none());
        fs::write(staged.join("yt-dlp.exe"), b"corrupt").unwrap();
        let (fallback, reason) = resolve(d.path(), &bin);
        assert_eq!(fallback, bin);
        assert!(reason.is_some());
        assert!(crate::engine::check(&bin).is_ok());
    }
}
