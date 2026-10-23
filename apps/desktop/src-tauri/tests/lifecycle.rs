use flow_video::{
    process::redact,
    service::{verify, Service},
};
use serde_json::json;
#[test]
fn generic_identity_is_resolved_url_not_basename() {
    use flow_video::service::media_identity;
    let a = json!({"extractor_key":"Generic","id":"manifest","webpage_url":"https://a.test/video/manifest.mpd?sig=one"});
    let b = json!({"extractor_key":"Generic","id":"manifest","webpage_url":"https://b.test/video/manifest.mpd?sig=one"});
    assert_ne!(
        media_identity(&a, "https://short.test/one").unwrap(),
        media_identity(&b, "https://short.test/two").unwrap()
    );
    assert_eq!(
        media_identity(&a, "https://short.test/one").unwrap(),
        media_identity(&a, "https://a.test/video/manifest.mpd?sig=one").unwrap()
    );
}
#[test]
fn publication_moves_complete_file_and_never_overwrites() {
    use flow_video::service::publish;
    let d = tempfile::tempdir().unwrap();
    let source = d.path().join("staged.mp4");
    let target = d.path().join("视频.mp4");
    std::fs::write(&source, b"complete").unwrap();
    publish(&source, &target).unwrap();
    assert!(!source.exists());
    std::fs::write(&source, b"new").unwrap();
    assert!(publish(&source, &target).is_err());
    assert_eq!(std::fs::read(&target).unwrap(), b"complete");
    assert!(source.exists());
}
use std::sync::atomic::Ordering;
#[test]
fn repeated_completed_url_explains_dedupe_and_points_to_existing_file() {
    let d = tempfile::tempdir().unwrap();
    let s = Service::new(d.path().into(), d.path().into(), None).unwrap();
    let file = d.path().join("saved.mkv");
    std::fs::write(&file, b"existing-media").unwrap();
    s.save_settings(
        json!({"downloadDir":d.path(),"preset":"sourceBest","autoCaptureEnabled":false}),
    )
    .unwrap();
    s.put(&json!({"id":"existing","title":"Saved video","sourceUrl":"https://example.com/v","preset":"sourceBest","status":"completed","outputPath":file})).unwrap();
    assert_eq!(
        s.submit("https://example.com/v", "sourceBest", false)
            .unwrap(),
        "existing"
    );
    let notice = s.notice().unwrap();
    assert_eq!(notice["jobId"], "existing");
    assert_eq!(notice["kind"], "completed_duplicate");
    assert_eq!(s.jobs().unwrap().len(), 1);
    assert!(file.exists());
    s.dismiss_notice("old-notice");
    assert!(s.notice().is_some());
    s.dismiss_notice(notice["id"].as_str().unwrap());
    assert!(s.notice().is_none());
}
#[test]
fn accepted_new_or_forced_job_clears_previous_duplicate_notice() {
    let d = tempfile::tempdir().unwrap();
    let s = Service::new(d.path().into(), d.path().into(), None).unwrap();
    let file = d.path().join("saved.mkv");
    std::fs::write(&file, b"existing-media").unwrap();
    s.save_settings(
        json!({"downloadDir":d.path(),"preset":"sourceBest","autoCaptureEnabled":false}),
    )
    .unwrap();
    s.put(&json!({"id":"existing","title":"Saved video","sourceUrl":"https://example.com/v","preset":"sourceBest","status":"completed","outputPath":file})).unwrap();
    // Keep worker threads queued; this regression requires no network or engine.
    s.running.store(2, Ordering::SeqCst);
    for (url, force) in [
        ("https://example.com/new", false),
        ("https://example.com/v", true),
    ] {
        s.submit("https://example.com/v", "sourceBest", false)
            .unwrap();
        assert!(s.notice().is_some());
        let id = s.submit(url, "sourceBest", force).unwrap();
        assert_ne!(id, "existing");
        assert!(
            s.notice().is_none(),
            "a successful new submission must clear the old duplicate feedback"
        );
        assert!(file.exists());
        s.action(&id, "cancel").unwrap();
    }
    s.stopping.store(true, Ordering::SeqCst);
    std::thread::sleep(std::time::Duration::from_millis(250));
}
#[test]
fn cold_start_interrupts_and_removing_history_preserves_file() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("视频.mp4");
    std::fs::write(&file, b"not-real-test-file").unwrap();
    {
        let s = Service::new(tmp.path().into(), tmp.path().into(), None).unwrap();
        s.put(&json!({"id":"one","status":"downloading","outputPath":file}))
            .unwrap();
    }
    let s = Service::new(tmp.path().into(), tmp.path().into(), None).unwrap();
    assert_eq!(s.get("one").unwrap()["status"], "interrupted");
    s.action("one", "remove").unwrap();
    assert!(file.exists());
    assert!(s.jobs().unwrap().is_empty());
}
#[test]
fn ten_duplicate_inputs_create_one_waiting_job() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Service::new(tmp.path().into(), tmp.path().into(), None).unwrap();
    s.save_settings(
        json!({"downloadDir":tmp.path(),"preset":"sourceBest","autoCaptureEnabled":false}),
    )
    .unwrap();
    s.running.store(2, Ordering::SeqCst);
    let first = s
        .submit("https://example.com/video?sig=abc", "sourceBest", false)
        .unwrap();
    for _ in 0..10 {
        assert_eq!(
            s.submit("https://example.com/video?sig=abc", "sourceBest", false)
                .unwrap(),
            first
        )
    }
    assert_eq!(s.jobs().unwrap().len(), 1);
    s.action(&first, "cancel").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(250));
    assert!(!s.canceled.lock().unwrap().contains_key(&first));
}
#[test]
fn canceled_job_rejects_late_success() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Service::new(tmp.path().into(), tmp.path().into(), None).unwrap();
    s.put(&json!({"id":"one","status":"canceled"})).unwrap();
    s.patch("one", "status", json!("completed")).unwrap();
    assert_eq!(s.get("one").unwrap()["status"], "canceled");
}
#[test]
fn media_validation_requires_video_and_expected_audio() {
    assert!(verify(&json!({"streams":[]}), false).is_err());
    assert!(verify(&json!({"streams":[{"codec_type":"video"}]}), true).is_err());
    assert!(verify(&json!({"streams":[{"codec_type":"video"}]}), false).is_ok());
    assert!(verify(
        &json!({"streams":[{"codec_type":"video"},{"codec_type":"audio"}]}),
        true
    )
    .is_ok());
}
#[test]
fn credentials_are_not_preserved_in_errors() {
    let r=redact("ERROR Authorization: Bearer supersecret Cookie: session=private https://x.com/v?token=secret");
    assert!(!r.contains("supersecret"));
    assert!(!r.contains("session=private"));
    assert!(!r.contains("token=secret"));
}
