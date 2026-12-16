#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod clipboard;
mod files;
mod preview;
mod search;
mod shell;
mod store;
mod winsearch;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::UpdaterExt;

use search::{Item, Sources};
use store::{Settings, Store};

pub(crate) struct Core {
    pub(crate) sources: Sources,
    documents: PathBuf,
    home_roots: Vec<PathBuf>,
    /// Window that had focus before the search bar opened.
    previous: AtomicIsize,
    hotkey: Mutex<String>,
    apps_loaded: AtomicI64,
    fetching_rates: AtomicBool,
    /// Results handed to the page. Commands act on nothing else.
    pub(crate) issued: search::Issued,
}

pub(crate) type Shared<'a> = State<'a, Arc<Core>>;

#[derive(Serialize, Default)]
struct Reply {
    hide: bool,
    message: Option<String>,
}

#[derive(Serialize)]
struct Status {
    files: usize,
    indexing: bool,
    hotkey: String,
    plugins_dir: String,
    default_roots: Vec<String>,
}

fn reload_apps(core: &Arc<Core>) {
    let now = store::now();
    if now - core.apps_loaded.swap(now, Ordering::SeqCst) < 60 {
        return;
    }
    let core = core.clone();
    std::thread::spawn(move || {
        let apps = shell::list_apps();
        if let Ok(mut slot) = core.sources.apps.write() {
            *slot = apps;
        }
    });
}

/// Fetch exchange rates when they are older than 12 hours. Only the rate table
/// is requested; nothing the user types is sent.
fn refresh_rates(core: &Arc<Core>) {
    let store = core.sources.store.clone();
    let age = store::now() - store.get("rates_at").and_then(|s| s.parse().ok()).unwrap_or(0i64);
    if !store.settings().currency_online || age < 12 * 3600 || core.fetching_rates.swap(true, Ordering::SeqCst) {
        return;
    }
    let core = core.clone();
    std::thread::spawn(move || {
        #[derive(serde::Deserialize)]
        struct Response {
            rates: HashMap<String, f64>,
        }
        let response = ureq::get("https://open.er-api.com/v6/latest/USD")
            .call()
            .and_then(|mut r| r.body_mut().read_json::<Response>());
        if let Ok(r) = response {
            if let Ok(json) = serde_json::to_string(&r.rates) {
                store.set("rates", &json);
                store.set("rates_at", &store::now().to_string());
            }
        }
        core.fetching_rates.store(false, Ordering::SeqCst);
    });
}

fn start_indexer(core: &Core, settings: &Settings, snapshot: Option<PathBuf>, delay: std::time::Duration) {
    let mut roots: Vec<PathBuf> = if settings.roots.iter().all(|r| r.trim().is_empty()) {
        core.home_roots.clone()
    } else {
        settings.roots.iter().map(|r| PathBuf::from(r.trim())).collect()
    };
    roots.retain(|r| r.is_dir());
    roots.sort();
    roots.dedup_by(|child, parent| child.starts_with(parent.as_path()));
    let options = files::Options {
        roots,
        excluded: settings.excluded.clone(),
        background: settings.include_hidden,
        snapshot,
        delay,
    };
    files::start(core.sources.index.clone(), options);
}

fn place(window: &WebviewWindow, store: &Store) {
    let saved = store.get("position").and_then(|s| {
        let (x, y) = s.split_once(',')?;
        Some((x.parse::<i32>().ok()?, y.parse::<i32>().ok()?))
    });
    if let Some((x, y)) = saved {
        // Only if that point is still on a screen.
        if window.monitor_from_point(f64::from(x) + 40.0, f64::from(y) + 20.0).ok().flatten().is_some() {
            let _ = window.set_position(PhysicalPosition::new(x, y));
            return;
        }
    }
    let monitor = window
        .cursor_position()
        .ok()
        .and_then(|p| window.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten());
    if let (Some(m), Ok(size)) = (monitor, window.outer_size()) {
        let x = m.position().x + (m.size().width.saturating_sub(size.width) / 2) as i32;
        let y = m.position().y + (m.size().height as f64 * 0.2) as i32;
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
}

fn show(app: &AppHandle) {
    let core = app.state::<Arc<Core>>().inner().clone();
    let Some(window) = app.get_webview_window("main") else { return };
    if !window.is_visible().unwrap_or(false) {
        core.previous.store(shell::foreground_window(), Ordering::SeqCst);
        place(&window, &core.sources.store);
    }
    let _ = window.show();
    let _ = window.set_focus();
    core.issued.clear();
    let _ = window.emit("shown", ());
    reload_apps(&core);
    refresh_rates(&core);
}

fn toggle(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    if window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false) {
        let _ = window.hide();
    } else {
        show(app);
    }
}

