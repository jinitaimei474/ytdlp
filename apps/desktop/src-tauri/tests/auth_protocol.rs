use flow_video::auth_host::{allowed_origin, read_frame, write_frame, EXTENSION_ID};
use serde_json::json;
#[test]
fn framed_protocol_rejects_untrusted_origin_and_oversize() {
    assert!(allowed_origin(&format!(
        "chrome-extension://{}/",
        EXTENSION_ID.trim()
    )));
    assert!(!allowed_origin("https://example.com/"));
    assert!(!allowed_origin("chrome-extension://evil/"));
    let v = json!({"type":"ack"});
    let mut b = vec![];
    write_frame(&mut b, &v).unwrap();
    assert_eq!(read_frame(&mut b.as_slice()).unwrap(), Some(v));
    assert!(read_frame(&mut (900_000u32.to_le_bytes().as_slice())).is_err());
    let mut b = 10u32.to_le_bytes().to_vec();
    b.push(b'{');
    assert!(read_frame(&mut b.as_slice()).is_err());
}
#[test]
fn refresh_is_acknowledged_only_by_valid_profile_snapshot() {
    use flow_video::auth::AuthStore;
    use flow_video::auth_host::handle;
    let d = tempfile::tempdir().unwrap();
    let store = AuthStore::open(d.path()).unwrap();
    store.receive("bound", "douyin", vec![]).unwrap();
    let token = store.request_refresh().unwrap();
    assert!(!store.refresh_received("douyin", &token).unwrap());
    let message =
        json!({"v":1,"type":"sync","profile":"bound","site":"douyin","cookies":[],"request":token});
    let mut bad = message.clone();
    bad["profile"] = json!("other");
    assert!(handle(&store, bad).is_err());
    assert!(!store.refresh_received("douyin", &token).unwrap());
    handle(&store, message).unwrap();
    assert!(store.refresh_received("douyin", &token).unwrap());
    let newer = store.request_refresh().unwrap();
    assert!(!store.refresh_received("douyin", &newer).unwrap());
}
