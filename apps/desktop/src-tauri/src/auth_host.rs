//! Edge native messaging protocol. No browser data goes to stdout except status.
use crate::auth::{AuthStore, Cookie, MAX_MESSAGE};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};
pub const EXTENSION_ID: &str = include_str!("../resources/extension-id.txt");
pub fn allowed_origin(origin: &str) -> bool {
    origin == format!("chrome-extension://{}/", EXTENSION_ID.trim())
}
pub fn read_frame(reader: &mut impl Read) -> Result<Option<Value>, String> {
    let mut size = [0; 4];
    match reader.read_exact(&mut size) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(_) => return Err("无法读取本机消息".into()),
    };
    let size = u32::from_le_bytes(size) as usize;
    if size == 0 || size > MAX_MESSAGE {
        return Err("消息大小超出限制".into());
    }
    let mut bytes = vec![0; size];
    reader.read_exact(&mut bytes).map_err(|_| "消息被截断")?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| "消息格式无效".into())
}
pub fn write_frame(out: &mut impl Write, v: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec(v).map_err(|_| "回复无效")?;
    out.write_all(&(bytes.len() as u32).to_le_bytes())
        .and_then(|_| out.write_all(&bytes))
        .and_then(|_| out.flush())
        .map_err(|_| "Edge 连接已关闭".into())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SyncMessage {
    v: u32,
    #[serde(rename = "type")]
    kind: String,
    profile: String,
    site: String,
    cookies: Vec<Cookie>,
    #[serde(default)]
    request: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairMessage {
    v: u32,
    #[serde(rename = "type")]
    kind: String,
    profile: String,
}
pub fn handle(store: &AuthStore, value: Value) -> Result<(), String> {
    if value["type"] == "pair" {
        let m: PairMessage = serde_json::from_value(value).map_err(|_| "配对消息无效")?;
        if m.v != 1 || m.kind != "pair" {
            return Err("配对协议不支持".into());
        }
        return store.pair(&m.profile);
    }
    let m: SyncMessage = serde_json::from_value(value).map_err(|_| "消息字段无效")?;
    if m.v != 1 || m.kind != "sync" {
        return Err("不支持的消息类型".into());
    }
    store.receive_snapshot(&m.profile, &m.site, m.cookies, &m.request)
}
pub fn run_at(origin: &str, data: &Path) -> Result<(), String> {
    if !allowed_origin(origin) {
        return Err("扩展来源未获允许".into());
    }
    let store = AuthStore::open(data)?;
    let (tx, rx) = mpsc::sync_channel(8);
    std::thread::spawn(move || {
        let input = std::io::stdin();
        let mut r = input.lock();
        loop {
            match read_frame(&mut r) {
                Ok(Some(v)) => {
                    if tx.send(Ok(v)).is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    break;
                }
            }
        }
    });
    let out = std::io::stdout();
    let mut out = out.lock();
    let mut refreshed = Instant::now();
    let mut token = store.refresh_token();
    let mut enabled = store.enabled_sites()?;
    let mut checked = std::collections::HashMap::<String, Instant>::new();
    write_frame(
        &mut out,
        &json!({"type":"refresh","sites":enabled,"request":token}),
    )?;
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Ok(v)) => {
                let site = v["site"].as_str().unwrap_or("").to_string();
                match handle(&store, v) {
                    Ok(()) => {
                        write_frame(&mut out, &json!({"type":"ack"}))?;
                        if checked
                            .get(&site)
                            .is_none_or(|t| t.elapsed() > Duration::from_secs(120))
                        {
                            checked.insert(site.clone(), Instant::now());
                            let dir = data.to_path_buf();
                            std::thread::spawn(move || {
                                if let Ok(s) = AuthStore::open(&dir) {
                                    let _ = s.verify(&site);
                                }
                            });
                        }
                    }
                    Err(e) => write_frame(&mut out, &json!({"type":"error","message":e}))?,
                }
            }
            Ok(Err(e)) => {
                write_frame(&mut out, &json!({"type":"error","message":e}))?;
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let new = store.refresh_token();
        let sites = store.enabled_sites()?;
        if token != new || enabled != sites || refreshed.elapsed() > Duration::from_secs(30) {
            token = new;
            enabled = sites;
            refreshed = Instant::now();
            write_frame(
                &mut out,
                &json!({"type":"refresh","sites":enabled,"request":token}),
            )?;
        }
    }
    Ok(())
}
pub fn run(origin: &str) -> Result<(), String> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("用户目录不可用")?;
    run_at(origin, &Path::new(&local).join("app.flowvideo.desktop"))
}
