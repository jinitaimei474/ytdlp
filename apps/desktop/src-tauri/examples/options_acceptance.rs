//! Production service with local self-authored media or a user-authorized public video.
use flow_video::service::Service;
use serde_json::json;
use std::{
    path::PathBuf,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
fn wait(
    s: &Service,
    id: &str,
    wanted: &str,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let start = Instant::now();
    let mut last = String::new();
    loop {
        let j = s.get(id)?;
        let status = j["status"].as_str().unwrap_or("");
        if status != last {
            println!("{status}");
            last = status.into()
        }
        if status == wanted {
            return Ok(j);
        }
        if matches!(status, "failed" | "needs_input") {
            return Err(format!("task failed: {}", j["error"]).into());
        }
        if start.elapsed() > Duration::from_secs(300) {
            s.shutdown();
            return Err("timeout".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() != 5 {
        return Err("BIN DATA URL good|bad|public|default-missing".into());
    }
    let data = PathBuf::from(&a[2]);
    let videos = data.join("videos");
    std::fs::create_dir_all(&videos)?;
    let s = Service::new(data.clone(), PathBuf::from(&a[1]), None)?;
    s.save_settings(json!({"downloadDir":videos,"preset":"sourceBest","autoCaptureEnabled":false,"defaultSubtitles":if a[4]=="default-missing"{"en"}else{"off"}}))?;
    let id = if a[4] == "default-missing" {
        s.submit(&a[3], "sourceBest", false)?
    } else {
        let id = s.prepare(&a[3], "sourceBest")?;
        let draft = wait(&s, &id, "awaiting_options")?;
        assert!(
            std::fs::read_dir(&videos)?.next().is_none(),
            "preview must not download media"
        );
        while s.running.load(Ordering::SeqCst) > 0 {
            std::thread::sleep(Duration::from_millis(30))
        }
        let subs: Vec<_> = draft["availableSubtitles"]
            .as_array()
            .unwrap()
            .iter()
            .take(1)
            .map(|t| json!({"language":t["language"],"automatic":t["automatic"]}))
            .collect();
        let preset = if a[4] == "public" {
            "cap720".to_string()
        } else {
            format!(
                "format:{}",
                draft["availableFormats"][0]["id"].as_str().unwrap()
            )
        };
        s.confirm(
            &id,
            &preset,
            json!({"description":true,"subtitles":subs}),
            videos.to_str().unwrap(),
        )?;
        id
    };
    let done = wait(&s, &id, "completed")?;
    s.shutdown();
    assert!(PathBuf::from(done["outputPath"].as_str().unwrap()).is_file());
    assert_eq!(done["selection"]["audio"], true);
    let extras = done["extraFiles"].as_array().unwrap();
    if a[4] == "good" {
        assert!(extras
            .iter()
            .any(|f| f["path"].as_str().unwrap().ends_with(".vtt")));
        let text = std::fs::read_to_string(
            extras
                .iter()
                .find(|f| f["path"].as_str().unwrap().ends_with(".vtt"))
                .unwrap()["path"]
                .as_str()
                .unwrap(),
        )?;
        assert!(text.contains("流光字幕验证"));
    }
    if a[4] == "bad" {
        assert!(extras.is_empty());
        assert!(!done["warnings"].as_array().unwrap().is_empty());
    }
    if a[4] == "default-missing" {
        assert!(
            !done["warnings"].as_array().unwrap().is_empty(),
            "missing requested default subtitles must be reported"
        );
    }
    if a[4] == "public" {
        let description = extras
            .iter()
            .find(|f| f["kind"] == "简介")
            .ok_or("description missing")?;
        assert!(std::fs::read_to_string(description["path"].as_str().unwrap())?.len() > 20);
    }
    std::fs::write(
        data.join("result.json"),
        serde_json::to_string_pretty(&done)?,
    )?;
    println!(
        "PASS {} {} extras={} warnings={}",
        a[4],
        done["selection"],
        extras.len(),
        done["warnings"]
    );
    let reopen = Service::new(data, PathBuf::from(&a[1]), None)?;
    assert_eq!(reopen.get(&id)?["options"], done["options"]);
    assert_eq!(reopen.get(&id)?["extraFiles"], done["extraFiles"]);
    println!("PASS cold reopen preserves options and sidecars");
    Ok(())
}
