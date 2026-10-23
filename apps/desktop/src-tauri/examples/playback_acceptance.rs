use flow_video::service::Service;
use std::path::PathBuf;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let service = Service::new(PathBuf::from(&args[1]), PathBuf::from(&args[2]), None)?;
    let jobs = service.jobs()?;
    let completed = jobs
        .iter()
        .find(|j| j["status"] == "completed")
        .ok_or("No completed media")?;
    service.action(completed["id"].as_str().unwrap(), "open")?;
    println!(
        "Opened through production open action: {}",
        completed["outputPath"]
    );
    Ok(())
}