/// Register the wanted shortcut, or a fallback if another program holds it.
fn register_hotkey(app: &AppHandle, wanted: &str) -> String {
    let shortcuts = app.global_shortcut();
    let _ = shortcuts.unregister_all();
    for key in [wanted, "Ctrl+Alt+Space", "Ctrl+Shift+Space"] {
        if shortcuts.register(key).is_ok() {
            return key.to_string();
        }
    }
    String::new()
}

/// Run-key value: quoted path plus `--hidden`, so login starts in the tray without a window.
fn autostart_command(exe: &std::path::Path) -> String {
    format!("\"{}\" --hidden", exe.display())
}

fn set_autostart(on: bool) -> Result<(), String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    // A test build must not replace the installed app's startup entry.
    if cfg!(debug_assertions) {
        return Ok(());
    }
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| e.to_string())?;
    let _ = key.delete_value("w-search"); // entry written under the old name
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_value("rl_search", &autostart_command(&exe)).map_err(|e| e.to_string())
    } else {
        let _ = key.delete_value("rl_search");
        Ok(())
    }
}

#[tauri::command]
async fn search(core: Shared<'_>, query: String, mode: String, scope: Option<String>) -> Result<Vec<Item>, String> {
    let items = search::search(&core.sources, &query, &mode, scope.as_deref());
    core.issued.record(&items);
    Ok(items)
}

/// Slower search inside file contents, merged into the list by the page.
#[tauri::command]
async fn search_content(core: Shared<'_>, query: String) -> Result<Vec<Item>, String> {
    let settings = core.sources.store.settings();
    let parsed = rl_search_core::query::Query::parse(&query, chrono::Local::now().date_naive());
    let words = parsed.words();
    if !settings.enabled("content") || words.chars().count() < 3 {
        return Ok(Vec::new());
    }
    let paths = tauri::async_runtime::spawn_blocking(move || winsearch::search(&words))
        .await
        .map_err(|e| e.to_string())??;
    let index = core.sources.index.entries.read().map_err(|e| e.to_string())?;
    let items: Vec<Item> = paths
        .iter()
        .filter_map(|p| {
            let path = Path::new(p);
            // The index already applies the excluded folders.
            let entry = index.get(path)?;
            let target = rl_search_core::query::Target {
                name: &entry.lower,
                is_dir: entry.is_dir,
                is_app: false,
                modified: entry.modified,
                created: entry.created,
            };
            // Filters apply; the words matched the contents, not the name.
            if !parsed.accepts(&target) {
                return None;
            }
            let mut item = search::file_item(path, entry.is_dir, 40);
            item.subtitle = format!("Contains “{}” · {}", parsed.words(), item.subtitle);
            Some(item)
        })
        .collect();
    core.issued.record(&items);
    Ok(items)
}

