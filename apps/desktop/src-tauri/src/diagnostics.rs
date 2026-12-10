//! Structured diagnostics: never persist engine text, command arguments or job metadata.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use rusqlite::params;
use std::{fs, io::Write, sync::atomic::Ordering, time::{SystemTime, UNIX_EPOCH}};
use crate::service::Service;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all="snake_case")]
pub enum Stage {
    Unknown, Queue, Dependencies, WaitingExtraction, Session, Extract, Metadata,
    Quality, AwaitingOptions, UndoWindow, PrepareDirectory, DownloadExtract, Download, Merge,
    FinalFile, Probe, ValidateMedia, Description, Subtitles, Publish, Completed,
}

#[derive(Clone, Debug, Serialize)]
pub struct Cause {
    pub code: &'static str,
    pub message: &'static str,
    #[serde(skip_serializing_if="Option::is_none")]
    pub http_status: Option<u16>,
}
impl Cause {
    pub fn new(code: &'static str, message: &'static str) -> Self {
        Self {code,message,http_status:None}
    }
}

pub fn classify(raw: &str) -> Cause {
    let lower=raw.to_ascii_lowercase();
    for marker in ["http error ","http status ","http status code "] {
        if let Some((_,tail))=lower.split_once(marker) {
            let number: String=tail.chars().take_while(char::is_ascii_digit).collect();
            if number.len()==3 {
                if let Ok(status @ 400..=599)=number.parse::<u16>() {
                    return Cause {code:"http_error",message:"获取资源时收到 HTTP 错误；仅凭状态码不能确定登录、权限或网络服务的具体原因。",http_status:Some(status)};
                }
            }
        }
    }
    // These values are constants. Unknown text is intentionally never returned.
    for (needles,code,message) in [
        (&["任务已取消"][..],"canceled","任务已取消，正在结束相关进程。"),
        (&["timed out","timeout","操作超时"][..],"timeout","操作超时，未在规定时间内完成。"),
        (&["no space left","disk full","磁盘空间不足","磁盘已满","os error 112"][..],"disk_full","磁盘可用空间不足。"),
        (&["permission denied","access is denied","拒绝访问","os error 5"][..],"permission_denied","文件或目录访问被拒绝。"),
        (&["name resolution","getaddrinfo failed","failed to resolve"][..],"dns_error","无法解析服务器地址。"),
        (&["connection reset","connection aborted","connection refused","remote end closed"][..],"connection_error","网络连接被拒绝或中断。"),
        (&["certificate_verify_failed","certificate verify failed","ssl: certificate"][..],"tls_error","TLS 证书验证失败。"),
        (&["requested format is not available","指定格式","没有可用","无法选择","所选格式已不可用","没有可下载视频"][..],"format_unavailable","无法选取所要求的媒体格式。"),
        (&["sign in","login required","log in","fresh cookies","需要登录"][..],"authentication_required","引擎明确提示需要有效会话或登录；未核验账号权限。"),
        (&["unsupported url"][..],"unsupported_url","引擎不支持该链接或无法识别媒体。"),
        (&["video unavailable","video has been removed","private video"][..],"media_unavailable","引擎提示媒体不可用、已移除或不公开。"),
        (&["完整性校验失败","依赖清单"][..],"integrity_error","依赖文件或版本清单未通过校验。"),
        (&["无法启动依赖","系统找不到指定的文件","os error 2"][..],"dependency_start_failed","无法启动依赖程序或找不到所需文件。"),
        (&["无法建立进程树","无法隔离下载进程","无法恢复下载进程"][..],"process_isolation_failed","无法安全启动或隔离进程树。"),
        (&["无法读取引擎输出管道"][..],"pipe_read_failed","读取引擎输出管道失败，后续诊断可能不完整。"),
        (&["edge 未及时同步"][..],"session_sync_timeout","等待已连接浏览器同步会话超时。"),
        (&["无法读取引擎元数据","媒体校验结果无效"][..],"invalid_metadata","引擎返回的结构化数据无法读取。"),
        (&["引擎未报告最终文件","下载文件为空","文件缺少","媒体没有可读取","媒体时长","无法读取媒体"][..],"invalid_media","最终文件缺失、为空或未通过预期媒体流校验。"),
        (&["引擎输出超出","不是允许的视频文件类型"][..],"unsafe_output","引擎输出未通过目录或文件类型安全校验。"),
        (&["无法创建临时目录","目录不可写"][..],"directory_error","无法准备可写的任务临时目录。"),
        (&["无法发布文件"][..],"publish_error","无法发布最终文件；可能涉及同名文件、空间或权限。"),
    ] {
        if needles.iter().any(|s|lower.contains(s)){return Cause::new(code,message);}
    }
    Cause::new("unclassified","未能安全归类的诊断；为保护隐私，未记录原始输出。")
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all="snake_case")]
pub enum Engine { YtDlp, Ffprobe }

