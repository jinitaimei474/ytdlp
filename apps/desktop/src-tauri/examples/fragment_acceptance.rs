//! Real engines + production queue; requires the original HLS fixture server.
use flow_video::service::Service;
use serde_json::{json, Value};
use std::{path::PathBuf, sync::atomic::Ordering, time::{Duration,Instant}};
fn media_ok(job:&Value) {
    assert_eq!(job["status"],"completed");
    assert!(PathBuf::from(job["outputPath"].as_str().unwrap()).is_file());
    let media=&job["verifiedMedia"];
    let duration=media["format"]["duration"].as_str().unwrap().parse::<f64>().unwrap();
    assert!((duration-48.0).abs()<0.2,"incomplete duration: {duration}");
    let streams=media["streams"].as_array().unwrap();
    assert!(streams.iter().any(|s|s["codec_type"]=="video"&&s["width"]==640&&s["height"]==360));
    assert!(streams.iter().any(|s|s["codec_type"]=="audio"));
}
fn main()->Result<(),Box<dyn std::error::Error>>{
    let a:Vec<_>=std::env::args().collect();
    let data=PathBuf::from(a.get(2).ok_or("BIN DATA required")?);
    let videos=data.join("videos");std::fs::create_dir_all(&videos)?;
    let s=Service::new(data.clone(),PathBuf::from(&a[1]),None)?;
    s.save_settings(json!({"downloadDir":videos,"preset":"sourceBest","autoCaptureEnabled":false}))?;
    let mut ids=vec![];
    for i in 1..=3{ids.push(s.submit(&format!("http://127.0.0.1:18422/queue-{i}/manifest.m3u8"),"sourceBest",false)?);}
    let start=Instant::now();let mut max_running=0;let mut overlapped=false;
    loop {
        let running=s.running.load(Ordering::SeqCst);max_running=max_running.max(running);assert!(running<=2,"queue exceeded two slots");
        let jobs=s.jobs()?;
        assert!(!jobs.iter().any(|j|j["status"]=="failed"),"queue failed: {jobs:?}");
        if jobs.iter().filter(|j|j["status"]=="downloading").count()==2{overlapped=true;}
        if jobs.iter().filter(|j|j["status"]=="completed").count()==3{break;}
        if start.elapsed()>Duration::from_secs(180){s.shutdown();return Err("queue timeout".into());}
        std::thread::sleep(Duration::from_millis(20));
    }
    for id in &ids{media_ok(&s.get(id)?);}
    assert_eq!(max_running,2);assert!(overlapped,"two downloads never overlapped");
    println!("PASS three real downloads; max queue slots=2; two downloads overlapped; all media complete");
    let id=s.submit("http://127.0.0.1:18422/cancel-case/manifest.m3u8","sourceBest",false)?;
    let start=Instant::now();
    loop {
        let j=s.get(&id)?;
        if j["status"]=="downloading"&&j["progress"]["downloaded_bytes"].as_u64().unwrap_or(0)>0{break;}
        if j["status"]=="failed"||start.elapsed()>Duration::from_secs(60){s.shutdown();return Err("cancel setup failed".into());}
        std::thread::sleep(Duration::from_millis(30));
    }
    let cancel_start=Instant::now();s.action(&id,"cancel")?;
    while s.canceled.lock().unwrap().contains_key(&id){
        if cancel_start.elapsed()>Duration::from_secs(5){s.shutdown();return Err("cancel did not stop worker".into());}
        std::thread::sleep(Duration::from_millis(20));
    }
    let cancel_ms=cancel_start.elapsed().as_millis();
    assert_eq!(s.get(&id)?["status"],"canceled");assert!(s.get(&id)?["outputPath"].is_null());
    s.action(&id,"retry")?;let start=Instant::now();
    loop{let j=s.get(&id)?;if j["status"]=="completed"{media_ok(&j);break;}if j["status"]=="failed"||start.elapsed()>Duration::from_secs(90){s.shutdown();return Err("retry failed".into());}std::thread::sleep(Duration::from_millis(30));}
    assert_eq!(s.get(&id)?["attempt"],2);s.shutdown();
    let stats:Value=reqwest::blocking::get("http://127.0.0.1:18422/stats")?.json()?;
    for i in 1..=3{assert_eq!(stats[format!("queue-{i}")]["peak"],4);assert_eq!(stats[format!("queue-{i}")]["finished"],48);}
    std::fs::write(data.join("result.json"),serde_json::to_string_pretty(&json!({"maxQueueSlots":max_running,"twoDownloadsOverlapped":overlapped,"cancelMs":cancel_ms,"retryAttempt":2,"allMediaValidated":true,"server":stats}))?)?;
    println!("PASS fragment peak=4 per task; cancel {cancel_ms}ms; retry completes 48s audio+video");
    Ok(())
}
