use flow_video::{diagnostics::{classify, Stage}, service::Service};
use serde_json::json;

#[test]
fn safe_http_reason_preserves_code_without_secrets() {
    let c=classify("ERROR: HTTP Error 474: Client Error https://user:password@example.com/private?token=secret Cookie: secret");
    assert_eq!(c.http_status,Some(474));
    let text=serde_json::to_string(&c).unwrap();
    for secret in ["password","example.com","token=","Cookie:","private","secret"] {assert!(!text.contains(secret),"{text}");}
    assert_eq!(c.code,"http_error");
}

#[test]
fn arbitrary_engine_text_never_enters_log() {
    for raw in ["C:\\Users\\Alice\\secret title.mp4", "Authorization: Basic abcdef", "Set-Cookie: SID=abcdef", "{\"access_token\":\"abcdef\"}", "//private.example/video?q=abcdef", "alice@example.com", "Secret title 中文视频简介"] {
        let c=classify(raw);
        assert_eq!(c.code,"unclassified");
        assert!(!serde_json::to_string(&c).unwrap().contains(raw));
    }
    assert_eq!(classify("HTTP Error 403: Forbidden").http_status,Some(403));
    assert_eq!(classify("HTTP Error 4039 secret").http_status,None);
    assert_eq!(classify("No space left on device").code,"disk_full");
    assert_eq!(classify("Permission denied").code,"permission_denied");
    assert_eq!(classify("操作超时，请检查网络后重试").code,"timeout");
}

#[test]
fn diagnostics_survive_restart_and_export_no_job_metadata() {
    let temp=tempfile::tempdir().unwrap();
    let id=uuid::Uuid::new_v4().to_string();
    let s=Service::new(temp.path().into(),temp.path().into(),None).unwrap();
    s.put(&json!({"id":id,"attempt":2,"status":"downloading","sourceUrl":"https://private.example/?token=SECRET","title":"PRIVATE_TITLE","outputPath":"C:/Users/PRIVATE_NAME/video.mp4"})).unwrap();
    s.diagnostic_stage(&id,Stage::Download).unwrap();
    s.diagnostic_failure(&id,"ERROR: HTTP Error 474: Client Error").unwrap();
    let report=s.diagnostics(&id).unwrap();
    assert!(report.to_string().contains("474"));
    for secret in ["PRIVATE","SECRET","private.example"] {assert!(!report.to_string().contains(secret));}
    drop(s);
    let s=Service::new(temp.path().into(),temp.path().into(),None).unwrap();
    let report=s.diagnostics(&id).unwrap();
    assert!(report.to_string().contains("interrupted"));
    assert!(report["events"].as_array().unwrap().iter().any(|e|e["attempt"]==2&&e["stage"]=="download"));
    let filename=s.export_diagnostics(&id).unwrap();
    let bytes=std::fs::read_to_string(temp.path().join("logs").join(&filename)).unwrap();
    for secret in ["PRIVATE","SECRET","private.example"] {assert!(!bytes.contains(secret));}
    assert_ne!(filename,s.export_diagnostics(&id).unwrap());
    s.action(&id,"remove").unwrap();
    assert_eq!(s.db.lock().unwrap().query_row("SELECT count(*) FROM diagnostic_events",[],|r|r.get::<_,i64>(0)).unwrap(),0);
}

#[test]
fn per_job_retention_is_bounded_and_invalid_ids_cannot_export() {
    let temp=tempfile::tempdir().unwrap();
    let s=Service::new(temp.path().into(),temp.path().into(),None).unwrap();
    let id=uuid::Uuid::new_v4().to_string();
    s.put(&json!({"id":id,"status":"failed","attempt":1})).unwrap();
    for _ in 0..215{s.diagnostic_stage(&id,Stage::Download).unwrap();}
    assert_eq!(s.diagnostics(&id).unwrap()["events"].as_array().unwrap().len(),200);
    assert!(s.export_diagnostics("../other").is_err());
    for _ in 0..22{s.export_diagnostics(&id).unwrap();}
    std::fs::write(temp.path().join("logs/keep-user-notes.txt"),b"keep").unwrap();
    s.export_diagnostics(&id).unwrap();
    assert_eq!(std::fs::read_dir(temp.path().join("logs")).unwrap().count(),21);
    assert!(temp.path().join("logs/keep-user-notes.txt").exists());
}

#[test]
fn global_retention_and_logging_failure_are_explicit() {
    let temp=tempfile::tempdir().unwrap();let id=uuid::Uuid::new_v4().to_string();
    let s=Service::new(temp.path().into(),temp.path().into(),None).unwrap();
    s.put(&json!({"id":id,"status":"failed","attempt":1})).unwrap();
    {
        let db=s.db.lock().unwrap();
        db.execute("WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<10020) INSERT INTO diagnostic_events(job_id,body) SELECT 'other-'||x,'{}' FROM n",[]).unwrap();
    }
    s.diagnostic_stage(&id,Stage::Download).unwrap();
    assert_eq!(s.db.lock().unwrap().query_row("SELECT count(*) FROM diagnostic_events",[],|r|r.get::<_,i64>(0)).unwrap(),10000);
    s.db.lock().unwrap().execute("DROP TABLE diagnostic_events",[]).unwrap();
    assert!(s.diagnostic_stage(&id,Stage::Download).is_err());
    assert!(s.diagnostics(&id).is_err());
    assert!(s.get(&id).is_ok(),"logging failure must not remove job");
}

