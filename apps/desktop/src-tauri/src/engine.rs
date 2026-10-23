use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::{atomic::AtomicBool, Arc},
    time::Duration,
};
pub fn hash(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut f = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut b = [0u8; 65536];
    loop {
        let n = f.read(&mut b).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&b[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}
pub fn check(bin: &Path) -> Result<Value, String> {
    let mut result = json!({});
    for (name, arg) in [
        ("yt-dlp", "--version"),
        ("ffmpeg", "-version"),
        ("ffprobe", "-version"),
        ("deno", "--version"),
    ] {
        let out = crate::process::run(
            &bin.join(format!("{name}.exe")),
            &[arg.into()],
            Arc::new(AtomicBool::new(false)),
            Duration::from_secs(15),
            |_| {},
        )?;
        result[name] = json!(out.lines().next().unwrap_or("unknown"));
    }
    Ok(result)
}
pub fn integrity(bin: &Path, manifest: &Path) -> Result<(), String> {
    let m: Value = serde_json::from_slice(&fs::read(manifest).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    for name in ["yt-dlp", "ffmpeg", "ffprobe", "deno"] {
        let expected = m["files"][format!("{name}.exe")]["sha256"]
            .as_str()
            .ok_or("依赖清单尚未生成")?;
        if hash(&bin.join(format!("{name}.exe")))? != expected {
            return Err(format!("{name} 完整性校验失败，请重新安装"));
        }
    }
    Ok(())
}
