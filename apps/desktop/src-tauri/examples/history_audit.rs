//! Read-only native SQLite audit without source URLs, titles, or credentials.
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path=std::path::PathBuf::from(std::env::args().nth(1).ok_or("data directory required")?);
    let db=Connection::open_with_flags(path.join("history.sqlite3"),OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut query=db.prepare("SELECT id,body FROM jobs ORDER BY id")?;
    let rows=query.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?.collect::<Result<Vec<_>,_>>()?;
    let settings:String=db.query_row("SELECT body FROM settings WHERE id=1",[],|r|r.get(0))?;
    let mut active=false;
    let jobs:Vec<_>=rows.iter().map(|(id,body)|{
        let j:Value=serde_json::from_str(body).unwrap();
        active|=matches!(j["status"].as_str(),Some("queued"|"probing"|"pending"|"downloading"|"postprocessing"|"verifying"|"attachments"));
        json!({"id":id,"status":j["status"],"fileExists":j["outputPath"].as_str().map(|p|std::path::Path::new(p).is_file()).unwrap_or(false)})
    }).collect();
    println!("{}",serde_json::to_string_pretty(&json!({"jobs":jobs,"historySha256":format!("{:x}",Sha256::digest(serde_json::to_vec(&rows)?)),"settingsSha256":format!("{:x}",Sha256::digest(settings.as_bytes()))}))?);
    if active {std::process::exit(2)}
    Ok(())
}
