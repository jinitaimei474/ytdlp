use crate::{
    download_options::{self, Options},
    process, quality,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;
use crate::diagnostics::{Stage, Engine, Cause};
pub struct Service {
    pub db: Mutex<Connection>,
    pub data: PathBuf,
    pub bin: PathBuf,
    pub app: Option<AppHandle>,
    pub running: AtomicUsize,
    pub canceled: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub probe: Mutex<()>,
    pub stopping: AtomicBool,
    pub diagnostic_error: AtomicBool,
    pub(crate) diagnostic_causes: Mutex<HashMap<String,(u64,Stage,Cause)>>,
    notice: Mutex<Option<Value>>,
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
pub fn active(s: &str) -> bool {
    matches!(
        s,
        "probing"
            | "pending"
            | "queued"
            | "downloading"
            | "postprocessing"
            | "verifying"
            | "awaiting_options"
            | "attachments"
    )
}
pub fn media_identity(info: &Value, source: &str) -> Result<String, String> {
    let extractor = info["extractor_key"]
        .as_str()
        .or(info["extractor"].as_str())
        .unwrap_or("generic");
    if extractor.eq_ignore_ascii_case("generic") {
        use sha2::{Digest, Sha256};
        let canonical = info["webpage_url"].as_str().unwrap_or(source);
        return Ok(format!(
            "Generic:{:x}",
            Sha256::digest(canonical.as_bytes())
        ));
    }
    Ok(format!(
        "{}:{}",
        extractor,
        info["id"].as_str().ok_or("视频缺少媒体身份")?
    ))
}
pub fn publish(source: &Path, dest: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let dest: Vec<u16> = dest.as_os_str().encode_wide().chain(Some(0)).collect();
    if unsafe { MoveFileExW(source.as_ptr(), dest.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        return Err(format!(
            "无法发布文件（已有同名文件、空间或权限问题）：{}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}
impl Service {
    pub fn new(data: PathBuf, bin: PathBuf, app: Option<AppHandle>) -> Result<Arc<Self>, String> {
        fs::create_dir_all(&data).map_err(|e| e.to_string())?;
        let db = Connection::open(data.join("history.sqlite3")).map_err(|e| e.to_string())?;
        db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS jobs(id TEXT PRIMARY KEY, body TEXT NOT NULL); CREATE TABLE IF NOT EXISTS settings(id INTEGER PRIMARY KEY, body TEXT NOT NULL);").map_err(|e|e.to_string())?;
        let diagnostic_error=crate::diagnostics::init(&db).is_err() || data.join("diagnostic-incomplete.flag").exists();
        let s = Arc::new(Self {
            db: Mutex::new(db),
            data,
            bin,
            app,
            running: AtomicUsize::new(0),
            canceled: Mutex::new(HashMap::new()),
            probe: Mutex::new(()),
            stopping: AtomicBool::new(false),
            diagnostic_error: AtomicBool::new(diagnostic_error),
            diagnostic_causes: Mutex::new(HashMap::new()),
            notice: Mutex::new(None),
        });
        for mut j in s.jobs()? {
            if active(j["status"].as_str().unwrap_or("")) && j["status"] != "awaiting_options" {
                j["status"] = json!("interrupted");
                s.put(&j)?;
                s.diagnostic_lifecycle(j["id"].as_str().unwrap_or(""),"interrupted");
            }
        }
        Ok(s)
    }
    pub fn settings(&self) -> Value {
        self.db
            .lock()
            .unwrap()
            .query_row("SELECT body FROM settings WHERE id=1", [], |r| {
                r.get::<_, String>(0)
            })
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(json!({"downloadDir":"","preset":"sourceBest","autoCaptureEnabled":false}))
    }
    pub fn notice(&self) -> Option<Value> {
        self.notice.lock().unwrap().clone()
    }
    pub fn dismiss_notice(&self, id: &str) {
        let mut n = self.notice.lock().unwrap();
        if n.as_ref().is_some_and(|v| v["id"] == id) {
            *n = None
        }
    }
    fn duplicate_notice(&self, job: &Value) {
        let completed = job["status"] == "completed";
        let mut notice = self.notice.lock().unwrap();
        let kind = if completed {
            "completed_duplicate"
        } else {
            "active_duplicate"
        };
        if notice
            .as_ref()
            .is_some_and(|n| n["jobId"] == job["id"] && n["kind"] == kind)
        {
            return;
        }
        let message = if completed {
            "此视频已下载完成，未重复下载。可查看已有文件，或在历史中选择重新下载。"
        } else {
            "此视频已在下载队列中，未重复创建任务。"
        };
        *notice = Some(
            json!({"id":uuid::Uuid::new_v4().to_string(),"jobId":job["id"],"kind":kind,"message":message}),
        );
    }
    pub fn save_settings(&self, v: Value) -> Result<(), String> {
        download_options::validate_defaults(&v)?;
        let dir = v["downloadDir"].as_str().ok_or("保存目录无效")?;
        quality::cap(v["preset"].as_str().ok_or("画质无效")?)?;
        if v["autoCaptureEnabled"].as_bool().is_none() {
            return Err("自动模式无效".into());
        }
        let p = Path::new(dir);
        if !p.is_absolute() || !p.is_dir() {
            return Err("请选择已存在的绝对目录".into());
        }
        let test = p.join(format!(".flow-check-{}", uuid::Uuid::new_v4()));
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&test)
            .map_err(|e| format!("目录不可写：{e}"))?;
        fs::remove_file(test).map_err(|e| e.to_string())?;
        self.db
            .lock()
            .unwrap()
            .execute(
                "INSERT OR REPLACE INTO settings VALUES(1,?1)",
                [v.to_string()],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn jobs(&self) -> Result<Vec<Value>, String> {
        let db = self.db.lock().unwrap();
        let mut stmt = db
            .prepare("SELECT body FROM jobs ORDER BY rowid DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.map(|r| {
            serde_json::from_str(&r.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        })
        .collect()
    }
    pub fn get(&self, id: &str) -> Result<Value, String> {
        let body: String = self
            .db
            .lock()
            .unwrap()
            .query_row("SELECT body FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .map_err(|_| "任务不存在")?;
        serde_json::from_str(&body).map_err(|e| e.to_string())
    }
    pub fn put(&self, j: &Value) -> Result<(), String> {
        self.db
            .lock()
            .unwrap()
            .execute(
                "INSERT OR REPLACE INTO jobs(id,body) VALUES(?1,?2)",
                params![j["id"].as_str().ok_or("任务 ID 无效")?, j.to_string()],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn patch(&self, id: &str, key: &str, value: Value) -> Result<(), String> {
        let db = self.db.lock().unwrap();
        let body: String = db
            .query_row("SELECT body FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let mut j: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        if j["status"] == "canceled" {
            return Ok(());
        }
        j[key] = value;
        db.execute(
            "UPDATE jobs SET body=?1 WHERE id=?2",
            params![j.to_string(), id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn submit(
        self: &Arc<Self>,
        url: &str,
        preset: &str,
        force: bool,
    ) -> Result<String, String> {
        self.enqueue(url, preset, force, false, None, None)
    }
    pub fn prepare(self: &Arc<Self>, url: &str, preset: &str) -> Result<String, String> {
        self.enqueue(url, preset, false, true, None, None)
    }
    fn enqueue(
        self: &Arc<Self>,
        url: &str,
        preset: &str,
        force: bool,
        configure: bool,
        options: Option<Options>,
        directory: Option<&str>,
    ) -> Result<String, String> {
        let url = quality::input(url)?;
        quality::cap(preset)?;
        let settings = self.settings();
        if settings["downloadDir"].as_str().unwrap_or("").is_empty() {
            return Err("请先选择保存目录".into());
        }
        let previous_notice = self.notice();
        let _guard = self.canceled.lock().unwrap();
        if self.stopping.load(Ordering::SeqCst) {
            return Err("应用正在退出，无法接收新任务".into());
        }
        let from_defaults = options.is_none();
        let options = options.unwrap_or(Options {
            description: settings["defaultDescription"] == true,
            ..Options::default()
        });
        let defaults = if from_defaults {
            download_options::defaults(&settings)
        } else {
            Value::Null
        };
        let request = json!({"preset":preset,"options":options,"subtitleDefaults":defaults,"downloadDir":directory.map(|s|json!(s)).unwrap_or(settings["downloadDir"].clone())});
        for j in self.jobs()? {
            if j["sourceUrl"] == url
                && if configure {
                    j["configure"] == true && active(j["status"].as_str().unwrap_or(""))
                } else {
                    j["configure"] != true
                        && download_options::requested_key(&j)
                            == download_options::requested_key(&request)
                }
                && (active(j["status"].as_str().unwrap_or(""))
                    || (!force
                        && j["status"] == "completed"
                        && j["outputPath"]
                            .as_str()
                            .map(|p| Path::new(p).exists())
                            .unwrap_or(false)))
            {
                if !configure {
                    self.duplicate_notice(&j);
                }
                return Ok(j["id"].as_str().unwrap().into());
            }
        }
        let id = uuid::Uuid::new_v4().to_string();
        let j = json!({"id":id,"sourceUrl":url,"preset":preset,"status":"queued","title":"等待识别视频","attempt":1,"createdAt":now(),"downloadDir":directory.map(|s|json!(s)).unwrap_or(settings["downloadDir"].clone()),"force":force,"configure":configure,"options":options,"requestedOptions":options,"subtitleDefaults":defaults});
        self.put(&j)?;
        if let Some(id) = previous_notice.as_ref().and_then(|n| n["id"].as_str()) {
            self.dismiss_notice(id);
        }
        drop(_guard);
        self.spawn(id.clone());
        Ok(id)
    }
    pub fn confirm(
        self: &Arc<Self>,
        id: &str,
        preset: &str,
        options: Value,
        directory: &str,
    ) -> Result<String, String> {
        quality::cap(preset)?;
        let options = Options::parse(&options)?;
        let path = Path::new(directory);
        if !path.is_absolute() || !path.is_dir() {
            return Err("请选择已存在的保存目录".into());
        }
        let guard = self.canceled.lock().unwrap();
        if self.stopping.load(Ordering::SeqCst) {
            return Err("应用正在退出".into());
        }
        if guard.contains_key(id) {
            return Err("解析正在结束，请稍后再试".into());
        }
        let mut j = self.get(id)?;
        if j["status"] != "awaiting_options" || j["configure"] != true {
            return Err("任务不在等待选择状态，请重新解析".into());
        }
        if let Some(format) = preset.strip_prefix("format:") {
            if !j["availableFormats"]
                .as_array()
                .is_some_and(|a| a.iter().any(|f| f["id"] == format))
            {
                return Err("所选格式不在解析结果中".into());
            }
        }
        for s in &options.subtitles {
            if !j["availableSubtitles"].as_array().is_some_and(|a| {
                a.iter()
                    .any(|t| t["language"] == s.language && t["automatic"] == s.automatic)
            }) {
                return Err("所选字幕不在解析结果中".into());
            }
        }
        j["preset"] = json!(preset);
        j["options"] = json!(options);
        j["requestedOptions"] = json!(options);
        j["subtitleDefaults"] = Value::Null;
        j["downloadDir"] = json!(directory);
        j["configure"] = json!(false);
        // Resolve already-known media identity at confirmation, before scheduling another extraction.
        for other in self.jobs()? {
            if other["id"] != id
                && other["configure"] != true
                && download_options::resolved(&other)
                && (other["sourceUrl"] == j["sourceUrl"]
                    || (!j["mediaKey"].is_null() && other["mediaKey"] == j["mediaKey"]))
                && download_options::effective_key(&other) == download_options::effective_key(&j)
                && (active(other["status"].as_str().unwrap_or(""))
                    || (other["status"] == "completed"
                        && other["outputPath"]
                            .as_str()
                            .is_some_and(|p| Path::new(p).is_file())))
            {
                j["status"] = json!("canceled");
                j["duplicateOf"] = other["id"].clone();
                j["error"] = json!("相同画质与附加选项的任务已存在，未重复下载。");
                self.put(&j)?;
                self.duplicate_notice(&other);
                return Ok(other["id"].as_str().unwrap().into());
            }
        }
        j["status"] = json!("queued");
        self.put(&j)?;
        *self.notice.lock().unwrap() = None;
        drop(guard);
        self.spawn(id.into());
        Ok(id.into())
    }
    pub fn spawn(self: &Arc<Self>, id: String) {
        self.note_stage(&id,Stage::Queue);
        let cancel = Arc::new(AtomicBool::new(false));
        self.canceled
            .lock()
            .unwrap()
            .insert(id.clone(), cancel.clone());
        let s = self.clone();
        std::thread::spawn(move || {
            loop {
                if cancel.load(Ordering::SeqCst) || s.stopping.load(Ordering::SeqCst) {
                    s.canceled.lock().unwrap().remove(&id);
                    return;
                }
                let n = s.running.load(Ordering::SeqCst);
                if n < 2
                    && s.running
                        .compare_exchange(n, n + 1, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if let Err(e) = s.execute(&id, cancel.clone()) {
                if !cancel.load(Ordering::SeqCst) {
                    s.track_diagnostic(s.diagnostic_failure(&id,&e));
                    let _ = s.patch(&id, "error", json!(process::redact(&e)));
                    let _ = s.patch(&id, "status", json!("failed"));
                }
            }
            s.running.fetch_sub(1, Ordering::SeqCst);
            s.diagnostic_causes.lock().unwrap().remove(&id);
            s.canceled.lock().unwrap().remove(&id);
        });
    }
    fn args(&self) -> Vec<String> {
        engine_args(&self.bin)
    }
    fn execute(&self, id: &str, cancel: Arc<AtomicBool>) -> Result<(), String> {
        self.note_stage(id,Stage::Dependencies);
        let manifest = if self.bin.join("manifest.json").is_file() {
            self.bin.join("manifest.json")
        } else {
            self.bin
                .parent()
                .ok_or("无效依赖目录")?
                .join("engine-manifest.json")
        };
        crate::engine::integrity(&self.bin, &manifest)?;
        let j = self.get(id)?;
        let url = j["sourceUrl"].as_str().ok_or("URL 缺失")?;
        self.note_stage(id,Stage::WaitingExtraction);
        let _probe = self.probe.lock().unwrap();
        if cancel.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.patch(id, "status", json!("probing"))?;
        self.note_stage(id,Stage::Session);
        let auth = crate::auth::AuthStore::open(&self.data)?;
        if let Some(site) = crate::auth::site_for_url(url) {
            let request = auth.request_refresh()?;
            // Ask the connected Edge worker for a fresh snapshot before extracting.
            if auth.status()?["connected"] == true
                && auth.enabled_sites()?.iter().any(|s| s == site)
            {
                let mut received = false;
                for _ in 0..50 {
                    if cancel.load(Ordering::SeqCst) {
                        return Ok(());
                    }
                    if auth.refresh_received(site, &request)? {
                        received = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                if !received {
                    return Err("Edge 未及时同步当前会话。请在扩展中同步后重试，或在设置中停用该站会话以匿名下载".into());
                }
            }
        }
        let cookie_lease = auth.lease(url)?;
        self.patch(id, "authSite", Value::Null)?;
        self.patch(id, "authNote", Value::Null)?;
        if let Some(ref c) = cookie_lease {
            self.patch(id, "authSite", json!(c.site))?;
            self.patch(
                id,
                "authNote",
                json!("已使用 Edge 同步会话；具体画质仍取决于站点权限"),
            )?;
        }
        let mut args = self.args();
        if let Some(ref c) = cookie_lease {
            args.extend(c.args());
        }
        args.extend([
            "--dump-single-json".into(),
            "--skip-download".into(),
            "--".into(),
            url.into(),
        ]);
        self.note_stage(id,Stage::Extract);
        let out = process::run_observed(
            &self.bin.join("yt-dlp.exe"),
            &args,
            cancel.clone(),
            Duration::from_secs(45),
            |_| {},
            |event| self.diagnostic_process(id,Engine::YtDlp,event),
        )?;
        self.note_stage(id,Stage::Metadata);
        let info: Value = serde_json::from_str(&out).map_err(|_| "无法读取引擎元数据")?;
        if info.get("entries").is_some()
            || info["is_live"] == true
            || matches!(
                info["live_status"].as_str(),
                Some("is_live" | "is_upcoming" | "post_live")
            )
        {
            self.patch(id, "status", json!("needs_input"))?;
            self.diagnostic_warning(id,Cause::new("collection_or_live","解析结果为列表、合集或直播，需要人工选择。"));
            self.patch(
                id,
                "error",
                json!("此链接是合集、列表或直播；v0.1 请提供单个已发布视频链接。"),
            )?;
            return Ok(());
        }
        let key = media_identity(&info, url)?;
        let available = download_options::tracks(&info);
        let mut options = Options::parse(&j["options"])?;
        if !j["subtitleDefaults"].is_null() {
            options.subtitles =
                download_options::from_defaults(&j["subtitleDefaults"], &available).subtitles;
        }
        self.patch(id, "options", json!(options))?;
        self.patch(id, "optionsResolved", json!(true))?;
        self.patch(
            id,
            "warnings",
            json!(download_options::missing_defaults(
                &j["subtitleDefaults"],
                &options
            )),
        )?;
        self.patch(id, "availableSubtitles", available.clone())?;
        self.patch(id, "mediaKey", json!(key))?;
        self.patch(id, "title", info["title"].clone())?;
        self.patch(id, "thumbnail", info["thumbnail"].clone())?;
        self.patch(id, "source", info["extractor_key"].clone())?;
        self.patch(id, "availableFormats", quality::formats(&info))?;
        self.patch(
            id,
            "hasDescription",
            json!(info["description"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty())),
        )?;
        if j["configure"] == true {
            // Only safe metadata persists; signed media URLs and credentials stay in this worker.
            self.patch(id, "status", json!("awaiting_options"))?;
            self.note_stage(id,Stage::AwaitingOptions);
            return Ok(());
        }
        let current = self.get(id)?;
        for other in self.jobs()? {
            if other["id"] != id
                && other["configure"] != true
                && download_options::resolved(&other)
                && other["mediaKey"] == key
                && download_options::effective_key(&other)
                    == download_options::effective_key(&current)
                && (active(other["status"].as_str().unwrap_or(""))
                    || (j["force"] != true
                        && other["status"] == "completed"
                        && other["outputPath"]
                            .as_str()
                            .map(|p| Path::new(p).exists())
                            .unwrap_or(false)))
            {
                self.patch(id, "title", info["title"].clone())?;
                self.patch(id, "duplicateOf", other["id"].clone())?;
                self.patch(
                    id,
                    "error",
                    json!("解析确认与已有任务是同一视频，未重复下载。请查看已有任务。"),
                )?;
                self.duplicate_notice(&other);
                self.patch(id, "status", json!("canceled"))?;
                self.diagnostic_lifecycle(id,"duplicate");
                return Ok(());
            }
        }
        self.note_stage(id,Stage::Quality);
        let selection = quality::select(&info, j["preset"].as_str().unwrap_or("sourceBest"))?;
        self.patch(id, "mediaKey", json!(key))?;
        self.patch(id, "title", info["title"].clone())?;
        self.patch(id, "thumbnail", info["thumbnail"].clone())?;
        self.patch(id, "source", info["extractor_key"].clone())?;
        self.patch(id, "selection", selection.clone())?;
        self.patch(id, "availableFormats", quality::formats(&info))?;
        drop(_probe);
        self.patch(id, "status", json!("pending"))?;
        self.note_stage(id,Stage::UndoWindow);
        for _ in 0..20 {
            if cancel.load(Ordering::SeqCst) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100))
        }
        self.note_stage(id,Stage::PrepareDirectory);
        let dir = PathBuf::from(j["downloadDir"].as_str().ok_or("保存目录缺失")?);
        let staging = dir.join(".flow-video").join(id);
        fs::create_dir_all(&staging).map_err(|e| format!("无法创建临时目录：{e}"))?;
        let mut args = self.args();
        if let Some(ref c) = cookie_lease {
            args.extend(c.args());
        }
        args.extend([
            "--newline".into(),
            "--progress".into(),
            "--progress-delta".into(),
            "0.3".into(),
            "--progress-template".into(),
            "download:FLOW_PROGRESS %(progress)j".into(),
            "--print".into(),
            "before_dl:FLOW_STATE downloading".into(),
            "--print".into(),
            "post_process:FLOW_STATE postprocessing".into(),
            "--print".into(),
            "after_move:FLOW_OUTPUT %(filepath)j".into(),
            "--no-simulate".into(),
            "--no-overwrites".into(),
            "--windows-filenames".into(),
            "--continue".into(),
            "--merge-output-format".into(),
            "mkv".into(),
            "-f".into(),
            selection["selector"].as_str().ok_or("缺少格式")?.into(),
            "-o".into(),
            staging.join("media.%(ext)s").to_string_lossy().into_owned(),
            "--".into(),
            url.into(),
        ]);
        self.patch(id, "status", json!("downloading"))?;
        self.note_stage(id,Stage::DownloadExtract);
        let mut output = None;
        process::run_observed(
            &self.bin.join("yt-dlp.exe"),
            &args,
            cancel.clone(),
            Duration::from_secs(86400),
            |line| {
                if let Some(s) = line.strip_prefix("FLOW_PROGRESS ") {
                    if let Ok(p) = serde_json::from_str::<Value>(s) {
                        let safe = json!({"downloaded_bytes":p["downloaded_bytes"],"total_bytes":p["total_bytes"],"total_bytes_estimate":p["total_bytes_estimate"],"speed":p["speed"],"eta":p["eta"]});
                        let _ = self.patch(id, "progress", safe);
                    }
                } else if line.starts_with("FLOW_STATE downloading") {
                    self.note_stage(id,Stage::Download);
                } else if line.starts_with("FLOW_STATE postprocessing") {
                    self.note_stage(id,Stage::Merge);
                    let _ = self.patch(id, "status", json!("postprocessing"));
                } else if let Some(p) = line.strip_prefix("FLOW_OUTPUT ") {
                    output = serde_json::from_str::<String>(p).ok();
                }
            },
            |event| self.diagnostic_process(id,Engine::YtDlp,event),
        )?;
        if cancel.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.patch(id, "status", json!("verifying"))?;
        self.note_stage(id,Stage::FinalFile);
        let output = PathBuf::from(output.ok_or("引擎未报告最终文件")?);
        let extension = output
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(
            extension.as_str(),
            "mp4"
                | "mkv"
                | "webm"
                | "mov"
                | "m4v"
                | "avi"
                | "flv"
                | "ts"
                | "mpeg"
                | "mpg"
                | "wmv"
                | "ogv"
        ) {
            return Err("引擎输出不是允许的视频文件类型".into());
        }
        let canonical = output.canonicalize().map_err(|e| e.to_string())?;
        if !canonical.starts_with(staging.canonicalize().map_err(|e| e.to_string())?) {
            return Err("引擎输出超出任务目录".into());
        }
        if fs::metadata(&output).map_err(|e| e.to_string())?.len() == 0 {
            return Err("下载文件为空".into());
        }
        self.note_stage(id,Stage::Probe);
        let probe = process::run_observed(
            &self.bin.join("ffprobe.exe"),
            &[
                "-v".into(),
                "error".into(),
                "-show_streams".into(),
                "-show_format".into(),
                "-of".into(),
                "json".into(),
                output.to_string_lossy().into_owned(),
            ],
            cancel.clone(),
            Duration::from_secs(30),
            |_| {},
            |event| self.diagnostic_process(id,Engine::Ffprobe,event),
        )?;
        self.note_stage(id,Stage::ValidateMedia);
        let media: Value = serde_json::from_str(&probe).map_err(|_| "媒体校验结果无效")?;
        verify(&media, selection["audio"] == true)?;
        self.patch(id, "verifiedMedia", media.clone())?;
        let video = media["streams"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["codec_type"] == "video")
            .unwrap();
        let mut actual = selection;
        actual["width"] = video["width"].clone();
        actual["height"] = video["height"].clone();
        actual["vcodec"] = video["codec_name"].clone();
        let audio = media["streams"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["codec_type"] == "audio");
        actual["audio"] = json!(audio.is_some());
        actual["acodec"] = audio
            .map(|s| s["codec_name"].clone())
            .unwrap_or(json!("none"));
        actual["fps"] = video["avg_frame_rate"]
            .as_str()
            .and_then(|s| s.split_once('/'))
            .and_then(|(n, d)| Some((n.parse::<f64>().ok()?, d.parse::<f64>().ok()?)))
            .filter(|(_, d)| *d > 0.)
            .map(|(n, d)| json!(n / d))
            .unwrap_or(Value::Null);
        actual["container"] = json!(output.extension().and_then(|s| s.to_str()).unwrap_or("mkv"));
        self.patch(id, "selection", actual)?;
        let title = info["title"].as_str().unwrap_or("video");
        let clean: String = title
            .chars()
            .map(|c| {
                if c.is_control() || "<>:\"/\\|?*".contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .take(70)
            .collect();
        let name = format!(
            "{} [{}].{}",
            clean.trim_end_matches([' ', '.']),
            uuid::Uuid::new_v4(),
            output.extension().and_then(|s| s.to_str()).unwrap_or("mkv")
        );
        let final_path = dir.join(name);
        self.patch(id, "status", json!("attachments"))?;
        let (extras, warnings) = self.fetch_extras(
            id,
            &info,
            url,
            &options,
            &available,
            &staging,
            &final_path,
            cookie_lease.as_ref().map(|c| c.args()).unwrap_or_default(),
            cancel.clone(),
        );
        // Staging is on the destination volume. Move without REPLACE_EXISTING;
        // no partially copied final video can remain after an interrupted publish.
        let completion_guard = self.canceled.lock().unwrap();
        if cancel.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.note_stage(id,Stage::Publish);
        publish(&output, &final_path)?;
        self.patch(id, "outputPath", json!(final_path.to_string_lossy()))?;
        let mut files = vec![];
        let mut warnings = warnings;
        warnings.extend(download_options::missing_defaults(
            &j["subtitleDefaults"],
            &options,
        ));
        for (source, dest, kind) in extras {
            match publish(&source, &dest) {
                Ok(()) => files.push(json!({"path":dest,"kind":kind})),
                Err(e) => {
                    self.diagnostic_warning(id,crate::diagnostics::classify(&e));
                    warnings.push(format!("{kind}保存失败，视频已保留；请检查空间或权限。"));
                }
            }
        }
        self.patch(id, "extraFiles", json!(files))?;
        self.patch(id, "warnings", json!(warnings))?;
        self.patch(id, "status", json!("completed"))?;
        self.note_stage(id,Stage::Completed);
        drop(completion_guard);
        if let Some(app) = &self.app {
            let _ = app
                .notification()
                .builder()
                .title("视频已保存")
                .body(title)
                .show();
        }
        Ok(())
    }
    fn fetch_extras(
        &self,
        id: &str,
        info: &Value,
        url: &str,
        options: &Options,
        available: &Value,
        staging: &Path,
        final_video: &Path,
        cookie_args: Vec<String>,
        cancel: Arc<AtomicBool>,
    ) -> (Vec<(PathBuf, PathBuf, String)>, Vec<String>) {
        let mut files = vec![];
        let mut warnings = vec![];
        if options.description {
            self.note_stage(id,Stage::Description);
            if let Some(description) = info["description"]
                .as_str()
                .filter(|d| !d.trim().is_empty())
            {
                let source = staging.join("description.txt");
                let text = format!(
                    "{}\n来源：{}\n\n{}\n",
                    info["title"].as_str().unwrap_or("视频"),
                    url,
                    description
                );
                match fs::write(&source, text) {
                    Ok(()) => {
                        files.push((source, final_video.with_extension("txt"), "简介".into()))
                    }
                    Err(e) => {
                        self.diagnostic_warning(id,crate::diagnostics::classify(&e.to_string()));
                        warnings.push("简介写入失败，请检查空间或权限。".into());
                    }
                }
            } else {
                self.diagnostic_warning(id,Cause::new("description_missing","解析结果未提供视频简介。"));
                warnings.push("网站未提供视频简介。".into())
            }
        }
        for automatic in [false, true] {
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            let requested: Vec<_> = options
                .subtitles
                .iter()
                .filter(|s| s.automatic == automatic)
                .collect();
            let mut langs = vec![];
            for s in requested {
                if available.as_array().is_some_and(|a| {
                    a.iter()
                        .any(|t| t["language"] == s.language && t["automatic"] == automatic)
                }) {
                    langs.push(s.language.clone())
                } else {
                    self.note_stage(id,Stage::Subtitles);
                    self.diagnostic_warning(id,Cause::new("subtitle_missing","所选字幕已不可用，视频继续保存。"));
                    warnings.push(format!("{} 字幕已不可用，视频仍正常保存。", s.language))
                }
            }
            if langs.is_empty() {
                continue;
            }
            self.note_stage(id,Stage::Subtitles);
            let folder = staging.join(if automatic { "auto-subs" } else { "subs" });
            if let Err(e)=fs::create_dir_all(&folder) {
                self.diagnostic_warning(id,crate::diagnostics::classify(&e.to_string()));
                warnings.push("字幕目录不可写。".into());
                continue;
            }
            // Clear only this task's selected subtitle output to avoid publishing a stale partial retry.
            for lang in &langs {
                for ext in ["srt", "vtt", "ass", "ttml", "srv3", "json3"] {
                    let _ = fs::remove_file(folder.join(format!("captions.{lang}.{ext}")));
                }
            }
            let mut args = self.args();
            args.extend(cookie_args.clone());
            args.extend([
                "--skip-download".into(),
                "--no-write-subs".into(),
                "--no-write-auto-subs".into(),
                if automatic {
                    "--write-auto-subs"
                } else {
                    "--write-subs"
                }
                .into(),
                "--sub-langs".into(),
                langs.join(","),
                "--sub-format".into(),
                "srt/vtt/ass/ttml/srv3/json3".into(),
                "--no-overwrites".into(),
                "-o".into(),
                folder
                    .join("captions.%(ext)s")
                    .to_string_lossy()
                    .into_owned(),
                "--".into(),
                url.into(),
            ]);
            if let Err(e) = process::run_observed(
                &self.bin.join("yt-dlp.exe"),
                &args,
                cancel.clone(),
                Duration::from_secs(180),
                |_| {},
                |event| self.diagnostic_process(id,Engine::YtDlp,event),
            ) {
                warnings.push(format!(
                    "{}获取失败：{}",
                    if automatic {
                        "自动字幕"
                    } else {
                        "网站字幕"
                    },
                    process::redact(&e)
                ));
                continue;
            }
            for lang in langs {
                let source = ["srt", "vtt", "ass", "ttml", "srv3", "json3"]
                    .iter()
                    .map(|e| folder.join(format!("captions.{lang}.{e}")))
                    .find(|p| {
                        fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0)
                            && p.canonicalize()
                                .ok()
                                .zip(folder.canonicalize().ok())
                                .is_some_and(|(p, d)| p.starts_with(d))
                    });
                if let Some(source) = source {
                    let ext = source.extension().unwrap().to_string_lossy();
                    let dest = final_video.with_extension(format!(
                        "{lang}.{}.{ext}",
                        if automatic { "auto" } else { "sub" }
                    ));
                    files.push((
                        source,
                        dest,
                        format!("{lang} {}", if automatic { "自动字幕" } else { "字幕" }),
                    ));
                } else {
                    self.diagnostic_warning(id,Cause::new("subtitle_output_missing","字幕进程未生成有效文件。"));
                    warnings.push(format!("{lang} 字幕未生成有效文件。"))
                }
            }
        }
        (files, warnings)
    }
    pub fn action(self: &Arc<Self>, id: &str, action: &str) -> Result<(), String> {
        let mut j = self.get(id)?;
        let status = j["status"].as_str().unwrap_or("");
        match action {
            "cancel" => {
                let guard = self.canceled.lock().unwrap();
                j = self.get(id)?;
                let status = j["status"].as_str().unwrap_or("");
                if !active(status) {
                    return Ok(());
                }
                if let Some(c) = guard.get(id) {
                    c.store(true, Ordering::SeqCst)
                }
                j["status"] = json!("canceled");
                self.put(&j)?;
                self.diagnostic_lifecycle(id,"canceled");
            }
            "retry" => {
                if !matches!(status, "failed" | "canceled" | "interrupted") {
                    return Err("仅能重试失败、取消或中断任务".into());
                }
                if self.canceled.lock().unwrap().contains_key(id) {
                    return Err("进程正在结束，请稍后重试".into());
                }
                j["attempt"] = json!(j["attempt"].as_u64().unwrap_or(1) + 1);
                j["status"] = json!("queued");
                j["error"] = Value::Null;
                j["progress"] = Value::Null;
                j["optionsResolved"] = json!(false);
                self.put(&j)?;
                self.spawn(id.into());
            }
            "redownload" => {
                self.enqueue(
                    j["sourceUrl"].as_str().unwrap(),
                    j["preset"].as_str().unwrap(),
                    true,
                    false,
                    Some(Options::parse(&j["options"])?),
                    j["downloadDir"].as_str(),
                )?;
            }
            "remove" => {
                if active(status) || self.canceled.lock().unwrap().contains_key(id) {
                    return Err("请先结束任务".into());
                }
                let mut db=self.db.lock().unwrap();
                let tx=db.transaction().map_err(|e|e.to_string())?;
                tx.execute("DELETE FROM diagnostic_events WHERE job_id=?1",[id]).map_err(|e|e.to_string())?;
                tx.execute("DELETE FROM jobs WHERE id=?1", [id]).map_err(|e|e.to_string())?;
                tx.commit().map_err(|e|e.to_string())?;
            }
            "deleteFile" | "open" | "reveal" | "revealExtras" => {
                if active(status) {
                    return Err("文件尚未完成".into());
                }
                let target = if action == "revealExtras" {
                    j["extraFiles"]
                        .as_array()
                        .and_then(|a| a.iter().find_map(|f| f["path"].as_str()))
                } else {
                    j["outputPath"].as_str()
                };
                let p = PathBuf::from(target.ok_or("文件不存在")?);
                if !p.is_file() {
                    return Err("文件已被移动或删除".into());
                }
                if action == "deleteFile" {
                    fs::remove_file(&p).map_err(|e| e.to_string())?;
                    j["outputPath"] = Value::Null;
                    self.put(&j)?;
                } else {
                    open_file(&p, action == "reveal" || action == "revealExtras")?;
                }
            }
            _ => return Err("不支持的操作".into()),
        }
        Ok(())
    }
    pub fn shutdown(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        for (id,c) in self.canceled.lock().unwrap().iter() {
            self.diagnostic_lifecycle(id,"shutdown");
            c.store(true, Ordering::SeqCst)
        }
        // Keep the app alive until workers have killed children and dropped leases.
        while !self.canceled.lock().unwrap().is_empty() {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    pub fn open_diagnostics_folder(&self)->Result<(),String>{
        let dir=self.data.join("logs");
        fs::create_dir_all(&dir).map_err(|_|"无法创建日志目录")?;
        open_file(&dir,false).map_err(|_|"无法打开日志目录".into())
    }
}
pub fn verify(media: &Value, audio: bool) -> Result<(), String> {
    let streams = media["streams"].as_array().ok_or("媒体没有可读取的流")?;
    if !streams.iter().any(|s| s["codec_type"] == "video") {
        return Err("文件缺少视频流".into());
    }
    if audio && !streams.iter().any(|s| s["codec_type"] == "audio") {
        return Err("文件缺少预期音轨".into());
    }
    Ok(())
}
fn engine_args(bin: &Path) -> Vec<String> {
    vec![
        "--ignore-config".into(), "--no-plugin-dirs".into(),
        "--no-playlist".into(), "--no-warnings".into(),
        "--socket-timeout".into(), "20".into(),
        "--retries".into(), "2".into(),
        "--concurrent-fragments".into(), "4".into(),
        "--no-js-runtimes".into(), "--js-runtimes".into(),
        format!("deno:{}", bin.join("deno.exe").display()),
        "--ffmpeg-location".into(), bin.to_string_lossy().into_owned(),
    ]
}
fn shell_open_target(p: &Path, reveal: bool) -> Result<PathBuf, String> {
    let file = PathBuf::from(p.to_string_lossy().replace('/', "\\"));
    if !file.is_absolute() {
        return Err("文件路径不是绝对路径，无法定位保存位置".into());
    }
    if reveal {
        file.parent().map(Path::to_path_buf).ok_or_else(|| "无法定位视频所在文件夹".into())
    } else {
        Ok(file)
    }
}
fn open_file(p: &Path, reveal: bool) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let target = shell_open_target(p, reveal)?;
    let normalized = target.to_string_lossy();
    // Pass the recorded file's parent as a path, not an Explorer command line.
    // Explorer's /select parsing can lose quoted paths containing spaces/commas.
    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = normalized.encode_utf16().chain(Some(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(),
            std::ptr::null(), std::ptr::null(), 1,
        )
    } as isize;
    if result > 32 {
        Ok(())
    } else if reveal {
        Err(format!("无法打开视频所在文件夹（错误 {result}）"))
    } else {
        Err(format!("无法调用系统播放器（错误 {result}），请检查视频文件关联"))
    }
}

#[cfg(test)]
mod folder_tests {
    use super::*;
    #[test]
    fn native_fragment_downloads_use_four_workers() {
        let args = engine_args(Path::new(r"F:\bundled engines"));
        assert!(args.windows(2).any(|pair| pair == ["--concurrent-fragments", "4"]));
    }
    #[test]
    fn reveal_uses_recorded_files_parent_with_unicode_spaces_and_commas() {
        for (file, parent) in [
            (r"F:\单次保存 空格,括号 (1)\中文视频 [1].mkv", r"F:\单次保存 空格,括号 (1)"),
            ("F:/单次保存/字幕.zh-Hans.vtt", r"F:\单次保存"),
            (r"\\server\share\视频 空格\片名.mp4", r"\\server\share\视频 空格"),
            (r"D:\根目录.mp4", r"D:\"),
        ] {
            assert_eq!(shell_open_target(Path::new(file), true).unwrap(), PathBuf::from(parent));
            assert_eq!(shell_open_target(Path::new(file), false).unwrap(), PathBuf::from(file.replace('/', "\\")));
        }
    }
}
