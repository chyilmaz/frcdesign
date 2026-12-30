//! The desktop application: a window around `frc_app`. The window can only send requests to the core, choose files and
//! open web pages in the browser.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use frc_app::{App, Places, Reply};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_updater::{Update, UpdaterExt};

type Core = Arc<App>;

/// On a thread that may wait, because some requests take seconds
#[tauri::command]
async fn request(core: State<'_, Core>, name: String, args: Value) -> Result<Response, String> {
    let core = core.inner().clone();
    let reply = tauri::async_runtime::spawn_blocking(move || core.invoke(&name, &args)).await.map_err(|e| e.to_string())??;
    Ok(match reply {
        Reply::Json(v) => Response::new(v.to_string().into_bytes()),
        Reply::Bytes(b) => Response::new(b),
    })
}

#[derive(Deserialize)]
struct Filter {
    name: String,
    extensions: Vec<String>,
}

#[tauri::command(async)]
fn choose_file(app: AppHandle, kind: &str, title: String, filters: Vec<Filter>, name: Option<String>) -> Option<String> {
    let mut dialog = app.dialog().file().set_title(title);
    for f in &filters {
        dialog = dialog.add_filter(&f.name, &f.extensions.iter().map(String::as_str).collect::<Vec<_>>());
    }
    if let Some(name) = name {
        dialog = dialog.set_file_name(name);
    }
    let project = filters.iter().any(|f| f.extensions.iter().any(|e| e == "frcdesign"));
    let path = match kind {
        "save" => dialog.blocking_save_file(),
        "folder" => dialog.blocking_pick_folder(),
        // A project is a directory. macOS shows it as one file because the package declares the type.
        "open" if project && !cfg!(target_os = "macos") => dialog.blocking_pick_folder(),
        _ => dialog.blocking_pick_file(),
    };
    Some(path?.into_path().ok()?.to_string_lossy().into_owned())
}

fn ask(app: &AppHandle, text: &str, yes: &str, no: &str) -> bool {
    app.dialog().message(text).buttons(MessageDialogButtons::OkCancelCustom(yes.into(), no.into())).blocking_show()
}

#[tauri::command(async)]
fn confirm(app: AppHandle, text: &str, yes: &str, no: &str) -> bool {
    ask(&app, text, yes, no)
}

/// Opens a page of a maker or of FIRST in the browser
#[tauri::command(async)]
fn open_link(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") || url.contains(|c: char| c.is_whitespace() || c.is_control() || "\"'<>".contains(c)) {
        return Err("this link cannot be opened".into());
    }
    let (program, before): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("/usr/bin/open", &[])
    } else if cfg!(windows) {
        ("rundll32.exe", &["url.dll,FileProtocolHandler"])
    } else {
        ("xdg-open", &[])
    };
    std::process::Command::new(program).args(before).arg(url).spawn().map(drop).map_err(|e| e.to_string())
}

/// Asks the page of the releases for a newer version. Nothing about the person or the project goes there.
async fn newer(app: &AppHandle) -> Result<Option<Update>, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    updater.check().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn find_update(app: AppHandle) -> Result<Option<Value>, String> {
    Ok(newer(&app).await?.map(|u| json!({ "version": u.version, "notes": u.body })))
}

/// Loads the newer version, compares its signature with the key in this program, puts it in the place of this one and starts it
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    let Some(update) = newer(&app).await? else { return Ok(()) };
    let file = update.download(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    // On Windows the installer ends this program at once
    app.state::<Core>().autosave();
    update.install(file).map_err(|e| e.to_string())?;
    app.restart()
}

fn dirty(core: &Core) -> bool {
    matches!(core.invoke("state", &Value::Null), Ok(Reply::Json(v)) if v["dirty"] == true)
}

/// A project from the command line or from the Finder
fn open_project(app: &AppHandle, path: PathBuf) {
    let core = app.state::<Core>();
    let script = if dirty(&core) {
        // The window asks about the work that is not saved
        format!("window.openProject?.({})", json!(path))
    } else {
        let _ = core.invoke("open", &json!({ "path": path }));
        "window.readAgain?.()".into()
    };
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.eval(script);
    }
}

