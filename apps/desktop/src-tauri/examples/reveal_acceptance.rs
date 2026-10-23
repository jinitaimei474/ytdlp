//! Opens only the supplied fixture's folder through the production task action.
use flow_video::service::Service;
use serde_json::json;
use std::path::PathBuf;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let data = PathBuf::from(args.get(1).ok_or("data directory required")?);
    let file = PathBuf::from(args.get(2).ok_or("fixture file required")?);
    if !file.is_absolute() || !file.is_file() { return Err("existing absolute fixture path required".into()); }
    let service = Service::new(data.clone(), data, None)?;
    service.put(&json!({"id":"folder-fixture","status":"completed","outputPath":file}))?;
    service.action("folder-fixture", "reveal")?;
    println!("Folder request returned success; verify Explorer location separately.");
    Ok(())
}