#[test]
fn observed_process_reports_real_exit_and_redacts_stderr() {
    use flow_video::{process,diagnostics::ProcessEvent};
    let mut events=Vec::new();
    let result=process::run_observed(&std::env::current_exe().unwrap(),&["--ignored".into(),"--exact".into(),"diagnostic_error_child".into(),"--nocapture".into()],std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),std::time::Duration::from_secs(10),|_|{},|e|events.push(e));
    assert!(result.is_err());
    assert!(events.iter().any(|e|matches!(e,ProcessEvent::Finished{exit_code:Some(7),cause:Some(c),..} if c.http_status==Some(474))));
    let debug=format!("{events:?}");
    for secret in ["SECRET","PRIVATE_NAME","private.example"] {assert!(!debug.contains(secret));}
}

#[test]
fn terminal_failure_wins_over_warning_and_survives_redaction() {
    use flow_video::{process,diagnostics::Engine};
    let temp=tempfile::tempdir().unwrap();let id=uuid::Uuid::new_v4().to_string();
    let s=Service::new(temp.path().into(),temp.path().into(),None).unwrap();
    s.put(&json!({"id":id,"status":"downloading","attempt":1})).unwrap();
    for (child,code) in [("diagnostic_warning_child","disk_full"),("diagnostic_error_child","http_error")] {
        s.diagnostic_stage(&id,Stage::Download).unwrap();
        let error=process::run_observed(&std::env::current_exe().unwrap(),&["--ignored".into(),"--exact".into(),child.into(),"--nocapture".into()],std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),std::time::Duration::from_secs(10),|_|{},|e|s.diagnostic_process(&id,Engine::YtDlp,e)).unwrap_err();
        s.diagnostic_failure(&id,&error).unwrap();
        let report=s.diagnostics(&id).unwrap();let events=report["events"].as_array().unwrap();
        assert_eq!(events.last().unwrap()["reason"]["code"],code);
        assert_eq!(events.iter().rev().find(|e|e["kind"]=="process_exit").unwrap()["reason"]["code"],code);
    }
}
#[test]
fn incomplete_capture_is_visible_after_restart() {
    use flow_video::diagnostics::{Engine,ProcessEvent};
    let temp=tempfile::tempdir().unwrap();let id=uuid::Uuid::new_v4().to_string();
    let s=Service::new(temp.path().into(),temp.path().into(),None).unwrap();
    s.put(&json!({"id":id,"status":"failed","attempt":1})).unwrap();
    s.db.lock().unwrap().execute("DROP TABLE diagnostic_events",[]).unwrap();
    s.diagnostic_process(&id,Engine::YtDlp,ProcessEvent::Started);
    drop(s);
    let s=Service::new(temp.path().into(),temp.path().into(),None).unwrap();
    assert_eq!(s.diagnostics(&id).unwrap()["captureIncomplete"],true);
}

#[test]
fn observed_timeout_cancel_and_missing_binary_are_distinct() {
    use flow_video::{process,diagnostics::ProcessEvent};
    use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
    for cancel_task in [false,true] {
        let canceled=Arc::new(AtomicBool::new(false));
        let c=canceled.clone();
        let thread=std::thread::spawn(move||{if cancel_task {std::thread::sleep(std::time::Duration::from_millis(200));c.store(true,Ordering::SeqCst)}});
        let mut events=Vec::new();
        let timeout=std::time::Duration::from_millis(if cancel_task {5000}else{200});
        let result=process::run_observed(&std::env::current_exe().unwrap(),&["--ignored".into(),"--exact".into(),"diagnostic_wait_child".into(),"--nocapture".into()],canceled,timeout,|_|{},|e|events.push(e));
        thread.join().unwrap();assert!(result.is_err());
        let code=if cancel_task {"canceled"}else{"timeout"};
        assert!(events.iter().any(|e|matches!(e,ProcessEvent::Finished{exit_code:None,cause:Some(c),..} if c.code==code)));
    }
    let temp=tempfile::tempdir().unwrap();let mut events=Vec::new();
    assert!(process::run_observed(&temp.path().join("missing.exe"),&[],Arc::new(AtomicBool::new(false)),std::time::Duration::from_secs(2),|_|{},|e|events.push(e)).is_err());
    assert!(events.iter().any(|e|matches!(e,ProcessEvent::Finished{exit_code:None,cause:Some(c),..} if c.code=="dependency_start_failed")));
}
#[test] #[ignore="child process fixture only"]
fn diagnostic_error_child(){eprintln!("ERROR: HTTP Error 474: Client Error https://private.example/?token=SECRET Cookie: SECRET C:\\Users\\PRIVATE_NAME");std::process::exit(7)}
#[test] #[ignore="child process fixture only"]
fn diagnostic_wait_child(){std::thread::sleep(std::time::Duration::from_secs(30));}
#[test] #[ignore="child process fixture only"]
fn diagnostic_warning_child(){eprintln!("WARNING: HTTP Error 403: transient");eprintln!("ERROR: No space left on device");std::process::exit(9)}
#[test]
fn non_utf8_output_does_not_discard_later_failure() {
    let mut events=Vec::new();let mut lines=Vec::new();
    let _=flow_video::process::run_observed(&std::env::current_exe().unwrap(),&["--ignored".into(),"--exact".into(),"diagnostic_encoding_child".into(),"--nocapture".into()],std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),std::time::Duration::from_secs(10),|s|lines.push(s.to_owned()),|e|events.push(e));
    assert!(lines.iter().any(|s|s=="FLOW_OK"));
    assert!(events.iter().any(|e|matches!(e,flow_video::diagnostics::ProcessEvent::Diagnostic{cause,..} if cause.http_status==Some(503))));
}
#[test] #[ignore="child process fixture only"]
fn diagnostic_encoding_child(){
    use std::io::Write;
    std::io::stdout().write_all(b"\xff\xfe\nFLOW_OK\n").unwrap();
    std::io::stderr().write_all(b"\xff\xfe\nERROR: HTTP Error 503: unavailable\n").unwrap();
    std::process::exit(1);
}