/// WebKit keeps a page near 60 pictures in a second, also on a screen with 120 or 144. Safari has a switch for it in its feature
/// flags, and this is the same switch. It is not a public interface: when a later macOS does not have it, nothing changes.
#[cfg(target_os = "macos")]
fn as_fast_as_the_screen(webview: *mut std::ffi::c_void) {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{msg_send, sel};
    use objc2_foundation::{NSArray, NSString};
    // SAFETY: the pointer is the WKWebView of the window, this is its thread, and each private method is asked for before its use
    unsafe {
        let view = &*webview.cast::<AnyObject>();
        let configuration: Retained<AnyObject> = msg_send![view, configuration];
        let preferences: Retained<AnyObject> = msg_send![&configuration, preferences];
        let class = preferences.class();
        let (lists, sets): (bool, bool) = (msg_send![class, respondsToSelector: sel!(_features)], msg_send![&preferences, respondsToSelector: sel!(_setEnabled:forFeature:)]);
        if !lists || !sets {
            return;
        }
        let features: Retained<NSArray<AnyObject>> = msg_send![class, _features];
        for feature in features.iter() {
            let key: Retained<NSString> = msg_send![&feature, key];
            if key.to_string() == "PreferPageRenderingUpdatesNear60FPSEnabled" {
                let _: () = msg_send![&preferences, _setEnabled: false, forFeature: &*feature];
            }
        }
    }
}

fn main() {
    // An MCP client such as Claude starts the program this way; it must not open a window
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    if words.first().is_some_and(|w| w == "mcp") {
        match words.get(1) {
            Some(data) => frc_app::mcp::stdio::run(data.as_ref()),
            None => eprintln!("frcdesign mcp <data directory>: copy the complete command from the settings of FRCDesign"),
        }
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let path = |name| std::env::var_os(name).map(PathBuf::from);
            let beside = std::env::current_exe()?.with_file_name(if cfg!(windows) { "frc-geometry.exe" } else { "frc-geometry" });
            let places = Places {
                geometry: path("FRC_GEOMETRY").unwrap_or(beside),
                data: match path("FRC_DATA") {
                    Some(p) => p,
                    None => app.path().app_data_dir()?,
                },
            };
            let core = Arc::new(App::new(places)?);
            core.start();
            app.manage(core);
            if let Some(file) = std::env::args_os().nth(1).map(PathBuf::from).filter(|p| p.exists()) {
                open_project(app.handle(), file);
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
                #[cfg(target_os = "macos")]
                let _ = window.with_webview(|w| as_fast_as_the_screen(w.inner()));
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            let WindowEvent::CloseRequested { api, .. } = event else { return };
            let app = window.app_handle().clone();
            if !dirty(&app.state::<Core>()) {
                return;
            }
            api.prevent_close();
            // The dialog must not wait on the thread of the window
            std::thread::spawn(move || {
                let core = app.state::<Core>();
                let turkish = matches!(core.invoke("settings", &Value::Null), Ok(Reply::Json(v)) if v["settings"]["language"] == "tr");
                let (text, yes, no) = if turkish {
                    ("Projede kaydedilmemiş değişiklikler var.", "Kaydetmeden kapat", "Vazgeç")
                } else {
                    ("The project has changes that are not saved.", "Close without saving", "Cancel")
                };
                if ask(&app, text, yes, no) {
                    app.exit(0);
                }
            });
        })
        .invoke_handler(tauri::generate_handler![request, choose_file, confirm, open_link, find_update, install_update])
        .build(tauri::generate_context!())
        .expect("the window did not start")
        .run(|app, event| match event {
            #[cfg(target_os = "macos")]
            RunEvent::Opened { urls } => {
                if let Some(path) = urls.first().and_then(|u| u.to_file_path().ok()) {
                    open_project(app, path);
                }
            }
            // Work that is not saved is in the recovery copy before the program ends
            RunEvent::Exit => {
                app.state::<Core>().autosave();
                app.state::<Core>().disconnect();
            }
            _ => {}
        });
}
