pub mod auth;
pub mod auth_host;
pub mod clipboard;
pub mod download_options;
pub mod diagnostics;
mod engine;
pub mod process;
pub mod quality;
pub mod service;
mod updates;
use serde_json::{json, Value};
use service::Service;
use std::sync::{Arc, Mutex};
use tauri::{Manager, State};
struct AppState {
    service: Arc<Service>,
    engines: Mutex<Value>,
    startup: Option<String>,
    offer: Mutex<Option<Value>>,
}
#[tauri::command]
fn snapshot(state: State<AppState>) -> Result<Value, String> {
    Ok(
        json!({"jobs":state.service.jobs()?,"settings":state.service.settings(),"dataDir":state.service.data.to_string_lossy(),"engines":*state.engines.lock().unwrap(),"startup":state.startup,"notice":state.service.notice()}),
    )
}
#[tauri::command]
fn save_settings(state: State<AppState>, settings: Value) -> Result<(), String> {
    state.service.save_settings(settings)
}
#[tauri::command]
fn submit(state: State<AppState>, url: String, preset: String) -> Result<String, String> {
    state.service.submit(&url, &preset, false)
}
#[tauri::command]
fn prepare_download(state: State<AppState>, url: String, preset: String) -> Result<String, String> {
    state.service.prepare(&url, &preset)
}
#[tauri::command]
fn confirm_download(
    state: State<AppState>,
    id: String,
    preset: String,
    options: Value,
    download_dir: String,
) -> Result<String, String> {
    state.service.confirm(&id, &preset, options, &download_dir)
}
#[tauri::command]
fn dismiss_notice(state: State<AppState>, id: String) {
    state.service.dismiss_notice(&id)
}
#[tauri::command]
fn job_action(state: State<AppState>, id: String, action: String) -> Result<(), String> {
    state.service.action(&id, &action)
}
#[tauri::command]
fn task_diagnostics(state:State<AppState>,id:String)->Result<Value,String>{
    state.service.diagnostics(&id)
}
#[tauri::command]
async fn export_task_diagnostics(state:State<'_,AppState>,id:String)->Result<String,String>{
    let service=state.service.clone();
    tauri::async_runtime::spawn_blocking(move||service.export_diagnostics(&id)).await.map_err(|_|"日志导出任务失败")?
}
#[tauri::command]
fn open_diagnostics_folder(state:State<AppState>)->Result<(),String>{
    state.service.open_diagnostics_folder()
}
#[tauri::command]
fn auth_status(state: State<AppState>) -> Result<Value, String> {
    auth::AuthStore::open(&state.service.data)?.status()
}
#[tauri::command]
fn auth_control(state: State<AppState>, site: String, action: String) -> Result<(), String> {
    auth::AuthStore::open(&state.service.data)?.control(&site, &action)?;
    if matches!(action.as_str(), "clear" | "disable" | "unpair") {
        for j in state.service.jobs()? {
            if service::active(j["status"].as_str().unwrap_or(""))
                && auth::site_for_url(j["sourceUrl"].as_str().unwrap_or(""))
                    .is_some_and(|s| site == "all" || s == site)
            {
                let _ = state
                    .service
                    .action(j["id"].as_str().unwrap_or(""), "cancel");
            }
        }
    }
    Ok(())
}
#[tauri::command]
async fn auth_verify(state: State<'_, AppState>, site: String) -> Result<(), String> {
    let data = state.service.data.clone();
    tauri::async_runtime::spawn_blocking(move || auth::AuthStore::open(&data)?.verify(&site))
        .await
        .map_err(|_| "核验任务失败")?
}
#[tauri::command]
fn auth_open_extension(app: tauri::AppHandle) -> Result<(), String> {
    let path = app
        .path()
        .resource_dir()
        .map_err(|_| "无法定位扩展")?
        .join("resources/edge-extension");
    if !path.join("manifest.json").is_file() {
        return Err("扩展未打包，请重新安装完整版本".into());
    }
    let windows = std::env::var_os("WINDIR").ok_or("无法定位 Windows 目录")?;
    std::process::Command::new(std::path::PathBuf::from(windows).join("explorer.exe"))
        .arg(path)
        .spawn()
        .map_err(|_| "无法打开扩展目录")?;
    Ok(())
}
#[tauri::command]
async fn check_engines(state: State<'_, AppState>) -> Result<String, String> {
    let bin = state.service.bin.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let manifest = if bin.join("manifest.json").exists() {
            bin.join("manifest.json")
        } else {
            bin.parent()
                .ok_or("无效依赖路径")?
                .join("engine-manifest.json")
        };
        engine::integrity(&bin, &manifest)?;
        engine::check(&bin).map(|v| v.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn check_update(state: State<'_, AppState>) -> Result<Value, String> {
    let offer = tauri::async_runtime::spawn_blocking(updates::offer)
        .await
        .map_err(|e| e.to_string())??;
    *state.offer.lock().unwrap() = Some(offer.clone());
    Ok(offer)
}
#[tauri::command]
async fn install_update(state: State<'_, AppState>) -> Result<String, String> {
    let s = state.service.clone();
    let offer = state.offer.lock().unwrap().take().ok_or("请先检查更新")?;
    tauri::async_runtime::spawn_blocking(move || {
        if s.jobs()?
            .iter()
            .any(|j| service::active(j["status"].as_str().unwrap_or("")))
        {
            return Err("请等待所有活动任务结束后再更新".into());
        }
        updates::install(&s.data, &s.bin, offer)
    })
    .await
    .map_err(|e| e.to_string())?
}
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let data = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&data)?;
            let resources = app.path().resource_dir()?.join("resources");
            let bundled = resources.join("bin");
            let integrity =
                engine::integrity(&bundled, &resources.join("engine-manifest.json")).err();
            let (bin, rollback) = updates::resolve(&data, &bundled);
            let versions = if bin == bundled && integrity.is_some() {
                json!({"error":integrity})
            } else {
                engine::check(&bin).unwrap_or_else(|e| json!({"error":e}))
            };
            let service = Service::new(data, bin, Some(app.handle().clone()))
                .map_err(std::io::Error::other)?;
            auth::AuthStore::open(&service.data)
                .and_then(|s| s.cleanup_tasks())
                .map_err(std::io::Error::other)?;
            app.manage(AppState {
                service: service.clone(),
                engines: Mutex::new(versions),
                startup: integrity.or(rollback),
                offer: Mutex::new(None),
            });
            use tauri::menu::{Menu, MenuItem};
            let show = MenuItem::with_id(app, "show", "显示流光", true, None::<&str>)?;
            let capture = MenuItem::with_id(app, "capture", "切换自动识别", true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "exit", "完全退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &capture, &exit])?;
            let pixels = [79u8, 70, 229, 255].repeat(32 * 32);
            tauri::tray::TrayIconBuilder::new()
                .icon(tauri::image::Image::new_owned(pixels, 32, 32))
                .tooltip("流光 · 视频下载器")
                .menu(&menu)
                .on_menu_event(|app, event| {
                    let state = app.state::<AppState>();
                    match event.id.as_ref() {
                        "show" => {
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                        "capture" => {
                            let mut settings = state.service.settings();
                            settings["autoCaptureEnabled"] =
                                json!(settings["autoCaptureEnabled"] != true);
                            let _ = state.service.save_settings(settings);
                        }
                        "exit" => {
                            state.service.shutdown();
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .build(app)?;
            clipboard::start(&service);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            save_settings,
            submit,
            prepare_download,
            confirm_download,
            dismiss_notice,
            job_action,
            task_diagnostics,
            export_task_diagnostics,
            open_diagnostics_folder,
            check_engines,
            check_update,
            install_update,
            auth_status,
            auth_control,
            auth_verify,
            auth_open_extension
        ])
        .build(tauri::generate_context!())
        .expect("无法启动流光")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<AppState>().service.shutdown();
            }
        });
}