#[tauri::command]
async fn activate(app: AppHandle, core: Shared<'_>, item: Item, how: String, query: String) -> Result<Reply, String> {
    if !core.issued.allows(&item) {
        return Err("That result is out of date. Search again.".into());
    }
    let store = &core.sources.store;
    if !query.trim().is_empty() {
        store.add_history(query.trim());
    }
    if item.kind != "clip" && item.kind != "answer" && item.kind != "web" {
        store.record_use(&item.key);
    }
    let close = Reply { hide: true, message: None };
    let hide = || {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.hide();
        }
    };

    if how == "reveal" {
        let path = item.path.ok_or("Nothing to show")?;
        if path.starts_with("shell:") {
            return Err("Store apps have no file to show".into());
        }
        hide();
        shell::reveal(&path)?;
        return Ok(close);
    }

    match item.kind.as_str() {
        "answer" => {
            if item.data.is_empty() {
                return Ok(Reply::default());
            }
            clipboard::set_text(&item.data)?;
            Ok(Reply { hide: false, message: Some(format!("Copied {}", item.data)) })
        }
        "clip" => {
            let id: i64 = item.data.parse().map_err(|_| "Bad clipboard item")?;
            let clip = store.clip(id).ok_or("That item has expired")?;
            clipboard::restore(&clip)?;
            if how == "copy" {
                return Ok(Reply { hide: false, message: Some("Copied".into()) });
            }
            hide();
            shell::paste_into(core.previous.load(Ordering::SeqCst));
            Ok(close)
        }
        "action" => {
            if let Some(plugin) = actions::load_plugins(&core.sources.plugins_dir).into_iter().find(|p| p.id == item.data) {
                actions::run_plugin(&plugin, &core.sources.plugins_dir, &item.input)?;
                hide();
                return Ok(close);
            }
            // Hide first so focus returns before keys or screen capture.
            if item.data == "screenshot" {
                hide();
            }
            match actions::run(&item.data, &item.input, &core.documents)? {
                actions::Outcome::Done => {
                    hide();
                    Ok(close)
                }
                actions::Outcome::Message(m) => Ok(Reply { hide: false, message: Some(m) }),
                actions::Outcome::Timer(seconds) => {
                    let app = app.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(seconds));
                        let _ = app.notification().builder().title("rl_search").body("Timer finished").show();
                        show(&app);
                        let _ = app.emit("notice", "Timer finished");
                    });
                    let (m, s) = (seconds / 60, seconds % 60);
                    Ok(Reply { hide: false, message: Some(format!("Timer set for {m} min {s} s")) })
                }
            }
        }
        _ => {
            hide();
            // An app that is already running gets its window back, not a new one.
            if item.data.starts_with("shell:AppsFolder\\") && shell::focus_running(&item.data) {
                return Ok(close);
            }
            shell::open(&item.data)?;
            Ok(close)
        }
    }
}

#[tauri::command]
async fn icon(core: Shared<'_>, path: String) -> Result<Option<String>, String> {
    if !core.issued.allows_path(&path) {
        return Ok(None);
    }
    Ok(shell::icon(&path, 32, false))
}

#[tauri::command]
fn history(core: Shared<'_>) -> Vec<String> {
    core.sources.store.history()
}

#[tauri::command]
fn set_quick_key(core: Shared<'_>, action: String, keys: String) -> Result<(), String> {
    let keys = keys.trim().to_lowercase();
    if keys.chars().any(|c| !c.is_alphanumeric()) || keys.chars().count() > 8 {
        return Err("Use up to 8 letters or digits".into());
    }
    core.sources.store.set_quick_key(&action, &keys);
    Ok(())
}

#[tauri::command]
fn delete_clip(core: Shared<'_>, id: String) {
    if let Ok(id) = id.parse() {
        core.sources.store.delete_clip(id);
    }
}

#[tauri::command]
fn enable_clipboard(core: Shared<'_>) {
    let mut settings = core.sources.store.settings();
    settings.clipboard_enabled = true;
    core.sources.store.save_settings(&settings);
}

#[tauri::command]
fn clear_data(core: Shared<'_>, what: String) {
    match what.as_str() {
        "history" => core.sources.store.clear_history(),
        "quickkeys" => core.sources.store.reset_quick_keys(),
        "clipboard" => core.sources.store.clear_clips(),
        _ => {}
    }
}

#[tauri::command]
fn get_settings(core: Shared<'_>) -> Settings {
    core.sources.store.settings()
}

#[tauri::command]
fn save_settings(app: AppHandle, core: Shared<'_>, settings: Settings) -> Result<String, String> {
    let old = core.sources.store.settings();
    set_autostart(settings.autostart)?;
    core.sources.store.save_settings(&settings);
    if old.roots != settings.roots || old.excluded != settings.excluded || old.include_hidden != settings.include_hidden {
        start_indexer(&core, &settings, core.sources.snapshot.clone(), std::time::Duration::ZERO);
    }
    let mut note = "Settings saved".to_string();
    if old.hotkey != settings.hotkey {
        let active = register_hotkey(&app, &settings.hotkey);
        if active != settings.hotkey {
            note = format!("{} is not available, using {active}", settings.hotkey);
        }
        if let Ok(mut h) = core.hotkey.lock() {
            *h = active;
        }
    }
    refresh_rates(core.inner());
    Ok(note)
}

