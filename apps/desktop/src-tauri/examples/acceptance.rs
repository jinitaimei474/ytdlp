//! Uses the exact production service with an isolated data directory.
use flow_video::service::Service;
use serde_json::json;
use std::{
    path::PathBuf,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 4 {
        return Err("usage: acceptance BIN_DIR DATA_DIR URL".into());
    }
    let bin = PathBuf::from(&a[1]);
    let data = PathBuf::from(&a[2]);
    std::fs::create_dir_all(data.join("videos"))?;
    let s = Service::new(data.clone(), bin.clone(), None)?;
    s.save_settings(
        json!({"downloadDir":data.join("videos"),"preset":"sourceBest","autoCaptureEnabled":false}),
    )?;
    let id = s.submit(&a[3], "sourceBest", false)?;
    for _ in 0..10 {
        assert_eq!(s.submit(&a[3], "sourceBest", false)?, id)
    }
    let start = Instant::now();
    let mut last = String::new();
    loop {
        let j = s.get(&id)?;
        let status = j["status"].as_str().unwrap_or("");
        if status != last {
            println!("{status}");
            last = status.into()
        }
        if matches!(status, "failed" | "needs_input") {
            println!("{}", j);
            return Err("download failed".into());
        }
        if status == "completed" {
            std::fs::write(data.join("result.json"), serde_json::to_string_pretty(&j)?)?;
            let path = PathBuf::from(j["outputPath"].as_str().unwrap());
            assert!(path.is_file());
            println!("VERIFIED {}", j["selection"]);
            while s.running.load(Ordering::SeqCst) > 0 {
                std::thread::sleep(Duration::from_millis(100));
            }
            drop(s);
            let reopen = Service::new(data.clone(), bin, None)?;
            assert_eq!(reopen.get(&id)?["status"], "completed");
            assert!(path.is_file());
            println!("COLD_REOPEN_OK {}", path.display());
            break;
        }
        if start.elapsed() > Duration::from_secs(600) {
            s.action(&id, "cancel")?;
            return Err("timeout".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}