#[derive(Clone, Debug)]
pub enum ProcessEvent {
    Started,
    Diagnostic { cause: Cause, warning: bool },
    Finished { exit_code: Option<i32>, elapsed_ms: u64, cause: Option<Cause> },
}

pub fn init(db: &rusqlite::Connection) -> Result<(),String> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS diagnostic_events(seq INTEGER PRIMARY KEY AUTOINCREMENT,job_id TEXT NOT NULL,body TEXT NOT NULL); CREATE INDEX IF NOT EXISTS diagnostic_job ON diagnostic_events(job_id,seq);")
        .map_err(|_|"无法初始化诊断记录".into())
}

impl Service {
    fn diagnostic_event(&self,id:&str,kind:&'static str,mut fields:Value)->Result<(),String> {
        let mut db=self.db.lock().unwrap();
        let body:String=db.query_row("SELECT body FROM jobs WHERE id=?1",[id],|r|r.get(0)).map_err(|_|"任务不存在")?;
        let j:Value=serde_json::from_str(&body).map_err(|_|"任务数据无法读取")?;
        let stage:Stage=serde_json::from_value(j["diagnosticStage"].clone()).unwrap_or(Stage::Unknown);
        fields["stage"]=json!(stage);
        fields["kind"]=json!(kind);
        fields["appVersion"]=json!(env!("CARGO_PKG_VERSION"));
        fields["attempt"]=json!(j["attempt"].as_u64().unwrap_or(1));
        fields["timeMs"]=json!(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64);
        let tx=db.transaction().map_err(|_|"无法写入诊断记录")?;
        tx.execute("INSERT INTO diagnostic_events(job_id,body) VALUES(?1,?2)",params![id,fields.to_string()]).map_err(|_|"无法写入诊断记录")?;
        tx.execute("DELETE FROM diagnostic_events WHERE job_id=?1 AND seq NOT IN (SELECT seq FROM diagnostic_events WHERE job_id=?1 ORDER BY seq DESC LIMIT 200)",[id]).map_err(|_|"无法限制诊断记录大小")?;
        tx.execute("DELETE FROM diagnostic_events WHERE seq NOT IN (SELECT seq FROM diagnostic_events ORDER BY seq DESC LIMIT 10000)",[]).map_err(|_|"无法限制诊断记录大小")?;
        tx.commit().map_err(|_|"无法提交诊断记录".into())
    }
    pub fn diagnostic_stage(&self,id:&str,stage:Stage)->Result<(),String> {
        self.patch(id,"diagnosticStage",json!(stage))?;
        self.diagnostic_event(id,"stage",json!({}))
    }
    pub(crate) fn note_stage(&self,id:&str,stage:Stage) {
        self.track_diagnostic(self.diagnostic_stage(id,stage));
    }
    pub(crate) fn track_diagnostic(&self,result:Result<(),String>) {
        if result.is_err(){
            self.diagnostic_error.store(true,Ordering::SeqCst);
            // Best effort even when SQLite is unavailable. If the disk itself is
            // unwritable no logger can guarantee persistence; never claim otherwise.
            let _=fs::write(self.data.join("diagnostic-incomplete.flag"),b"Diagnostic capture has been incomplete.");
        }
    }
    pub fn diagnostic_failure(&self,id:&str,error:&str)->Result<(),String> {
        let j=self.get(id)?;
        let attempt=j["attempt"].as_u64().unwrap_or(1);
        let stage=serde_json::from_value::<Stage>(j["diagnosticStage"].clone()).unwrap_or(Stage::Unknown);
        let known=self.diagnostic_causes.lock().unwrap().get(id).filter(|(a,s,_)|*a==attempt&&*s==stage).map(|(_,_,c)|c.clone());
        self.diagnostic_event(id,"failed",json!({"reason":known.unwrap_or_else(||classify(error))}))
    }
    pub(crate) fn diagnostic_lifecycle(&self,id:&str,kind:&'static str) {
        self.track_diagnostic(self.diagnostic_event(id,kind,json!({})));
    }
    pub(crate) fn diagnostic_warning(&self,id:&str,cause:Cause) {
        self.track_diagnostic(self.diagnostic_event(id,"warning",json!({"reason":cause})));
    }
    pub fn diagnostic_process(&self,id:&str,engine:Engine,event:ProcessEvent) {
        if matches!(event,ProcessEvent::Started){self.diagnostic_causes.lock().unwrap().remove(id);}
        if let ProcessEvent::Finished{cause:Some(ref cause),..}=event {
            if let Ok(j)=self.get(id){
                let stage=serde_json::from_value(j["diagnosticStage"].clone()).unwrap_or(Stage::Unknown);
                self.diagnostic_causes.lock().unwrap().insert(id.into(),(j["attempt"].as_u64().unwrap_or(1),stage,cause.clone()));
            }
        }
        let (kind,fields)=match event {
            ProcessEvent::Started=>("process_start",json!({"engine":engine})),
            ProcessEvent::Diagnostic{cause,warning}=>(if warning {"warning"}else{"engine_diagnostic"},json!({"engine":engine,"reason":cause})),
            ProcessEvent::Finished{exit_code,elapsed_ms,cause}=>("process_exit",json!({"engine":engine,"exitCode":exit_code,"elapsedMs":elapsed_ms,"reason":cause})),
        };
        self.track_diagnostic(self.diagnostic_event(id,kind,fields));
    }
    pub fn diagnostics(&self,id:&str)->Result<Value,String> {
        let _job=self.get(id)?;
        let db=self.db.lock().unwrap();
        let mut stmt=db.prepare("SELECT body FROM diagnostic_events WHERE job_id=?1 ORDER BY seq").map_err(|_|"无法读取诊断记录")?;
        let rows=stmt.query_map([id],|r|r.get::<_,String>(0)).map_err(|_|"无法读取诊断记录")?;
        let mut events=Vec::new();
        for row in rows {events.push(serde_json::from_str::<Value>(&row.map_err(|_|"无法读取诊断记录")?).map_err(|_|"诊断记录损坏")?);}
        // Only trusted manifest version tokens, never raw engine --version output or paths.
        let manifest=if self.bin.join("manifest.json").is_file(){self.bin.join("manifest.json")}else{self.bin.parent().unwrap_or(&self.bin).join("engine-manifest.json")};
        let m:Value=fs::read(manifest).ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        let mut versions=json!({});
        for name in ["yt-dlp","ffmpeg","ffprobe","deno"] {
            let version=m["files"][format!("{name}.exe")]["version"].as_str().unwrap_or("");
            let token=version.split_whitespace().find(|s|s.chars().next().is_some_and(|c|c.is_ascii_digit())).unwrap_or("unknown");
            let safe:String=token.chars().take_while(|c|c.is_ascii_digit()||*c=='.').take(24).collect();
            versions[name]=json!(if safe.is_empty(){"unknown"}else{&safe});
        }
        Ok(json!({"schemaVersion":1,"appVersion":env!("CARGO_PKG_VERSION"),"platform":"windows","architecture":std::env::consts::ARCH,"taskId":uuid::Uuid::parse_str(id).ok().map(|v|v.to_string()),"engineVersions":versions,"engineVersionsScope":"installed_at_report_time","captureIncomplete":self.diagnostic_error.load(Ordering::SeqCst),"retention":"每任务最多保留最近 200 条，全局最多 10000 条；旧记录可能已裁剪。升级前的尝试不补录。","privacy":"不含原始引擎输出、命令参数、URL、标题、文件路径或认证数据。未知输出已省略。","events":events}))
    }
    pub fn export_diagnostics(&self,id:&str)->Result<String,String> {
        let id=uuid::Uuid::parse_str(id).map_err(|_|"任务 ID 无效")?.to_string();
        let report=self.diagnostics(&id)?;
        let dir=self.data.join("logs");
        fs::create_dir_all(&dir).map_err(|_|"无法创建日志导出目录，请检查空间或权限")?;
        let filename=format!("flow-diagnostic-{}.json",uuid::Uuid::new_v4());
        let mut f=fs::OpenOptions::new().write(true).create_new(true).open(dir.join(&filename)).map_err(|_|"无法创建日志文件")?;
        f.write_all(serde_json::to_string_pretty(&report).map_err(|_|"无法生成诊断报告")?.as_bytes()).map_err(|_|"无法写入诊断文件，请检查磁盘空间")?;
        f.sync_all().map_err(|_|"无法保存诊断文件")?;
        // Remove only our UUID-named exports in this fixed directory; never user videos.
        let mut exports:Vec<_>=fs::read_dir(&dir).map_err(|_|"无法读取日志目录")?.flatten().filter(|e| {
            e.file_type().is_ok_and(|t|t.is_file()) && e.file_name().to_str().and_then(|s|s.strip_prefix("flow-diagnostic-")).and_then(|s|s.strip_suffix(".json")).is_some_and(|s|uuid::Uuid::parse_str(s).is_ok())
        }).collect();
        exports.sort_by_key(|e|e.metadata().and_then(|m|m.modified()).ok());
        let count=exports.len().saturating_sub(20);
        for e in exports.into_iter().take(count){if e.file_name()!=filename.as_str(){let _=fs::remove_file(e.path());}}
        Ok(filename)
    }
}
