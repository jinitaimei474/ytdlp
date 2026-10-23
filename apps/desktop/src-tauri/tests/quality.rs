use flow_video::quality::{input, select};
use serde_json::json;
fn source() -> serde_json::Value {
    json!({"formats":[
     {"format_id":"low","width":1920,"height":1080,"fps":60,"vcodec":"h264","acodec":"aac","tbr":9000},
     {"format_id":"mid","width":2560,"height":1440,"fps":30,"vcodec":"vp9","acodec":"none"},
     {"format_id":"top","width":2160,"height":3840,"fps":60,"vcodec":"av1","acodec":"none","tbr":3000},
     {"format_id":"audio","vcodec":"none","acodec":"opus","abr":128}
    ]})
}
#[test]
fn best_keeps_vertical_4k_and_audio_despite_codec_bitrate() {
    let s = select(&source(), "sourceBest").unwrap();
    assert_eq!(s["selector"], "top+audio");
    assert_eq!(s["width"], 2160);
}
#[test]
fn caps_fall_back_honestly() {
    assert_eq!(
        select(&source(), "cap2160").unwrap()["selector"],
        "top+audio"
    );
    assert_eq!(
        select(&source(), "cap1440").unwrap()["selector"],
        "mid+audio"
    );
    assert_eq!(select(&source(), "cap1080").unwrap()["selector"], "low");
    assert!(select(&source(), "cap720").is_err());
}
#[test]
fn landscape_4k_is_not_excluded() {
    let mut v = source();
    v["formats"][2]["width"] = json!(3840);
    v["formats"][2]["height"] = json!(2160);
    assert_eq!(select(&v, "sourceBest").unwrap()["selector"], "top+audio");
}
#[test]
fn silent_source_does_not_require_audio() {
    let v = json!({"formats":[{"format_id":"v","width":1000,"height":800,"vcodec":"vp9","acodec":"none"}]});
    assert_eq!(select(&v, "sourceBest").unwrap()["audio"], false);
}
#[test]
fn rejects_text_and_preserves_signature() {
    assert!(input("hello https://example.com").is_err());
    assert!(input("file:///c:/x").is_err());
    assert!(input("https://a.com https://b.com").is_err());
    assert_eq!(
        input("https://example.com/v?sig=a%2Bb&x=1").unwrap(),
        "https://example.com/v?sig=a%2Bb&x=1"
    );
}
#[test]
fn unknown_direct_video_can_be_verified_after_download() {
    let v = json!({"formats":[{"format_id":"mp4","ext":"mp4","url":"https://example.com/v.mp4"}]});
    assert_eq!(
        flow_video::quality::formats(&v).as_array().unwrap().len(),
        1,
        "downloadable direct format must remain selectable even when resolution is unknown"
    );
    assert_eq!(select(&v, "sourceBest").unwrap()["selector"], "mp4");
    assert!(select(&v, "cap1080").is_err());
}
