//! Domain-scoped browser sessions. Values never enter IPC snapshots or logs.
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

pub const SITES: [&str; 4] = ["bilibili", "youtube", "pornhub", "douyin"];
pub const MAX_MESSAGE: usize = 512 * 1024;
const SESSION_AGE: u64 = 24 * 3600;
fn error(_: impl std::fmt::Display) -> String {
    "本地会话存储操作失败；未记录凭据内容".into()
}
fn now() -> u64 {
    crate::service::now()
}
pub fn domain_matches(host: &str, root: &str) -> bool {
    host == root || host.strip_suffix(root).is_some_and(|s| s.ends_with('.'))
}
fn root(site: &str) -> Result<&'static str, String> {
    match site {
        "bilibili" => Ok("bilibili.com"),
        "youtube" => Ok("youtube.com"),
        "pornhub" => Ok("pornhub.com"),
        "douyin" => Ok("douyin.com"),
        _ => Err("未知网站".into()),
    }
}
pub fn site_for_url(input: &str) -> Option<&'static str> {
    let u = url::Url::parse(input).ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    let h = u.host_str()?;
    SITES
        .into_iter()
        .find(|s| domain_matches(h, root(s).unwrap()))
        .or(match h {
            "b23.tv" => Some("bilibili"),
            "youtu.be" => Some("youtube"),
            _ => None,
        })
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cookie {
    pub domain: String,
    pub name: String,
    pub value: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub host_only: bool,
    pub expiration_date: Option<f64>,
}
pub fn validate_cookie(site: &str, c: &Cookie, at: u64) -> Result<(), String> {
    let host = c.domain.strip_prefix('.').unwrap_or(&c.domain);
    if !domain_matches(host, root(site)?)
        || host.len() > 253
        || host
            .bytes()
            .any(|b| !b.is_ascii_alphanumeric() && b != b'.' && b != b'-')
    {
        return Err("会话域超出所选网站".into());
    }
    if c.name.is_empty()
        || c.name.len() > 256
        || c.value.len() > 16384
        || c.path.len() > 2048
        || !c.path.starts_with('/')
        || c.name.contains(['=', ';'])
        || c.value.contains(';')
        || [&c.name, &c.value, &c.domain, &c.path]
            .iter()
            .any(|s| s.chars().any(char::is_control))
    {
        return Err("无效会话字段".into());
    }
    if c.expiration_date
        .is_some_and(|v| !v.is_finite() || v <= at as f64 || v > 253402300799.0)
    {
        return Err("会话已过期".into());
    }
    Ok(())
}
pub fn private_directory(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::{
            Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, SetFileSecurityW,
            DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
        },
    };
    fs::create_dir_all(path).map_err(error)?;
    let s: Vec<u16> = "D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;SY)"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let p: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let mut sd = std::ptr::null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            s.as_ptr(),
            1,
            &mut sd,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err("无法保护凭据目录权限".into());
        }
        let ok = SetFileSecurityW(
            p.as_ptr(),
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            sd,
        );
        LocalFree(sd);
        if ok == 0 {
            return Err("无法保护凭据目录权限".into());
        }
    }
    Ok(())
}
fn crypt(bytes: &[u8], decrypt: bool) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    unsafe {
        let mut out = std::mem::zeroed();
        let ok = if decrypt {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err("Windows 无法解密此用户的会话，请重新同步 Edge".into());
        }
        let result = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as _);
        Ok(result)
    }
}
pub struct AuthStore {
    db: Connection,
    dir: PathBuf,
}
pub struct CookieLease {
    path: PathBuf,
    pub site: String,
    pub revision: String,
}
impl CookieLease {
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn args(&self) -> Vec<String> {
        vec!["--cookies".into(), self.path.to_string_lossy().into_owned()]
    }
}
impl Drop for CookieLease {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
impl AuthStore {
    pub fn open(data: &Path) -> Result<Self, String> {
        let dir = data.join("auth");
        private_directory(&dir)?;
        let db = Connection::open(dir.join("sessions.sqlite3")).map_err(error)?;
        db.busy_timeout(Duration::from_secs(3)).map_err(error)?;
        db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS config(key TEXT PRIMARY KEY,value TEXT NOT NULL); CREATE TABLE IF NOT EXISTS sites(site TEXT PRIMARY KEY,enabled INTEGER NOT NULL DEFAULT 1,secret BLOB,revision TEXT NOT NULL DEFAULT '',synced INTEGER NOT NULL DEFAULT 0,verified INTEGER NOT NULL DEFAULT 0,state TEXT NOT NULL DEFAULT 'none');").map_err(error)?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS revoked(profile TEXT PRIMARY KEY); INSERT OR IGNORE INTO revoked SELECT value FROM config WHERE key='rejected';").map_err(error)?;
        for site in SITES {
            db.execute("INSERT OR IGNORE INTO sites(site) VALUES(?1)", [site])
                .map_err(error)?;
        }
        Ok(Self { db, dir })
    }
    pub fn receive(&self, profile: &str, site: &str, cookies: Vec<Cookie>) -> Result<(), String> {
        self.receive_snapshot(profile, site, cookies, "")
    }
    pub fn receive_snapshot(
        &self,
        profile: &str,
        site: &str,
        cookies: Vec<Cookie>,
        request: &str,
    ) -> Result<(), String> {
        root(site)?;
        if profile.is_empty()
            || profile.len() > 80
            || !profile
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err("无效浏览器资料标识".into());
        }
        if cookies.len() > 400 {
            return Err("单站点会话过大".into());
        }
        for c in &cookies {
            validate_cookie(site, c, now())?;
        }
        let clear = serde_json::to_vec(&cookies).map_err(error)?;
        if clear.len() > MAX_MESSAGE {
            return Err("单站点会话过大".into());
        }
        let encrypted = if cookies.is_empty() {
            None
        } else {
            Some(crypt(&clear, false)?)
        };
        let tx = self.db.unchecked_transaction().map_err(error)?;
        if tx
            .query_row(
                "SELECT value FROM config WHERE key='pairing_locked'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap_or_default()
            == "1"
        {
            return Err("已解除配对；请在扩展中点击重新配对".into());
        }
        let rejected: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM revoked WHERE profile=?1)",
                [profile],
                |r| r.get(0),
            )
            .map_err(error)?;
        if rejected {
            return Err("此资料已解除配对；请在扩展中点击重新配对".into());
        }
        tx.execute(
            "INSERT OR IGNORE INTO config VALUES('profile',?1)",
            [profile],
        )
        .map_err(error)?;
        let bound: String = tx
            .query_row("SELECT value FROM config WHERE key='profile'", [], |r| {
                r.get(0)
            })
            .map_err(error)?;
        if bound != profile {
            return Err("已连接其他 Edge 资料；请先解除配对".into());
        }
        tx.execute(
            "INSERT OR REPLACE INTO config VALUES('seen',?1)",
            [now().to_string()],
        )
        .map_err(error)?;
        let old: Option<Vec<u8>> = tx
            .query_row("SELECT secret FROM sites WHERE site=?1", [site], |r| {
                r.get(0)
            })
            .map_err(error)?;
        if old
            .as_ref()
            .and_then(|b| crypt(b, true).ok())
            .is_some_and(|b| b == clear)
        {
            tx.execute(
                "UPDATE sites SET synced=?2 WHERE site=?1 AND enabled=1",
                params![site, now() as i64],
            )
            .map_err(error)?;
        } else {
            tx.execute("UPDATE sites SET secret=?2,revision=?3,synced=?4,verified=0,state=?5 WHERE site=?1 AND enabled=1",params![site,encrypted,uuid::Uuid::new_v4().to_string(),now() as i64,if cookies.is_empty(){"none"}else{"detected"}]).map_err(error)?;
        }
        if !request.is_empty() && request.len() <= 80 {
            tx.execute(
                "INSERT OR REPLACE INTO config VALUES(?1,?2)",
                params![format!("ack:{site}"), request],
            )
            .map_err(error)?;
        }
        tx.commit().map_err(error)
    }
    pub fn pair(&self, profile: &str) -> Result<(), String> {
        if profile.is_empty()
            || profile.len() > 80
            || !profile
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err("无效资料标识".into());
        }
        let tx = self.db.unchecked_transaction().map_err(error)?;
        let existing: String = tx
            .query_row("SELECT value FROM config WHERE key='profile'", [], |r| {
                r.get(0)
            })
            .unwrap_or_default();
        if !existing.is_empty() && existing != profile {
            return Err("请先在流光解除旧资料配对".into());
        }
        let revoked: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM revoked WHERE profile=?1)",
                [profile],
                |r| r.get(0),
            )
            .map_err(error)?;
        if revoked {
            return Err("旧资料已撤销，请使用扩展中的重新配对生成新标识".into());
        }
        tx.execute(
            "INSERT OR REPLACE INTO config VALUES('profile',?1)",
            [profile],
        )
        .map_err(error)?;
        tx.execute("DELETE FROM config WHERE key='pairing_locked'", [])
            .map_err(error)?;
        tx.commit().map_err(error)
    }
    pub fn status(&self) -> Result<Value, String> {
        self.status_at(now())
    }
    pub fn status_at(&self, at: u64) -> Result<Value, String> {
        let seen: u64 = self
            .db
            .query_row("SELECT value FROM config WHERE key='seen'", [], |r| {
                r.get::<_, String>(0)
            })
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let rows = self
            .db
            .prepare("SELECT site,enabled,secret,synced,verified,state FROM sites ORDER BY rowid")
            .map_err(error)?
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, Option<Vec<u8>>>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })
            .map_err(error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(error)?;
        let mut sites = Vec::new();
        for (site, enabled, secret, synced, verified, state) in rows {
            let cookies: Vec<Cookie> = match &secret {
                Some(bytes) => serde_json::from_slice(&crypt(bytes, true)?).map_err(error)?,
                None => vec![],
            };
            let valid = cookies
                .iter()
                .filter(|c| validate_cookie(&site, c, at).is_ok())
                .count();
            let has = valid > 0;
            let state = if !enabled {
                "disabled"
            } else if secret.is_some() && !has {
                "expired"
            } else if at.saturating_sub(synced as u64) > SESSION_AGE && has {
                "stale"
            } else if state == "verified"
                && (at.saturating_sub(verified as u64) > 600 || valid < cookies.len())
            {
                "detected"
            } else {
                &state
            };
            sites.push(json!({"site":site,"enabled":enabled,"hasSession":has,"synced":synced,"verified":verified,"state":state}));
        }
        Ok(json!({"connected":seen>0&&at.saturating_sub(seen)<90,"lastSeen":seen,"sites":sites}))
    }
    pub fn control(&self, site: &str, action: &str) -> Result<(), String> {
        if action == "unpair" && site == "all" {
            self.db.execute_batch("BEGIN IMMEDIATE; INSERT OR IGNORE INTO revoked SELECT value FROM config WHERE key='profile'; DELETE FROM config; INSERT INTO config VALUES('pairing_locked','1'); UPDATE sites SET secret=NULL,revision='',synced=0,verified=0,state='none'; COMMIT;").map_err(error)?;
            return Ok(());
        }
        root(site)?;
        match action {
            "enable" => {
                self.db
                    .execute("UPDATE sites SET enabled=1 WHERE site=?1", [site])
                    .map_err(error)?;
                self.request_refresh()?;
            }
            "disable" | "clear" => {
                self.db.execute("UPDATE sites SET enabled=0,secret=NULL,revision='',synced=0,verified=0,state='none' WHERE site=?1",[site]).map_err(error)?;
            }
            "refresh" => {
                self.request_refresh()?;
            }
            _ => return Err("未知会话操作".into()),
        }
        Ok(())
    }
    pub fn request_refresh(&self) -> Result<String, String> {
        let token = uuid::Uuid::new_v4().to_string();
        self.db
            .execute(
                "INSERT OR REPLACE INTO config VALUES('refresh',?1)",
                [&token],
            )
            .map_err(error)?;
        Ok(token)
    }
    pub fn refresh_received(&self, site: &str, request: &str) -> Result<bool, String> {
        root(site)?;
        let ack: String = self
            .db
            .query_row(
                "SELECT value FROM config WHERE key=?1",
                [format!("ack:{site}")],
                |r| r.get(0),
            )
            .unwrap_or_default();
        Ok(!request.is_empty() && ack == request)
    }
    pub fn refresh_token(&self) -> String {
        self.db
            .query_row("SELECT value FROM config WHERE key='refresh'", [], |r| {
                r.get(0)
            })
            .unwrap_or_default()
    }
    pub fn enabled_sites(&self) -> Result<Vec<String>, String> {
        Ok(self
            .db
            .prepare("SELECT site FROM sites WHERE enabled=1")
            .map_err(error)?
            .query_map([], |r| r.get(0))
            .map_err(error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(error)?)
    }
    fn session(&self, site: &str) -> Result<Option<(Vec<Cookie>, String)>, String> {
        root(site)?;
        let row=self.db.query_row("SELECT secret,revision,synced FROM sites WHERE site=?1 AND enabled=1 AND secret IS NOT NULL",[site],|r|Ok((r.get::<_,Vec<u8>>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?))).optional().map_err(error)?;
        let Some((bytes, revision, synced)) = row else {
            return Ok(None);
        };
        if now().saturating_sub(synced as u64) > SESSION_AGE {
            return Err(
                "浏览器会话超过 24 小时未同步；请打开 Edge 并刷新连接，或关闭该站登录使用匿名模式"
                    .into(),
            );
        }
        let cookies: Vec<Cookie> = serde_json::from_slice(&crypt(&bytes, true)?).map_err(error)?;
        Ok(Some((
            cookies
                .into_iter()
                .filter(|c| validate_cookie(site, c, now()).is_ok())
                .collect(),
            revision,
        )))
    }
    pub fn lease(&self, url: &str) -> Result<Option<CookieLease>, String> {
        let Some(site) = site_for_url(url) else {
            return Ok(None);
        };
        let Some((cookies, revision)) = self.session(site)? else {
            return Ok(None);
        };
        if cookies.is_empty() {
            return Ok(None);
        };
        let dir = self.dir.join("tasks");
        private_directory(&dir)?;
        let path = dir.join(format!("{}.txt", uuid::Uuid::new_v4()));
        let lease = CookieLease {
            path,
            site: site.into(),
            revision,
        };
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lease.path)
            .map_err(error)?;
        writeln!(file, "# Netscape HTTP Cookie File").map_err(error)?;
        for c in cookies {
            writeln!(
                file,
                "{}{}\t{}\t{}\t{}\t{}\t{}\t{}",
                if c.http_only { "#HttpOnly_" } else { "" },
                c.domain,
                if c.host_only { "FALSE" } else { "TRUE" },
                c.path,
                if c.secure { "TRUE" } else { "FALSE" },
                c.expiration_date.unwrap_or(0.) as u64,
                c.name,
                c.value
            )
            .map_err(error)?;
        }
        file.flush().map_err(error)?;
        Ok(Some(lease))
    }
    pub fn cleanup_tasks(&self) -> Result<(), String> {
        let dir = self.dir.join("tasks");
        if dir.is_dir() {
            for e in fs::read_dir(&dir).map_err(error)? {
                let p = e.map_err(error)?.path();
                if p.extension().is_some_and(|x| x == "txt") && p.is_file() {
                    fs::remove_file(p).map_err(error)?;
                }
            }
        }
        Ok(())
    }
    pub fn record_verification(
        &self,
        site: &str,
        revision: &str,
        state: &str,
    ) -> Result<(), String> {
        if !["verified", "signed_out", "blocked", "unverified"].contains(&state) {
            return Err("无效核验结果".into());
        }
        self.db
            .execute(
                "UPDATE sites SET state=?3,verified=?4 WHERE site=?1 AND revision=?2 AND enabled=1",
                params![site, revision, state, now() as i64],
            )
            .map_err(error)?;
        Ok(())
    }
    pub fn verify(&self, site: &str) -> Result<(), String> {
        let Some((cookies, revision)) = self.session(site)? else {
            return Ok(());
        };
        let endpoint = match site {
            "bilibili" => "https://api.bilibili.com/x/web-interface/nav",
            "youtube" => "https://www.youtube.com/",
            "pornhub" => "https://www.pornhub.com/login",
            "douyin" => return self.record_verification(site, &revision, "unverified"),
            _ => return Err("未知网站".into()),
        };
        let url = url::Url::parse(endpoint).unwrap();
        let header = cookies
            .iter()
            .filter(|c| {
                let host = c.domain.trim_start_matches('.');
                (if c.host_only {
                    url.host_str() == Some(host)
                } else {
                    domain_matches(url.host_str().unwrap(), host)
                }) && url.path().starts_with(&c.path)
            })
            .map(|c| format!("{}={}", c.name, c.value))
            .collect::<Vec<_>>()
            .join("; ");
        // Never follow a redirect carrying a manually attached Cookie header.
        let result = (|| -> Result<String, ()> {
            use std::io::Read;
            let client = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(15))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| ())?;
            let response = client
                .get(endpoint)
                .header("Cookie", header)
                .header("User-Agent", "Mozilla/5.0")
                .send()
                .map_err(|_| ())?;
            if !response.status().is_success() {
                return Err(());
            }
            let mut body = String::new();
            response
                .take(2 * 1024 * 1024)
                .read_to_string(&mut body)
                .map_err(|_| ())?;
            Ok(body)
        })();
        let state = result
            .map(|s| classify_verification(site, &s))
            .unwrap_or("blocked");
        self.record_verification(site, &revision, state)
    }
}
pub fn classify_verification(site: &str, body: &str) -> &'static str {
    match site {
        "bilibili" => {
            let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
            if v["code"] == 0 && v["data"]["isLogin"] == true {
                "verified"
            } else if v["code"] == -101 || (v["code"] == 0 && v["data"]["isLogin"] == false) {
                "signed_out"
            } else {
                "unverified"
            }
        }
        "youtube" => {
            let compact = body.replace([' ', '\n', '\r', '\t'], "");
            if compact.contains("\"LOGGED_IN\":true") {
                "verified"
            } else if compact.contains("\"LOGGED_IN\":false") {
                "signed_out"
            } else {
                "unverified"
            }
        }
        "pornhub" => {
            if body.contains("id=\"profileMenuDropdown\"")
                || body.contains("class=\"ph-icon-logout\"")
            {
                "verified"
            } else {
                "unverified"
            }
        }
        _ => "unverified",
    }
}
