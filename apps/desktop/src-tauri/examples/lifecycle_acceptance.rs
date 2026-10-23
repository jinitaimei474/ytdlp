use flow_video::service::Service;
use serde_json::json;
use std::{
    path::PathBuf,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
fn wait(s: &Service, id: &str, states: &[&str]) -> Result<serde_json::Value, String> {
    let start = Instant::now();
    loop {
        let j = s.get(id)?;
        if states.contains(&j["status"].as_str().unwrap_or("")) {
            return Ok(j);
        }
        if start.elapsed() > Duration::from_secs(90) {
            return Err(format!("timeout: {j}"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let bin = PathBuf::from(&a[1]);
    let data = PathBuf::from(&a[2]);
    std::fs::create_dir_all(data.join("videos"))?;
    let s = Service::new(data.clone(), bin, None)?;
    s.save_settings(
        json!({"downloadDir":data.join("videos"),"preset":"sourceBest","autoCaptureEnabled":false}),
    )?;
    let a = s.submit("http://127.0.0.1:18764/short", "sourceBest", true)?;
    let b = s.submit("http://127.0.0.1:18764/manifest.mpd", "sourceBest", true)?;
    let ja = wait(&s, &a, &["completed", "failed", "canceled"])?;
    let jb = wait(&s, &b, &["completed", "failed", "canceled"])?;
    assert_eq!(
        [&ja, &jb]
            .iter()
            .filter(|j| j["status"] == "completed")
            .count(),
        1,
        "short URL and full URL should merge: {ja} {jb}"
    );
    let completed = if ja["status"] == "completed" { ja } else { jb };
    println!("SHORT_LINK_DEDUP_OK");
    let slow = s.submit(
        "http://127.0.0.1:18764/slow/manifest.mpd",
        "sourceBest",
        true,
    )?;
    wait(&s, &slow, &["downloading"])?;
    s.action(&slow, "cancel")?;
    let start = Instant::now();
    while s.canceled.lock().unwrap().contains_key(&slow) {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(s.get(&slow)?["status"], "canceled");
    println!("CANCEL_JOIN_OK");
    s.action(&slow, "retry")?;
    wait(&s, &slow, &["downloading"])?;
    s.action(&slow, "cancel")?;
    println!("RETRY_REEXTRACT_OK");
    let old = PathBuf::from(completed["outputPath"].as_str().unwrap());
    let old_size = std::fs::metadata(&old)?.len();
    s.action(completed["id"].as_str().unwrap(), "redownload")?;
    let newer = s
        .jobs()?
        .into_iter()
        .find(|j| {
            j["id"] != completed["id"]
                && j["sourceUrl"] == completed["sourceUrl"]
                && j["status"] == "queued"
        })
        .ok_or("new task missing")?;
    let newer = wait(&s, newer["id"].as_str().unwrap(), &["completed", "failed"])?;
    assert_eq!(newer["status"], "completed");
    assert_ne!(newer["outputPath"], completed["outputPath"]);
    assert_eq!(std::fs::metadata(&old)?.len(), old_size);
    while s.running.load(Ordering::SeqCst) > 0 {
        std::thread::sleep(Duration::from_millis(100));
    }
    s.action(completed["id"].as_str().unwrap(), "remove")?;
    assert!(old.exists());
    println!("REDOWNLOAD_NO_OVERWRITE_AND_REMOVE_HISTORY_OK");
    std::fs::write(
        data.join("evidence.json"),
        serde_json::to_string_pretty(&s.jobs()?)?,
    )?;
    Ok(())
}
