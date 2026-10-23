//! Re-extracts a second URL for an already downloaded video without redownloading.
use flow_video::service::Service;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() != 4 {
        return Err("BIN DATA ALIAS_URL required".into());
    }
    let s = Service::new(PathBuf::from(&a[2]), PathBuf::from(&a[1]), None)?;
    let previous = s
        .jobs()?
        .into_iter()
        .find(|j| j["status"] == "completed")
        .ok_or("completed fixture required")?;
    let output = PathBuf::from(previous["outputPath"].as_str().unwrap());
    let size = std::fs::metadata(&output)?.len();
    let id = s.submit(&a[3], "sourceBest", false)?;
    let start = Instant::now();
    loop {
        let j = s.get(&id)?;
        if j["status"] == "failed" {
            return Err("alias extraction failed".into());
        }
        if j["status"] == "canceled" || id == previous["id"] {
            break;
        }
        if start.elapsed() > Duration::from_secs(60) {
            s.shutdown();
            return Err("timeout".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let notice = s.notice().ok_or("missing duplicate feedback")?;
    assert_eq!(notice["jobId"], previous["id"]);
    assert_eq!(notice["kind"], "completed_duplicate");
    assert_eq!(std::fs::metadata(output)?.len(), size);
    s.shutdown();
    println!("PASS real Bilibili alternate URL dedupe, existing file retained, visible feedback points to completed task");
    Ok(())
}