#[tauri::command]
fn status(core: Shared<'_>) -> Status {
    Status {
        files: core.sources.index.len(),
        indexing: core.sources.index.scanning.load(Ordering::SeqCst),
        hotkey: core.hotkey.lock().map(|h| h.clone()).unwrap_or_default(),
        plugins_dir: core.sources.plugins_dir.to_string_lossy().into_owned(),
        default_roots: core.home_roots.iter().map(|r| r.to_string_lossy().into_owned()).collect(),
    }
}

#[tauri::command]
fn open_plugins_folder(core: Shared<'_>) -> Result<(), String> {
    shell::open(&core.sources.plugins_dir.to_string_lossy())
}

/// Grow or shrink to fit the results. `height` is in page pixels and `zoom` is the
/// page's pixel ratio, which includes the Windows text size setting.
#[tauri::command]
fn resize(window: WebviewWindow, height: f64, zoom: f64) -> Result<(), String> {
    let width = window.inner_size().map_err(|e| e.to_string())?.width;
    let height = (height.clamp(64.0, 620.0) * zoom.clamp(0.5, 5.0)).ceil() as u32;
    window.set_size(PhysicalSize::new(width, height)).map_err(|e| e.to_string())
}

#[tauri::command]
fn hide(window: WebviewWindow) {
    let _ = window.hide();
}

/// Drag a file out of the results into another program.
#[tauri::command]
fn start_drag(window: WebviewWindow, core: Shared<'_>, path: String) -> Result<(), String> {
    if !core.issued.allows_path(&path) || !Path::new(&path).exists() {
        return Err("The file no longer exists".into());
    }
    let image = shell::icon_png(&path, 64, false).ok_or("No icon")?;
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let _ = drag::start_drag(
                &target,
                drag::DragItem::Files(vec![PathBuf::from(path)]),
                drag::Image::Raw(image),
                |_, _| {},
                drag::Options::default(),
            );
        })
        .map_err(|e| e.to_string())
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let data = app.path().app_data_dir()?;
    let plugins_dir = data.join("plugins");
    std::fs::create_dir_all(&plugins_dir)?;
    let db_path = data.join("rl_search.db");
    if !db_path.exists() {
        // carry over data from the app's old name (com.wsearch.app / w-search.db)
        if let Some(old) = data.parent().map(|p| p.join("com.wsearch.app").join("w-search.db")) {
            if old.exists() {
                let _ = std::fs::copy(&old, &db_path);
            }
        }
    }
    let store = Arc::new(Store::open(&db_path)?);

    let paths = app.path();
    let mut home_roots: Vec<PathBuf> = [
        paths.desktop_dir(),
        paths.document_dir(),
        paths.download_dir(),
        paths.picture_dir(),
        paths.audio_dir(),
        paths.video_dir(),
    ]
    .into_iter()
    .flatten()
    .collect();
    home_roots.extend(std::env::var_os("OneDrive").map(PathBuf::from));
    home_roots.push(paths.home_dir()?);
    home_roots.sort();
    home_roots.dedup_by(|child, parent| child.starts_with(parent.as_path()));
    let documents = paths.document_dir()?;

    let core = Arc::new(Core {
        sources: Sources {
            store: store.clone(),
            apps: RwLock::new(Vec::new()),
            index: Arc::new(files::Index::default()),
            plugins_dir,
            snapshot: Some(data.join("index.snap")),
        },
        documents,
        home_roots,
        previous: AtomicIsize::new(0),
        hotkey: Mutex::new(String::new()),
        apps_loaded: AtomicI64::new(0),
        fetching_rates: AtomicBool::new(false),
        issued: search::Issued::default(),
    });
    app.manage(core.clone());

    let mut settings = store.settings();
    let first_run = store.get("first_run_done").is_none();
    if first_run {
        // New installs start with Windows; later runs respect the user's choice.
        settings.autostart = true;
        store.save_settings(&settings);
        store.set("first_run_done", "1");
        let _ = app.notification().builder().title("rl_search")
            .body("rl_search starts with Windows. Change this in Settings.").show();
    }
    // Rewrites the entry when the exe moved or an update changed its path.
    if let Err(e) = set_autostart(settings.autostart) {
        eprintln!("autostart: {e}");
    }
    // Login start: search from the saved index now, rescan a little later.
    let hidden = std::env::args().any(|a| a == "--hidden");
    start_indexer(&core, &settings, core.sources.snapshot.clone(), std::time::Duration::from_secs(if hidden { 45 } else { 0 }));
    reload_apps(&core);
    refresh_rates(&core);
    clipboard::start(store, data.join("clipboard"));
    let active = register_hotkey(app.handle(), &settings.hotkey);
    if let Ok(mut h) = core.hotkey.lock() {
        *h = active;
    }

    let open = MenuItem::with_id(app, "open", "Open Search", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &settings_item, &quit])?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("rl_search")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show(app),
            "settings" => {
                show(app);
                let _ = app.emit("open-settings", ());
            }
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;

    watch_updates(app.handle().clone());

    // Show once on a normal start, so the user sees it is running.
    if !std::env::args().any(|a| a == "--hidden") {
        show(app.handle());
    }
    Ok(())
}

