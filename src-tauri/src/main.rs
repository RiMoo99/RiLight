// RiLight desktop shell (Tauri). The whole UI is ui/index.html, embedded in the exe.
// This file only does what a web page cannot: open files given by Explorer, save with the
// Windows "Save as" dialog, link .rilight files to this exe, and update itself from GitHub.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod update;

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::{
    ipc::{InvokeBody, Request, Response},
    AppHandle, Emitter, Manager, State, WebviewWindow,
};
use tauri_plugin_dialog::DialogExt;

const OPENABLE: &[&str] = &["rilight", "png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff", "avif"];

#[derive(Default)]
struct Shared {
    /// Files passed on the command line, waiting for the page to ask for them.
    pending: Mutex<Vec<String>>,
    /// The page may read only files that Explorer handed to us...
    readable: Mutex<HashSet<PathBuf>>,
    /// ...and write only files the user picked in the Save dialog.
    writable: Mutex<HashSet<PathBuf>>,
    last_dir: Mutex<HashMap<String, PathBuf>>,
    update: Mutex<update::Status>,
}

fn files_from<I: IntoIterator<Item = String>>(args: I, cwd: &Path) -> Vec<PathBuf> {
    args.into_iter()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .map(|a| {
            let p = PathBuf::from(&a);
            if p.is_absolute() { p } else { cwd.join(p) }
        })
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| OPENABLE.contains(&e.to_ascii_lowercase().as_str()))
                    .unwrap_or(false)
        })
        .collect()
}

/// Files handed to us by Explorer may be read; a project opened that way may also be saved back in place.
fn allow_read(st: &Shared, files: &[PathBuf]) -> Vec<String> {
    let mut r = st.readable.lock().unwrap();
    let mut w = st.writable.lock().unwrap();
    files
        .iter()
        .map(|p| {
            r.insert(p.clone());
            if p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("rilight")).unwrap_or(false) {
                w.insert(p.clone());
            }
            p.to_string_lossy().into_owned()
        })
        .collect()
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/* ---------- commands for the page ---------- */

#[tauri::command]
fn take_pending(st: State<'_, Shared>) -> Vec<String> {
    std::mem::take(&mut *st.pending.lock().unwrap())
}

#[tauri::command]
fn read_file(st: State<'_, Shared>, path: String) -> Result<Response, String> {
    let p = PathBuf::from(&path);
    if !st.readable.lock().unwrap().contains(&p) {
        return Err("Không được phép đọc tệp này.".into());
    }
    let bytes = fs::read(&p).map_err(|e| e.to_string())?;
    Ok(Response::new(bytes))
}

