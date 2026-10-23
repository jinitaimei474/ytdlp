//! Synthetic credentials only. Exercises the real GUI executable's stdio mode.
use flow_video::{
    auth::AuthStore,
    auth_host::{read_frame, write_frame, EXTENSION_ID},
};
use serde_json::{json, Value};
use std::{
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let exe = std::env::args().nth(1).ok_or("EXE required")?;
    let dir = tempfile::tempdir()?;
    let mut child = Command::new(exe)
        .arg(format!("chrome-extension://{}/", EXTENSION_ID.trim()))
        .env("LOCALAPPDATA", dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(Some(v)) = read_frame(&mut out) {
            if tx.send(v).is_err() {
                break;
            }
        }
    });
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(rx.recv_timeout(Duration::from_secs(15))?["type"], "refresh");
        let cookie = json!({"domain":".douyin.com","name":"TEST_ONLY","value":"SYNTHETIC_NOT_A_REAL_SESSION","path":"/","secure":true,"httpOnly":true,"hostOnly":false,"expirationDate":4102444800.0});
        let msg = json!({"v":1,"type":"sync","profile":"acceptance-test","site":"douyin","cookies":[cookie]});
        write_frame(&mut input, &msg)?;
        let receive = || -> Result<Value, Box<dyn std::error::Error>> {
            loop {
                let v = rx.recv_timeout(Duration::from_secs(15))?;
                if v["type"] != "refresh" {
                    return Ok(v);
                }
            }
        };
        assert_eq!(receive()?["type"], "ack");
        let data = dir.path().join("app.flowvideo.desktop");
        let store = AuthStore::open(&data)?;
        let status = store.status()?;
        assert_eq!(status["connected"], true);
        assert_ne!(status["sites"][3]["state"], "verified");
        let lease = store
            .lease("https://www.douyin.com/video/1")?
            .ok_or("missing lease")?;
        assert!(std::fs::read_to_string(lease.path())?.contains("SYNTHETIC_NOT_A_REAL_SESSION"));
        let p = lease.path().to_owned();
        drop(lease);
        assert!(!p.exists());
        for entry in std::fs::read_dir(data.join("auth"))? {
            let p = entry?.path();
            if p.is_file() {
                assert!(!std::fs::read(p)?
                    .windows(b"SYNTHETIC_NOT_A_REAL_SESSION".len())
                    .any(|w| w == b"SYNTHETIC_NOT_A_REAL_SESSION"));
            }
        }
        let mut invalid = msg.clone();
        invalid["profile"] = json!("other-profile");
        write_frame(&mut input, &invalid)?;
        assert_eq!(receive()?["type"], "error");
        store.control("douyin", "disable")?;
        write_frame(&mut input, &msg)?;
        assert_eq!(receive()?["type"], "ack");
        assert!(store.lease("https://www.douyin.com/video/1")?.is_none());
        store.control("all", "unpair")?;
        write_frame(&mut input, &msg)?;
        assert_eq!(receive()?["type"], "error");
        println!("PASS actual EXE pipes, origin framing, DPAPI storage, scoped lease cleanup, profile conflict, disable and unpair; synthetic credentials only");
        Ok(())
    })();
    drop(input);
    let _ = child.kill();
    let _ = child.wait();
    result
}