#[tauri::command]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[derive(Serialize, Clone)]
struct UpdateInfo {
    current: String,
    version: String,
    notes: String,
}

/// Ask the release feed for a newer version. The only place besides currency rates that uses the network.
async fn find_update(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())
}

fn info(u: &tauri_plugin_updater::Update) -> UpdateInfo {
    UpdateInfo { current: u.current_version.clone(), version: u.version.clone(), notes: u.body.clone().unwrap_or_default() }
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    Ok(find_update(&app).await?.as_ref().map(info))
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    let update = find_update(&app).await?.ok_or("Already up to date")?;
    let page = app.clone();
    let (mut received, mut sent) = (0u64, None);
    let on_chunk = move |chunk: usize, total: Option<u64>| {
        received += chunk as u64;
        // `None` when the server does not say how big the file is.
        let percent = total.filter(|t| *t > 0).map(|t| (received * 100 / t).min(100));
        // Chunks are small, so only tell the page when the number changes.
        if sent != Some(percent) {
            sent = Some(percent);
            let _ = page.emit("update-progress", percent);
        }
    };
    update.download_and_install(on_chunk, || {}).await.map_err(|e| e.to_string())?;
    app.restart()
}

/// At start (after the login rush) and then daily, tell the page when a newer version exists.
fn watch_updates(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(45));
        loop {
            let core = app.state::<Arc<Core>>().inner().clone();
            if core.sources.store.settings().auto_update {
                if let Ok(Some(u)) = tauri::async_runtime::block_on(find_update(&app)) {
                    let _ = app.emit("update-available", info(&u));
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(24 * 3600));
        }
    });
}

fn main() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("navigation-guard")
                .on_navigation(|_, url| url.host_str() == Some("tauri.localhost"))
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state() == ShortcutState::Pressed {
                        toggle(app);
                    }
                })
                .build(),
        )
        .setup(setup)
        .on_window_event(|window, event| {
            let core = window.state::<Arc<Core>>();
            match event {
                WindowEvent::Focused(false) => {
                    let _ = window.hide();
                }
                WindowEvent::Moved(p) if window.is_visible().unwrap_or(false) => {
                    core.sources.store.set("position", &format!("{},{}", p.x, p.y));
                }
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let _ = window.hide();
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            search,
            search_content,
            activate,
            icon,
            preview::preview,
            history,
            set_quick_key,
            delete_clip,
            enable_clipboard,
            clear_data,
            get_settings,
            save_settings,
            check_update,
            install_update,
            app_version,
            status,
            open_plugins_folder,
            resize,
            hide,
            start_drag
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("rl_search could not start: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_runs_hidden() {
        let cmd = autostart_command(std::path::Path::new(r"C:\Apps\rl search\rl_search.exe"));
        assert_eq!(cmd, r#""C:\Apps\rl search\rl_search.exe" --hidden"#);
    }
}
