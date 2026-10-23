use flow_video::auth::{site_for_url, validate_cookie, AuthStore, Cookie};
use serde_json::json;
fn cookie(domain: &str) -> Cookie {
    serde_json::from_value(json!({"domain":domain,"name":"SESSDATA","value":"TEST_ONLY_SECRET","path":"/","secure":true,"httpOnly":true,"hostOnly":false,"expirationDate":4102444800.0})).unwrap()
}
#[test]
fn domain_boundary_does_not_send_credentials_to_lookalikes() {
    assert_eq!(
        site_for_url("https://www.bilibili.com/video/abc"),
        Some("bilibili")
    );
    assert_eq!(site_for_url("https://b23.tv/abc"), Some("bilibili"));
    assert_eq!(site_for_url("https://youtu.be/abc"), Some("youtube"));
    assert_eq!(site_for_url("https://bilibili.com.evil.test/"), None);
    assert_eq!(site_for_url("http://youtube.com/watch?v=1"), None);
    assert!(validate_cookie("bilibili", &cookie(".bilibili.com"), 10).is_ok());
    assert!(validate_cookie("bilibili", &cookie(".youtube.com"), 10).is_err());
    assert!(validate_cookie("bilibili", &cookie(".evilbilibili.com"), 10).is_err());
}
#[test]
fn cookie_file_fields_reject_injection_and_expiration() {
    for field in ["value", "name", "path", "domain"] {
        let mut v = serde_json::to_value(cookie(".bilibili.com")).unwrap();
        v[field] = json!("bad\nINJECT\tline");
        assert!(validate_cookie("bilibili", &serde_json::from_value(v).unwrap(), 10).is_err());
    }
    let mut c = cookie(".bilibili.com");
    c.expiration_date = Some(5.0);
    assert!(validate_cookie("bilibili", &c, 10).is_err());
}
#[test]
fn every_revoked_profile_stays_revoked_after_later_pairings() {
    let d = tempfile::tempdir().unwrap();
    let a = AuthStore::open(d.path()).unwrap();
    a.receive("first", "bilibili", vec![]).unwrap();
    a.control("all", "unpair").unwrap();
    assert!(a.receive("second", "bilibili", vec![]).is_err());
    a.pair("second").unwrap();
    a.receive("second", "bilibili", vec![]).unwrap();
    a.control("all", "unpair").unwrap();
    assert!(a.receive("first", "bilibili", vec![]).is_err());
    assert!(a.receive("second", "bilibili", vec![]).is_err());
}
#[test]
fn natural_expiration_cannot_keep_verified_badge() {
    let d = tempfile::tempdir().unwrap();
    let a = AuthStore::open(d.path()).unwrap();
    let now = flow_video::service::now();
    let mut c = cookie(".bilibili.com");
    c.expiration_date = Some((now + 60) as f64);
    a.receive("expiry-test", "bilibili", vec![c]).unwrap();
    let lease = a.lease("https://bilibili.com/video/1").unwrap().unwrap();
    a.record_verification("bilibili", &lease.revision, "verified")
        .unwrap();
    assert_eq!(
        a.status_at(now + 120).unwrap()["sites"][0]["state"],
        "expired"
    );
    assert_eq!(
        a.status_at(now + 120).unwrap()["sites"][0]["hasSession"],
        false
    );
}
#[test]
fn graceful_shutdown_waits_for_credential_lease_cleanup() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;
    let d = tempfile::tempdir().unwrap();
    let a = AuthStore::open(d.path()).unwrap();
    a.receive("test", "bilibili", vec![cookie(".bilibili.com")])
        .unwrap();
    let lease = a
        .lease("https://www.bilibili.com/video/test")
        .unwrap()
        .unwrap();
    let p = lease.path().to_owned();
    let s =
        flow_video::service::Service::new(d.path().to_owned(), d.path().to_owned(), None).unwrap();
    let canceled = Arc::new(AtomicBool::new(false));
    s.canceled
        .lock()
        .unwrap()
        .insert("test-worker".into(), canceled.clone());
    s.running.store(1, Ordering::SeqCst);
    let copy = s.clone();
    let worker = std::thread::spawn(move || {
        while !canceled.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(100));
        drop(lease);
        copy.running.store(0, Ordering::SeqCst);
        copy.canceled.lock().unwrap().remove("test-worker");
    });
    s.shutdown();
    let removed = !p.exists();
    worker.join().unwrap();
    assert!(
        removed,
        "shutdown returned while plaintext credentials still existed"
    );
}
#[test]
fn encrypted_store_isolated_lease_and_revocation() {
    let d = tempfile::tempdir().unwrap();
    let a = AuthStore::open(d.path()).unwrap();
    a.receive("test-profile", "bilibili", vec![cookie(".bilibili.com")])
        .unwrap();
    assert!(a.receive("other-profile", "bilibili", vec![]).is_err());
    let summary = a.status().unwrap().to_string();
    assert!(!summary.contains("TEST_ONLY_SECRET"));
    assert!(!summary.contains("已验证"));
    assert!(a
        .lease("https://www.youtube.com/watch?v=1")
        .unwrap()
        .is_none());
    let lease = a
        .lease("https://www.bilibili.com/video/abc")
        .unwrap()
        .unwrap();
    let p = lease.path().to_path_buf();
    let txt = std::fs::read_to_string(&p).unwrap();
    assert!(txt.contains("TEST_ONLY_SECRET"));
    assert!(!txt.contains("youtube"));
    drop(lease);
    assert!(!p.exists());
    a.control("bilibili", "clear").unwrap();
    a.receive("test-profile", "bilibili", vec![cookie(".bilibili.com")])
        .unwrap();
    assert!(a
        .lease("https://www.bilibili.com/video/abc")
        .unwrap()
        .is_none());
    for f in std::fs::read_dir(d.path().join("auth")).unwrap() {
        let f = f.unwrap();
        if f.path().is_file() {
            let b = std::fs::read(f.path()).unwrap();
            assert!(!b.windows(16).any(|s| s == b"TEST_ONLY_SECRET"));
        }
    }
}
#[test]
fn verification_is_evidence_based_and_old_result_cannot_overwrite_new_session() {
    use flow_video::auth::classify_verification;
    assert_eq!(
        classify_verification("bilibili", r#"{"code":0,"data":{"isLogin":true}}"#),
        "verified"
    );
    assert_eq!(
        classify_verification("bilibili", r#"{"code":-101}"#),
        "signed_out"
    );
    assert_eq!(
        classify_verification("youtube", r#"ytcfg.set({"LOGGED_IN": true})"#),
        "verified"
    );
    assert_eq!(
        classify_verification("youtube", "captcha challenge"),
        "unverified"
    );
    assert_eq!(
        classify_verification("douyin", "sessionid exists"),
        "unverified"
    );
    let d = tempfile::tempdir().unwrap();
    let a = AuthStore::open(d.path()).unwrap();
    a.receive("profile", "bilibili", vec![cookie(".bilibili.com")])
        .unwrap();
    let lease = a
        .lease("https://www.bilibili.com/video/a")
        .unwrap()
        .unwrap();
    a.record_verification("bilibili", &lease.revision, "verified")
        .unwrap();
    a.receive("profile", "bilibili", vec![cookie(".bilibili.com")])
        .unwrap();
    assert_eq!(a.status().unwrap()["sites"][0]["state"], "verified");
    let mut newer = cookie(".bilibili.com");
    newer.value = "NEW_TEST_ONLY".into();
    a.receive("profile", "bilibili", vec![newer]).unwrap();
    a.record_verification("bilibili", &lease.revision, "verified")
        .unwrap();
    assert_eq!(a.status().unwrap()["sites"][0]["state"], "detected");
    a.control("all", "unpair").unwrap();
    assert!(a.receive("profile", "bilibili", vec![]).is_err());
}
