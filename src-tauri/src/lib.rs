mod claude;
#[cfg(target_os = "android")]
mod mobile;

use reqwest::Client;
use serde_json::{Value, json};
use tauri::Manager;

#[tauri::command]
async fn diary_request(
    client: tauri::State<'_, Client>,
    endpoint: String,
    auth: String,
    body: Option<Value>,
) -> Result<Value, String> {
    let mut endpoint =
        reqwest::Url::parse(endpoint.trim()).map_err(|_| "Enter the HTTPS Worker address.")?;
    if endpoint.scheme() != "https"
        || endpoint.host_str().is_none()
        || !endpoint.username().is_empty()
        || endpoint.password().is_some()
        || endpoint.path() != "/"
        || endpoint.query().is_some()
        || endpoint.fragment().is_some()
    {
        return Err("Use the HTTPS Worker origin without a path.".into());
    }
    endpoint.set_path("/v1/diary");
    let request = match body {
        Some(data) => client.put(endpoint).json(&data),
        None => client.get(endpoint),
    };
    let response = request
        .bearer_auth(auth)
        .send()
        .await
        .map_err(|_| "Could not reach diary sync.")?;
    let status = response.status().as_u16();
    if status == 409 {
        return Ok(json!({"conflict":true}));
    }
    if status != 200 {
        return Err(format!(
            "Diary sync returned HTTP {status}. Check the address and pairing key."
        ));
    }
    response
        .json()
        .await
        .map_err(|_| "Invalid response from diary sync.".into())
}

#[tauri::command]
fn open_link(app: tauri::AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let link = reqwest::Url::parse(&url).map_err(|_| "Invalid link.")?;
    if link.scheme() != "https" || !link.username().is_empty() || link.password().is_some() {
        return Err("Use an HTTPS source link.".into());
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn load_local(app: tauri::AppHandle) -> Result<Option<Value>, String> {
    let path = app
        .path()
        .app_config_dir()
        .map_err(|e| e.to_string())?
        .join("diary.json");
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| "Hug could not read its local diary.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Hug could not open its local diary.".into()),
    }
}

#[tauri::command]
fn save_local(app: tauri::AppHandle, snapshot: Value) -> Result<(), String> {
    use std::io::Write;
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(&dir)?;
        let pending = dir.join("diary.pending");
        let mut options = std::fs::OpenOptions::new();
        options.create(true).truncate(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&pending)?;
        serde_json::to_writer(&mut file, &snapshot)?;
        file.flush()?;
        file.sync_all()?;
        std::fs::rename(pending, dir.join("diary.json"))
    };
    write().map_err(|_| "Hug could not save its local diary.".into())
}

#[tauri::command]
fn initial_sync(app: tauri::AppHandle) -> Option<Value> {
    #[cfg(target_os = "macos")]
    {
        let dir = app.path().app_config_dir().ok()?;
        let code = std::fs::read_to_string(dir.join("initial-pairing")).ok()?;
        let endpoint = std::fs::read_to_string(dir.join("initial-sync-url")).ok()?;
        Some(json!({"endpoint":endpoint.trim(),"code":code.trim()}))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        None
    }
}

#[tauri::command]
async fn mobile_action(action: String, data: String) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        tauri::async_runtime::spawn_blocking(move || mobile::call(&action, &data))
            .await
            .map_err(|e| e.to_string())?
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (action, data);
        Err("This setting is available on Android.".into())
    }
}

#[tauri::command]
fn hide_window(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return window.hide().map_err(|e| e.to_string());

    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn setup_mac(app: &mut tauri::App) -> tauri::Result<()> {
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    TrayIconBuilder::with_id("hug")
        .icon(tauri::image::Image::from_bytes(include_bytes!(
            "../icons/tray.png"
        ))?)
        .tooltip("Hug food diary")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
                && let Some(window) = tray.app_handle().get_webview_window("main")
            {
                if window.is_visible().unwrap_or(false) {
                    let _ = window.hide();
                    return;
                }
                let scale = window.scale_factor().unwrap_or(1.0);
                let pos = rect.position.to_physical::<f64>(scale);
                let size = rect.size.to_physical::<f64>(scale);
                let width = window
                    .outer_size()
                    .map(|s| f64::from(s.width))
                    .unwrap_or(450.0 * scale);
                let mut x = pos.x + (size.width - width) / 2.0;
                let y = pos.y + size.height + 5.0 * scale;
                if let Ok(Some(monitor)) = window.monitor_from_point(pos.x, pos.y) {
                    let left = f64::from(monitor.position().x);
                    let right = left + f64::from(monitor.size().width) - width;
                    x = x.clamp(left, right.max(left));
                }
                let _ = window.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
                let _ = window.show();
                let _ = window.set_focus();
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(
            Client::builder()
                .timeout(std::time::Duration::from_secs(150))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("HTTPS client"),
        )
        .setup(|_app| {
            #[cfg(target_os = "macos")]
            setup_mac(_app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(target_os = "macos")]
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            claude::analyze,
            diary_request,
            open_link,
            mobile_action,
            initial_sync,
            load_local,
            save_local,
            hide_window
        ])
        .run(tauri::generate_context!())
        .expect("run Hug");
}
