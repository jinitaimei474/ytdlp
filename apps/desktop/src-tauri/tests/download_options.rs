use flow_video::{quality, service::Service};
use serde_json::json;
use std::sync::atomic::Ordering;

#[test]
fn exact_format_keeps_selected_resolution_and_audio() {
    let source = json!({"formats":[
        {"format_id":"v720","width":1280,"height":720,"fps":60,"vcodec":"av1","acodec":"none"},
        {"format_id":"v4k","width":2160,"height":3840,"fps":30,"vcodec":"vp9","acodec":"none"},
        {"format_id":"a","vcodec":"none","acodec":"opus"}]});
    assert_eq!(
        quality::select(&source, "format:v720").unwrap()["selector"],
        "v720+a"
    );
    assert!(quality::select(&source, "format:missing").is_err());
    assert!(quality::select(&source, "format:v720/best").is_err());
}

#[test]
fn unknown_download_defaults_are_rejected() {
    let d = tempfile::tempdir().unwrap();
    let s = Service::new(d.path().into(), d.path().into(), None).unwrap();
    assert!(s.save_settings(json!({"downloadDir":d.path(),"preset":"sourceBest","autoCaptureEnabled":false,"defaultSubtitles":".*"})).is_err());
}

#[test]
fn extra_options_participate_in_dedup_and_survive_retry() {
    let d = tempfile::tempdir().unwrap();
    let s = Service::new(d.path().into(), d.path().into(), None).unwrap();
    s.save_settings(
        json!({"downloadDir":d.path(),"preset":"sourceBest","autoCaptureEnabled":false}),
    )
    .unwrap();
    s.running.store(2, Ordering::SeqCst);
    let a = s
        .submit("https://example.com/v", "sourceBest", false)
        .unwrap();
    s.save_settings(json!({"downloadDir":d.path(),"preset":"sourceBest","autoCaptureEnabled":false,"defaultDescription":true})).unwrap();
    let b = s
        .submit("https://example.com/v", "sourceBest", false)
        .unwrap();
    assert_ne!(
        a, b,
        "different requested files must not be silently deduplicated"
    );
    assert_eq!(s.get(&b).unwrap()["options"]["description"], true);
    s.action(&a, "cancel").unwrap();
    s.action(&b, "cancel").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(250));
    s.action(&b, "retry").unwrap();
    assert_eq!(s.get(&b).unwrap()["options"]["description"], true);
    s.action(&b, "cancel").unwrap();
    s.shutdown();
}

#[test]
fn confirmation_requires_a_draft_and_known_tracks() {
    let d = tempfile::tempdir().unwrap();
    let s = Service::new(d.path().into(), d.path().into(), None).unwrap();
    s.running.store(2, Ordering::SeqCst);
    s.put(&json!({"id":"draft","sourceUrl":"https://example.com/v","status":"awaiting_options","configure":true,"preset":"sourceBest","attempt":1,"availableFormats":[{"id":"v"}],"availableSubtitles":[{"language":"en","automatic":false}]})).unwrap();
    assert!(s
        .confirm(
            "draft",
            "format:unknown",
            json!({}),
            d.path().to_str().unwrap()
        )
        .is_err());
    assert!(s
        .confirm(
            "draft",
            "format:v",
            json!({"subtitles":[{"language":"en","automatic":true}]}),
            d.path().to_str().unwrap()
        )
        .is_err());
    s.confirm(
        "draft",
        "format:v",
        json!({"description":true,"subtitles":[{"language":"en","automatic":false}]}),
        d.path().to_str().unwrap(),
    )
    .unwrap();
    assert_eq!(s.get("draft").unwrap()["status"], "queued");
    assert!(s
        .confirm("draft", "format:v", json!({}), d.path().to_str().unwrap())
        .is_err());
    s.action("draft", "cancel").unwrap();
    s.shutdown();
}
#[test]
fn subtitle_defaults_prefer_site_track_and_never_expose_urls() {
    use flow_video::download_options::{from_defaults, tracks, Options};
    let info = json!({"subtitles":{"en":[{"url":"https://secret.test/?token=x","name":"English"}],"zh-Hans":[{"url":"x"}],"../bad":[{}]},"automatic_captions":{"en":[{}],"zh-Hant":[{}]}});
    let available = tracks(&info);
    assert!(!available.to_string().contains("secret"));
    assert!(!available.to_string().contains("../bad"));
    let selected = from_defaults(&json!({"languages":"zh,en","automatic":true}), &available);
    assert_eq!(selected.subtitles.len(), 3);
    assert!(!selected
        .subtitles
        .iter()
        .any(|s| s.language == "en" && s.automatic));
    assert!(Options::parse(&json!({"subtitles":[{"language":"en.*","automatic":false}]})).is_err());
}

#[test]
fn queued_subtitle_preferences_do_not_swallow_manual_video_only() {
    let d = tempfile::tempdir().unwrap();
    let s = Service::new(d.path().into(), d.path().into(), None).unwrap();
    s.save_settings(json!({"downloadDir":d.path(),"preset":"sourceBest","autoCaptureEnabled":false,"defaultSubtitles":"en"})).unwrap();
    s.running.store(2, Ordering::SeqCst);
    let a = s
        .submit("https://example.com/v", "sourceBest", false)
        .unwrap();
    s.put(&json!({"id":"draft","sourceUrl":"https://example.com/v","status":"awaiting_options","configure":true,"preset":"sourceBest","attempt":1,"downloadDir":d.path(),"availableFormats":[],"availableSubtitles":[]})).unwrap();
    let confirmed = s
        .confirm("draft", "sourceBest", json!({}), d.path().to_str().unwrap())
        .unwrap();
    assert_eq!(confirmed, "draft");
    s.action(&a, "cancel").unwrap();
    s.action("draft", "cancel").unwrap();
    s.shutdown();
}

#[test]
fn same_video_to_a_new_directory_is_not_a_duplicate() {
    let d = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let s = Service::new(d.path().into(), d.path().into(), None).unwrap();
    s.save_settings(
        json!({"downloadDir":d.path(),"preset":"sourceBest","autoCaptureEnabled":false}),
    )
    .unwrap();
    s.running.store(2, Ordering::SeqCst);
    let a = s
        .submit("https://example.com/v", "sourceBest", false)
        .unwrap();
    s.save_settings(
        json!({"downloadDir":other.path(),"preset":"sourceBest","autoCaptureEnabled":false}),
    )
    .unwrap();
    let b = s
        .submit("https://example.com/v", "sourceBest", false)
        .unwrap();
    assert_ne!(a, b);
    s.action(&a, "cancel").unwrap();
    s.action(&b, "cancel").unwrap();
    s.shutdown();
}
