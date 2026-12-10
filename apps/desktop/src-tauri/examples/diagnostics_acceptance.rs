//! Local-only acceptance. Generated sample, synthetic HTTP failures, production Service.
use flow_video::service::Service;
use serde_json::{json,Value};
use std::{io::{Read,Write},net::TcpListener,path::PathBuf,sync::{Arc,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};

fn wait(s:&Arc<Service>,id:&str)->Value {
    let start=Instant::now();
    loop {
        let j=s.get(id).unwrap();
        if matches!(j["status"].as_str(),Some("failed"|"completed"|"needs_input")) && !s.canceled.lock().unwrap().contains_key(id){return j}
        assert!(start.elapsed()<Duration::from_secs(100),"acceptance timeout");
        std::thread::sleep(Duration::from_millis(30));
    }
}
fn main()->Result<(),Box<dyn std::error::Error>> {
    let args:Vec<_>=std::env::args().collect();
    let bin=PathBuf::from(args.get(1).ok_or("BIN DATA SAMPLE required")?);
    let root=PathBuf::from(&args[2]);
    std::fs::create_dir_all(root.join("videos"))?;
    assert!(!root.join("history.sqlite3").exists(),"Use fresh isolated data directory");
    let s=Service::new(root.clone(),bin,None)?;
    s.save_settings(json!({"downloadDir":root.join("videos"),"preset":"sourceBest","autoCaptureEnabled":false}))?;
    let bytes=std::fs::read(&args[3])?;
    let listener=TcpListener::bind("127.0.0.1:0")?;
    let addr=listener.local_addr()?;
    let stop=Arc::new(AtomicBool::new(false));let fail=Arc::new(AtomicBool::new(true));
    let stopping=stop.clone();let fail_media=fail.clone();let service=s.clone();
    listener.set_nonblocking(true)?;
    let server=std::thread::spawn(move||{
        while !stopping.load(Ordering::SeqCst) {
            let (mut stream,_)=match listener.accept(){Ok(v)=>v,Err(_)=>{std::thread::sleep(Duration::from_millis(10));continue}};
            stream.set_nonblocking(false).unwrap(); // Windows accepted sockets inherit listener mode.
            let _=stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf=Vec::new();
            while !buf.windows(4).any(|w|w==b"\r\n\r\n") && buf.len()<65536 {
                let mut chunk=[0u8;4096];
                match stream.read(&mut chunk){Ok(0)|Err(_)=>break,Ok(n)=>buf.extend_from_slice(&chunk[..n])}
            }
            let req=String::from_utf8_lossy(&buf);let head=req.starts_with("HEAD ");
            if !req.contains("\r\n\r\n"){continue}
            let path=req.split_whitespace().nth(1).unwrap_or("");
            std::thread::sleep(Duration::from_millis(180)); // Let structured before_dl reach Service.
            let downloading=service.jobs().unwrap().iter().any(|j|j["diagnosticStage"]=="download");
            let code=if path.contains("extract-fail"){403}else if path.contains("media-fail")&&downloading&&fail_media.load(Ordering::SeqCst){474}else{200};
            println!("fixture request: {} {} => {code}",if head{"HEAD"}else{"GET"},path.split('?').next().unwrap_or(""));
            let body=if code!=200 {b"PRIVATE_RESPONSE Cookie: SHOULD_NOT_EXPORT".to_vec()}else if path.contains("invalid"){b"not a valid media stream".to_vec()}else{bytes.clone()};
            let header=format!("HTTP/1.1 {code} {}\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nConnection: close\r\nX-Test-Token: SHOULD_NOT_EXPORT\r\n\r\n",if code==200{"OK"}else{"Client Error"},body.len());
            let _=stream.write_all(header.as_bytes());if !head{let _=stream.write_all(&body);}
        }
    });
    let mut reports=Vec::new();
    for (name,stage,http) in [("extract-fail","extract",403),("media-fail","download",474),("invalid","probe",0)] {
        let ext=if name=="extract-fail"{"html"}else{"mp4"};
        let id=s.submit(&format!("http://{addr}/{name}.{ext}?token=SHOULD_NOT_EXPORT"),"sourceBest",false)?;
        let j=wait(&s,&id);assert_eq!(j["status"],"failed","case {name}: {}",j["error"]);
        let report=s.diagnostics(&id)?;
        let events=report["events"].as_array().unwrap();
        assert!(events.iter().any(|e|e["stage"]==stage&&e["kind"]=="failed"),"missing failure stage {stage}: error={} {report}",j["error"]);
        assert!(events.iter().any(|e|e["kind"]=="process_exit"&&e["exitCode"].as_i64().is_some_and(|v|v!=0)),"missing real exit");
        if http!=0{assert!(events.iter().any(|e|e["reason"]["http_status"]==http),"missing HTTP {http}");}
        for secret in ["SHOULD_NOT_EXPORT","PRIVATE_RESPONSE","127.0.0.1","token=",".mp4"]{assert!(!report.to_string().contains(secret));}
        println!("PASS {name}: stage={stage}, HTTP={http}, process exit captured, no sensitive payload");
        reports.push(report);
        if name=="media-fail" {
            fail.store(false,Ordering::SeqCst);s.action(&id,"retry")?;
            let job=wait(&s,&id);assert_eq!(job["status"],"completed","retry: {}",job["error"]);
            assert_eq!(job["attempt"],2);
            assert!(job["verifiedMedia"]["streams"].as_array().unwrap().iter().any(|v|v["codec_type"]=="video"));
            assert!(job["verifiedMedia"]["streams"].as_array().unwrap().iter().any(|v|v["codec_type"]=="audio"));
            let report=s.diagnostics(&id)?;
            for stage in ["extract","download_extract","download","merge","final_file","probe","validate_media","publish","completed"] {
                assert!(report["events"].as_array().unwrap().iter().any(|e|e["attempt"]==2&&e["stage"]==stage),"missing retry stage {stage}");
            }
            s.export_diagnostics(&id)?;reports.push(report);
            println!("PASS retry: attempt 2 completed, audio/video verified, both attempts retained, exported");
        }
    }
    s.shutdown();stop.store(true,Ordering::SeqCst);server.join().unwrap();
    std::fs::write(root.join("acceptance.json"),serde_json::to_string_pretty(&reports)?)?;
    Ok(())
}
