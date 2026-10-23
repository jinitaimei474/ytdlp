#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
fn main() {
    if let Some(origin) = std::env::args()
        .nth(1)
        .filter(|s| s.starts_with("chrome-extension://"))
    {
        // Edge supplies a native messaging pipe even for a Windows GUI binary.
        if flow_video::auth_host::run(&origin).is_err() {
            std::process::exit(1)
        }
        return;
    }
    flow_video::run();
}