#[tauri::command]
async fn pick_save_path(
    app: AppHandle,
    window: WebviewWindow,
    st: State<'_, Shared>,
    kind: String,
    name: String,
) -> Result<Option<String>, String> {
    let project = kind == "project";
    let file_name = Path::new(&name)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "RiLight".into());
    let start_dir = st.last_dir.lock().unwrap().get(&kind).cloned().or_else(|| {
        if project { app.path().document_dir().ok() } else { app.path().picture_dir().ok() }
    });
    let mut dialog = app
        .dialog()
        .file()
        .set_parent(&window)
        .set_title(if project { "Lưu dự án RiLight" } else { "Xuất ảnh PNG" })
        .set_file_name(&file_name);
    dialog = if project {
        dialog.add_filter("Dự án RiLight", &["rilight"])
    } else {
        dialog.add_filter("Ảnh PNG", &["png"])
    };
    if let Some(dir) = start_dir {
        dialog = dialog.set_directory(dir);
    }
    let Some(picked) = dialog.blocking_save_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        st.last_dir.lock().unwrap().insert(kind, parent.to_path_buf());
    }
    st.writable.lock().unwrap().insert(path.clone());
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
fn write_file(st: State<'_, Shared>, request: Request<'_>) -> Result<(), String> {
    let InvokeBody::Raw(data) = request.body() else {
        return Err("Thiếu dữ liệu để ghi.".into());
    };
    let path = request
        .headers()
        .get("x-path")
        .and_then(|v| v.to_str().ok())
        .map(pct_decode)
        .ok_or("Thiếu đường dẫn tệp.")?;
    let p = PathBuf::from(path);
    if !st.writable.lock().unwrap().contains(&p) {
        return Err("Không được phép ghi tệp này.".into());
    }
    fs::write(&p, data).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_fullscreen(window: WebviewWindow, on: bool) -> Result<(), String> {
    window.set_fullscreen(on).map_err(|e| e.to_string())
}

#[tauri::command]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
fn update_status(st: State<'_, Shared>) -> update::Status {
    st.update.lock().unwrap().clone()
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<update::Status, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || run_check(&handle))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn apply_update(app: AppHandle) -> Result<(), String> {
    let p = update::Paths::current().ok_or("Không tìm thấy RiLight.exe.")?;
    update::swap_and_spawn(&p, &[])?;
    app.exit(0);
    Ok(())
}

fn run_check(app: &AppHandle) -> update::Status {
    let st = app.state::<Shared>();
    {
        let cur = st.update.lock().unwrap();
        if cur.state == "ready" || cur.state == "checking" {
            return cur.clone();
        }
    }
    *st.update.lock().unwrap() = update::Status { state: "checking".into(), ..Default::default() };
    let status = match update::Paths::current() {
        Some(p) => update::check(&app.package_info().version.to_string(), update::API, &p),
        None => update::Status { state: "error".into(), message: "Không tìm thấy RiLight.exe.".into(), ..Default::default() },
    };
    *st.update.lock().unwrap() = status.clone();
    if status.state == "ready" {
        let _ = app.emit("update-ready", &status);
    }
    status
}

/* ---------- Windows only ---------- */

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, item1: *const c_void, item2: *const c_void);
    }

    /// Waits (up to 15 s) for the process that started us to exit; used right after an update.
    pub fn wait_pid(pid: u32) {
        const SYNCHRONIZE: u32 = 0x0010_0000;
        unsafe {
            let h = OpenProcess(SYNCHRONIZE, 0, pid);
            if !h.is_null() {
                WaitForSingleObject(h, 15_000);
                CloseHandle(h);
            }
        }
    }

    /// Links .rilight files to this exe for the current Windows user (no admin rights needed).
    pub fn register_file_type() -> std::io::Result<()> {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let exe = std::env::current_exe()?;
        let exe = exe.to_string_lossy();
        // The .rilight icon: the lamp on a transparent background, kept beside the user's data
        // (the updater replaces only RiLight.exe, so the icon travels inside it).
        const FILE_ICON: &[u8] = include_bytes!("../icons/rilight-file.ico");
        let mut changed = false;
        let icon = std::env::var_os("LOCALAPPDATA")
            .map(|d| std::path::PathBuf::from(d).join("RiLight").join("rilight-file.ico"))
            .and_then(|path| {
                if std::fs::read(&path).ok().as_deref() != Some(FILE_ICON) {
                    std::fs::create_dir_all(path.parent()?).ok()?;
                    std::fs::write(&path, FILE_ICON).ok()?;
                    changed = true;
                }
                Some(format!("\"{}\",0", path.to_string_lossy()))
            })
            .unwrap_or_else(|| format!("\"{exe}\",0"));
        let want: [(&str, String); 4] = [
            (r"Software\Classes\.rilight", "RiLight.Project".into()),
            (r"Software\Classes\RiLight.Project", "Dự án RiLight".into()),
            (r"Software\Classes\RiLight.Project\DefaultIcon", icon),
            (r"Software\Classes\RiLight.Project\shell\open\command", format!("\"{exe}\" \"%1\"")),
        ];
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for (path, value) in want.iter() {
            let (key, _) = hkcu.create_subkey(path)?;
            let current: String = key.get_value("").unwrap_or_default();
            if &current != value {
                key.set_value("", value)?;
                changed = true;
            }
        }
        if changed {
            const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, 0, std::ptr::null(), std::ptr::null()) };
        }
        Ok(())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Started by an update: let the old process finish first.
    #[cfg(windows)]
    if let Some(pid) = args.iter().find_map(|a| a.strip_prefix("--wait-pid=")).and_then(|s| s.parse::<u32>().ok()) {
        win::wait_pid(pid);
    }

    // An update downloaded last time and not applied yet: switch to it before showing anything.
    let no_update = std::env::var_os("RILIGHT_NO_UPDATE").is_some();
    if let Some(p) = update::Paths::current() {
        update::cleanup(&p);
        if !no_update {
            if let Some(m) = update::ready_manifest(&p) {
                if update::cmp_ver(&m.version, env!("CARGO_PKG_VERSION")).is_gt() {
                    let rest: Vec<String> = args.iter().skip(1).filter(|a| !a.starts_with("--wait-pid=")).cloned().collect();
                    if update::swap_and_spawn(&p, &rest).is_ok() {
                        return;
                    }
                } else {
                    let _ = fs::remove_file(&p.new);
                    let _ = fs::remove_file(&p.marker);
                }
            }
        }
    }

    let cwd = std::env::current_dir().unwrap_or_default();
    let first_files = files_from(args.clone(), &cwd);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let st = app.state::<Shared>();
            let files = allow_read(&st, &files_from(argv, Path::new(&cwd)));
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            if !files.is_empty() {
                let _ = app.emit("open-paths", files);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(Shared::default())
        .setup(move |app| {
            let st = app.state::<Shared>();
            let names = allow_read(&st, &first_files);
            *st.pending.lock().unwrap() = names;
            #[cfg(windows)]
            std::thread::spawn(|| {
                let _ = win::register_file_type();
            });
            if !no_update {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(5));
                    run_check(&handle);
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            take_pending,
            read_file,
            pick_save_path,
            write_file,
            set_fullscreen,
            app_version,
            update_status,
            check_update,
            apply_update
        ])
        .run(tauri::generate_context!())
        .expect("RiLight không khởi động được");
}
