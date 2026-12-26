#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod bridge;
mod channel;
mod creative;
mod daily;
mod db;
mod jc_local;
mod mail_archive;
#[cfg(debug_assertions)]
mod mobile_test;
mod model;
mod power;
mod quote;
mod skills;
mod workbook;
mod writing;

use channel::Channel;
use serde::Serialize;
use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tauri::Manager;

type Result<T> = std::result::Result<T, String>;
#[tauri::command]
async fn save_outreach_html(window: tauri::WebviewWindow, path: String, html: String) -> Result<()> {
    if window.label() != "main" || html.len() > 250_000 {
        return Err("无法保存这份 HTML 邮件。".into());
    }
    let path = PathBuf::from(path);
    if !path.is_absolute() || !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("html")) {
        return Err("请选择有效的 HTML 保存位置。".into());
    }
    blocking(move || {
        let parent = path.parent().ok_or("请选择有效的 HTML 保存位置。")?;
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(err)?;
        file.write_all(html.as_bytes()).map_err(err)?;
        file.persist(path).map_err(err)?;
        Ok(())
    }).await
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(err)?
}
#[cfg(debug_assertions)]
static QUOTE_SMOKE_HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
fn home() -> Result<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(p) = QUOTE_SMOKE_HOME.get() { return Ok(p.clone()); }
    #[cfg(test)]
    if let Some(p) = TEST_HOME.with(|h| h.borrow().clone()) {
        return Ok(p);
    }
    dirs::data_local_dir()
        .map(|p| p.join(Channel::current().data_folder()))
        .ok_or_else(|| "无法定位本地数据目录".into())
}
fn open_desktop_lock(dir: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("desktop.lock"))
}
fn desktop_is_running() -> bool {
    let Ok(dir) = home() else {
        return false;
    };
    let Ok(probe) = OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.join("desktop.lock"))
    else {
        return false;
    };
    matches!(probe.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}
fn lifecycle(dir: &Path, event: &str) {
    let target = dir.join("desktop-session.log");
    let truncate = std::fs::metadata(&target).is_ok_and(|m| m.len() >= 65536);
    if let Ok(mut log) = OpenOptions::new()
        .create(true)
        .write(true)
        .append(!truncate)
        .truncate(truncate)
        .open(target)
    {
        let epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let _ = writeln!(log, "{epoch} pid={} {event}", std::process::id());
    }
}
fn desktop_start_error(dir: &Path, build: &str, phase: &str, error: impl std::fmt::Display) {
    let message = format!("{build} startup-failed ({phase}): {error}");
    lifecycle(dir, &message.replace(['\r', '\n'], " "));
    eprintln!("{message}");
}

// Keep the alternate renderer profile separate from both the original profile and the databases.
#[derive(Default)]
struct DesktopWebviewProfile(std::sync::OnceLock<PathBuf>);

fn webview_profile<'a>(
    app: &tauri::AppHandle,
    builder: tauri::WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle>,
) -> tauri::WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle> {
    match app.state::<DesktopWebviewProfile>().0.get() {
        Some(path) => builder.data_directory(path.clone()),
        None => builder,
    }
}

#[cfg(windows)]
fn select_repair_profile(app: &tauri::AppHandle, root: &Path) -> Result<()> {
    let path = root.join("WebViewRecovery");
    std::fs::create_dir_all(&path).map_err(err)?;
    let _ = app.state::<DesktopWebviewProfile>().0.set(path);
    Ok(())
}
#[cfg(test)]
thread_local! {
    static TEST_HOME: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}
#[derive(Default)]
struct Worker(AtomicBool);
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    test_version: bool,
    key_saved: bool,
    base_url: &'static str,
    model: String,
    reasoning: &'static str,
    bridge_status: &'static str,
    bridge_version: &'static str,
    concurrency: usize,
    lookup_protection: db::LookupProtection,
    background_run_enabled: bool,
    keep_awake_status: power::Status,
}
#[tauri::command]
async fn settings(app: tauri::AppHandle) -> Result<Settings> {
    blocking(move || {
        Ok(Settings {
            test_version: Channel::current() == Channel::Test,
            key_saved: model::key()?.is_some(),
            base_url: model::BASE_URL,
            model: db::selected_model()?,
            reasoning: model::REASONING,
            bridge_status: db::browser_status(bridge::expected_version())?,
            bridge_version: bridge::expected_version(),
            concurrency: db::concurrency()?,
            lookup_protection: db::lookup_protection()?,
            background_run_enabled: db::background_run_enabled()?,
            keep_awake_status: app.state::<power::KeepAwake>().status(),
        })
    })
    .await
}
#[tauri::command]
async fn save_concurrency(value: usize) -> Result<()> {
    blocking(move || db::set_concurrency(value)).await
}
#[tauri::command]
async fn quote_number_settings(prefix: Option<String>, next: Option<i64>) -> Result<serde_json::Value> {
    blocking(move || quote::store::number_settings(prefix.as_deref(), next)).await
}
#[tauri::command]
async fn quote_autosave_settings(window:tauri::WebviewWindow, app:tauri::AppHandle, seconds:Option<i64>)->Result<i64>{
    if window.label()!="main" {return Err("请在主窗口设置自动保存".into());}
    let value=blocking(move||quote::store::autosave_seconds(seconds)).await?;
    if seconds.is_some(){let _=tauri::Emitter::emit(&app,"quote-autosave-seconds",value);}
    Ok(value)
}
#[tauri::command]
async fn finish_desktop_close(window: tauri::WebviewWindow, app: tauri::AppHandle) -> Result<()> {
    if window.label()!="main" {return Err("请从主窗口退出".into());}
    app.state::<mail_archive::Archive>().check_can_close()?;
    app.state::<creative::Studio>().check_idle()?;
    for label in ["creative", "creative-image"] {
        if let Some(window) = app.get_webview_window(label) { let _ = window.destroy(); }
    }
    quote::close_all(&app);
    window.destroy().map_err(err)?;
    app.exit(0);
    Ok(())
}
#[tauri::command]
async fn save_lookup_protection(enabled: bool, threshold: u32) -> Result<()> {
    blocking(move || db::set_lookup_protection(enabled, threshold)).await
}
#[tauri::command]
async fn save_background_run(enabled: bool) -> Result<()> {
    blocking(move || db::set_background_run(enabled)).await
}
#[tauri::command]
async fn save_key(api_key: String) -> Result<()> {
    blocking(move || model::save(&api_key)).await
}
#[tauri::command]
async fn list_models() -> Result<Vec<String>> {
    model::list().await
}
#[tauri::command]
async fn save_model(model: String) -> Result<()> {
    blocking(move || db::set_model(&model)).await
}
#[tauri::command]
async fn test_model(connection_only: Option<bool>) -> Result<()> {
    let selected = blocking(db::selected_model).await?;
    if connection_only == Some(true) {
        let key = blocking(model::key).await?.ok_or("请先保存 API Key。")?;
        return model::compatible_probe(model::BASE_URL, &key, &selected).await;
    }
    model::test(&selected).await
}
#[tauri::command]
async fn inspect(path: String) -> Result<Vec<String>> {
    tauri::async_runtime::spawn_blocking(move || workbook::sheets(Path::new(&path)))
        .await
        .map_err(err)?
}
#[tauri::command]
async fn inspect_columns(
    path: String,
    sheet: String,
    mapping: workbook::Columns,
) -> Result<workbook::SheetPreview> {
    tauri::async_runtime::spawn_blocking(move || {
        workbook::preview(Path::new(&path), &sheet, mapping)
    })
    .await
    .map_err(err)?
}
#[tauri::command]
async fn import_file(
    path: String,
    sheet: String,
    template: Option<String>,
    routes: Option<String>,
    mapping: workbook::Columns,
    unversioned_round: Option<i64>,
) -> Result<i64> {
    tauri::async_runtime::spawn_blocking(move || {
        let t = writing::Template::read(template.as_deref().map(Path::new))?;
        let r = match routes {
            Some(p) => std::fs::read_to_string(p).map_err(err)?,
            None => include_str!("../../resources/routes.txt").to_string(),
        };
        let r: String = r
            .chars()
            .filter(|c| !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}'))
            .collect();
        if r.trim().is_empty() || r.chars().count() > 30000 {
            return Err("模板或航线文件为空，或超过参考资料长度限制".into());
        }
        db::import_named(
            Path::new(&path),
            &sheet,
            &t.text,
            &t.name,
            &r,
            mapping,
            unversioned_round,
        )
    })
    .await
    .map_err(err)?
}
#[tauri::command]
async fn jobs() -> Result<Vec<db::Job>> {
    blocking(move || db::jobs()).await
}
#[tauri::command]
async fn job_detail(
    id: i64,
    offset: usize,
    filter: String,
    search: String,
    page_size: usize,
    round: Option<i64>,
) -> Result<db::Detail> {
    blocking(move || db::detail_round(id, offset, &filter, &search, page_size, round)).await
}
#[tauri::command]
async fn processing_location(id: i64, page_size: usize) -> Result<Option<db::ProcessingLocation>> {
    blocking(move || db::processing_location(id, page_size)).await
}
#[tauri::command]
async fn pause_job(id: i64) -> Result<()> {
    blocking(move || db::pause(id)).await
}
#[tauri::command]
async fn stop_job(id: i64) -> Result<()> {
    blocking(move || db::stop(id)).await
}
#[tauri::command]
async fn retry_lookups(id: i64) -> Result<usize> {
    blocking(move || db::retry_lookups(id)).await
}
fn ensure_key() -> Result<()> {
    if model::key()?.is_none() {
        return Err("请先在模型设置保存 API Key".into());
    }
    Ok(())
}
#[tauri::command]
async fn retry_review_and_continue(id: i64) -> Result<usize> {
    blocking(move || {
        ensure_key()?;
        db::retry_review_and_continue(id)
    })
    .await
}
#[tauri::command]
async fn resume_job(id: i64) -> Result<()> {
    blocking(move || {
        ensure_key()?;
        db::resume_run(id)
    })
    .await
}
#[tauri::command]
async fn filter_remaining_job(
    id: i64,
    source: db::RunSource,
    regenerate_existing: bool,
) -> Result<()> {
    blocking(move || {
        ensure_key()?;
        db::filter_remaining(id, source, regenerate_existing)
    })
    .await
}
#[tauri::command]
async fn run_job(
    id: i64,
    limit: usize,
    start_row: usize,
    regenerate_existing: bool,
    replace_pending: bool,
    source: db::RunSource,
) -> Result<()> {
    blocking(move || {
        ensure_key()?;
        db::run_scope(
            id,
            limit,
            start_row,
            regenerate_existing,
            replace_pending,
            source,
        )
    })
    .await
}
#[tauri::command]
async fn regenerate_job(id: i64, mode: String, next: Option<db::rounds::Next>) -> Result<usize> {
    blocking(move || {
        ensure_key()?;
        db::run_round(id, &mode, next)
    })
    .await
}
#[tauri::command]
async fn writing_setup(id: i64, round: Option<i64>) -> Result<db::rounds::Setup> {
    blocking(move || db::rounds::setup(id, round)).await
}
#[tauri::command]
fn default_writing_rules() -> writing::Rules {
    writing::Rules::default()
}
#[tauri::command]
async fn inspect_template(path: Option<String>) -> Result<writing::Template> {
    tauri::async_runtime::spawn_blocking(move || {
        writing::Template::read(path.as_deref().map(Path::new))
    })
    .await
    .map_err(err)?
}
#[tauri::command]
async fn save_template(id: i64, path: Option<String>) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        db::rounds::set_template(id, writing::Template::read(path.as_deref().map(Path::new))?)
    })
    .await
    .map_err(err)?
}
#[tauri::command]
async fn save_writing_rules(id: i64, rules: writing::Rules) -> Result<()> {
    blocking(move || db::rounds::set_rules(id, rules)).await
}
#[tauri::command]
async fn company_versions(id: i64, company: i64) -> Result<Vec<db::rounds::Version>> {
    blocking(move || db::rounds::history(id, company)).await
}
#[tauri::command]
async fn delete_draft_history(id: i64, round: Option<i64>, company: Option<i64>) -> Result<usize> {
    blocking(move || db::rounds::delete_history(id, round, company)).await
}
#[tauri::command]
async fn enqueue_regeneration(id: i64, companies: Vec<i64>) -> Result<db::Enqueued> {
    blocking(move || {
        ensure_key()?;
        db::enqueue_regeneration(id, &companies)
    })
    .await
}
#[tauri::command]
async fn run_queued(id: i64) -> Result<()> {
    blocking(move || {
        ensure_key()?;
        db::run_queued(id)
    })
    .await
}
#[tauri::command]
async fn company_detail(id: i64, company: i64) -> Result<db::Company> {
    blocking(move || db::company_detail(id, company)).await
}
#[tauri::command]
async fn set_companies_skipped(id: i64, companies: Vec<i64>, skipped: bool) -> Result<usize> {
    blocking(move || db::set_companies_skipped(id, &companies, skipped)).await
}
#[tauri::command]
async fn retry_item(id: i64, company: i64) -> Result<()> {
    blocking(move || db::retry(id, company)).await
}
#[tauri::command]
async fn save_profile(id: i64, company: i64, profile: db::Profile) -> Result<()> {
    blocking(move || db::manual(id, company, profile)).await
}
#[tauri::command]
async fn export_job(
    id: i64,
    path: String,
    round: Option<i64>,
    mode: Option<workbook::ExportMode>,
) -> Result<()> {
    blocking(move || {
        db::export_round(id, Path::new(&path), round, mode.unwrap_or_default())
    })
    .await
}
#[tauri::command]
async fn chrome_setup(app: tauri::AppHandle, browser: Option<String>) -> Result<String> {
    blocking(move || bridge::install(&app,browser.as_deref().unwrap_or("chrome"))).await
}

struct Flight {
    id: i64,
    revision: i64,
    heartbeat: std::time::Instant,
    handle: tauri::async_runtime::JoinHandle<()>,
}
async fn process(app: tauri::AppHandle) {
    let mut flights: Vec<Flight> = Vec::new();
    while app.state::<Worker>().0.load(Ordering::Relaxed) {
        // The Chrome host may be searching even when there is no generation flight.
        if let Ok(required) = db::background_run_required() {
            app.state::<power::KeepAwake>().update(required);
        }

        let mut index = 0;
        while index < flights.len() {
            let f = &mut flights[index];
            if f.handle.inner().is_finished() {
                let _ = flights.swap_remove(index).handle.await;
                continue;
            }
            if matches!(
                db::attempt_active(f.id, f.revision, "generating"),
                Ok(false)
            ) {
                let cancelled = flights.swap_remove(index);
                cancelled.handle.abort();
                let _ = cancelled.handle.await;
                continue;
            }
            if f.heartbeat.elapsed().as_secs() >= 20 {
                let _ = db::renew_generation(f.id, f.revision);
                f.heartbeat = std::time::Instant::now();
            }
            index += 1;
        }
        while flights.len() < db::MAX_CONCURRENCY {
            match db::take_generation() {
                Ok(Some(item)) => {
                    let (id, revision) = (item.id, item.rev);
                    let handle = tauri::async_runtime::spawn(async move {
                        let result = model::draft(&item).await;
                        if let Err(e) = db::finish_generation(&item, result) {
                            let _ = db::pause_running(&format!("保存开发信失败：{e}"));
                        }
                    });
                    flights.push(Flight {
                        id,
                        revision,
                        heartbeat: std::time::Instant::now(),
                        handle,
                    });
                }
                Ok(None) => break,
                Err(e) => {
                    let _ = db::pause_running(&format!("处理队列异常：{e}。"));
                    break;
                }
            }
        }
        let delay = if flights.is_empty() { 700 } else { 250 };
        let _ = tauri::async_runtime::spawn_blocking(move || {
            std::thread::sleep(std::time::Duration::from_millis(delay))
        })
        .await;
    }
    for f in flights {
        f.handle.abort();
    }
}
fn main() {
    let mut context = tauri::generate_context!();
    Channel::initialize(&context.config().identifier);
    let channel = Channel::current();
    #[cfg(debug_assertions)]
    let smoke = channel == Channel::Test && std::env::var_os("CHIMON_QUOTE_SMOKE").is_some();
    #[cfg(debug_assertions)]
    let _smoke_data = if smoke {
        let temp = tempfile::Builder::new().prefix("chimon-quote-smoke-").tempdir().expect("temporary test data directory");
        let _ = QUOTE_SMOKE_HOME.set(temp.path().to_path_buf());
        Some(temp)
    } else { None };
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--mobile-test-worker") {
        if channel != Channel::Test { std::process::exit(2); }
        let initialize = if smoke { db::initialize().and_then(|_| quote::store::initialize()) } else { Ok(()) };
        if let Err(error) = initialize.and_then(|_| mobile_test::serve()) { eprintln!("{error}"); std::process::exit(1); }
        return;
    }
    if let Some(origin) = std::env::args()
        .skip(1)
        .find(|arg| arg.starts_with("chrome-extension://"))
    {
        if origin == bridge::origin(channel) {
            bridge::serve();
        }
        return;
    }
    let firefox_args:Vec<_>=std::env::args_os().skip(1).collect();
    if let [path,id]=firefox_args.as_slice()
        && id==bridge::firefox_id(channel)
        && home().is_ok_and(|dir|Path::new(path).canonicalize().ok().zip(dir.join("firefox-host.json").canonicalize().ok()).is_some_and(|(a,b)|a==b)) {
        bridge::serve();
        return;
    }
    let dir = match home() {
        Ok(dir) => dir,
        Err(error) => { eprintln!("无法定位工作台资料目录：{error}"); return; }
    };
    if let Err(error) = std::fs::create_dir_all(&dir) {
        eprintln!("无法准备工作台资料目录 {}：{error}", dir.display());
        return;
    }
    let lock = match open_desktop_lock(&dir) {
        Ok(lock) => lock,
        Err(error) => { eprintln!("无法打开工作台运行锁 {}：{error}", dir.join("desktop.lock").display()); return; }
    };
    let mut attempts = 0;
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) if attempts < 20 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(75));
            }
            Err(error) => {
                desktop_start_error(&dir, context.config().identifier.as_str(), "desktop lock", error);
                return;
            }
        }
    }
    let build = format!("{} {} {}", context.config().identifier,
        context.config().version.as_deref().unwrap_or(env!("CARGO_PKG_VERSION")),
        if cfg!(debug_assertions) { "debug" } else { "release" });
    lifecycle(&dir, &format!("desktop-start: {build}"));
    let fallback = std::panic::take_hook();
    let panic_dir = dir.clone();
    std::panic::set_hook(Box::new(move |info| {
        lifecycle(&panic_dir, "rust-panic");
        fallback(info);
    }));
    // Tauri's automatic window creation panics on a WebView initialization error.
    // Use the same window configs in setup, where failures can end this launch normally.
    let mut startup_windows = Vec::new();
    for config in &mut context.config_mut().app.windows {
        if config.create {
            startup_windows.push(config.clone());
            config.create = false;
        }
    }
    let startup_dir = dir.clone();
    let startup_build = build.clone();
    #[cfg(windows)]
    let repair_on_launch = std::env::args_os().skip(1).any(|arg| arg == "--repair-webview-profile");
    #[cfg(windows)]
    let default_profile = std::env::args_os().skip(1).any(|arg| arg == "--default-webview-profile");
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(DesktopWebviewProfile::default())
        .manage(quote::Windows::default())
        .manage(mail_archive::Archive::default())
        .manage(creative::Studio::default())
        .manage(Worker::default())
        .manage(power::KeepAwake::default())
        .setup(move |app| {
            #[cfg(windows)]
            let profile_root = app.path().app_local_data_dir().ok();
            #[cfg(windows)]
            let prefer_repair = profile_root.as_ref().is_some_and(|p| p.join("prefer-webview-recovery").is_file());
            #[cfg(windows)]
            if !default_profile && (repair_on_launch || prefer_repair)
                && let Some(root) = &profile_root
                && let Err(error) = select_repair_profile(app.handle(), root)
            { lifecycle(&startup_dir, &format!("WebView recovery profile unavailable: {error}")); }
            for config in &startup_windows {
                let create = || tauri::WebviewWindowBuilder::from_config(app.handle(), config)
                    .and_then(|builder| webview_profile(app.handle(), builder).build());
                let window = create();
                #[cfg(windows)]
                let window = if let Err(error) = &window
                    && error.to_string().to_ascii_uppercase().contains("0X8000FFFF")
                    && let Some(root) = &profile_root
                    && app.state::<DesktopWebviewProfile>().0.get().is_none()
                    && std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_none()
                {
                    lifecycle(&startup_dir, "WebView profile failed with 0x8000FFFF; trying recovery profile");
                    match select_repair_profile(app.handle(), root) {
                        Ok(()) => create(),
                        Err(error) => {
                            lifecycle(&startup_dir, &format!("WebView recovery profile unavailable: {error}"));
                            window
                        }
                    }
                } else { window };
                if let Err(error) = window {
                    desktop_start_error(&startup_dir, &startup_build, "WebView initialization", error);
                    app.handle().exit(1);
                    return Ok(());
                }
            }
            if app.state::<DesktopWebviewProfile>().0.get().is_some() {
                lifecycle(&startup_dir, "WebView recovery profile active");
            }
            if let Err(error) = quote::store::initialize()
                .and_then(|_| db::initialize())
                .and_then(|_| db::recover()) {
                desktop_start_error(&startup_dir, &startup_build, "data initialization", error);
                app.handle().exit(1);
                return Ok(());
            }
            #[cfg(windows)]
            if let Some(root) = &profile_root {
                let marker = root.join("prefer-webview-recovery");
                if app.state::<DesktopWebviewProfile>().0.get().is_some() {
                    let _ = std::fs::write(marker, "recovery");
                } else if default_profile {
                    let _ = std::fs::remove_file(marker);
                }
            }
            #[cfg(debug_assertions)]
            if smoke && let Err(error) = quote::smoke(app.handle()) {
                desktop_start_error(&startup_dir, &startup_build, "test fixture", error);
                app.handle().exit(1);
                return Ok(());
            }
            app.state::<Worker>().0.store(true, Ordering::Relaxed);
            tauri::async_runtime::spawn(process(app.handle().clone()));
            lifecycle(&startup_dir, "desktop-ready");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            save_outreach_html,
            skills::skill_workbench,
            jc_local::jc_local,
            mail_archive::mail_archive,
            daily::daily_board,
            daily::daily_change,
            quote::quote_api,
            settings,
            quote_number_settings,
            quote_autosave_settings,
            jc_local::storage_locations,
            quote::ai::quote_model_settings,
            quote::ai::quote_model_connection,
            quote::clipboard::quote_clipboard_image,
            finish_desktop_close,
            creative::creative_open,
            creative::creative_providers,
            creative::creative_export,
            creative::creative_import,
            creative::creative_settings,
            save_key,
            save_concurrency,
            save_lookup_protection,
            save_background_run,
            list_models,
            save_model,
            test_model,
            inspect,
            inspect_columns,
            import_file,
            jobs,
            job_detail,
            processing_location,
            pause_job,
            stop_job,
            retry_lookups,
            retry_review_and_continue,
            resume_job,
            filter_remaining_job,
            run_job,
            regenerate_job,
            writing_setup,
            default_writing_rules,
            inspect_template,
            save_template,
            save_writing_rules,
            company_versions,
            delete_draft_history,
            enqueue_regeneration,
            run_queued,
            company_detail,
            set_companies_skipped,
            retry_item,
            save_profile,
            export_job,
            chrome_setup
        ])
        .build(context);
    match result {
        Ok(app) => app.run(move |app, event| match event {
            tauri::RunEvent::WindowEvent {
                label, event: tauri::WindowEvent::CloseRequested { .. }, ..
            } => {
                if label == "main" { lifecycle(&dir, "window-close-requested"); }
            },
            tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } => {
                quote::window_destroyed(app, &label);
                if label == "main" { app.exit(0); }
            },
            // Invalidate outstanding attempts before exiting. The lock remains held
            // until process exit, and the bridge can never lease a paused job.
            tauri::RunEvent::ExitRequested { .. } => {
                if app.state::<Worker>().0.swap(false, Ordering::Relaxed) {
                    app.state::<power::KeepAwake>().close();
                    match db::suspend("工作台已关闭。重新打开后可以继续上次运行。")
                    {
                        Ok(()) => lifecycle(&dir, "desktop-exit-requested: queue suspended"),
                        Err(_) => {
                            lifecycle(&dir, "desktop-exit-requested: queue suspension failed")
                        }
                    }
                }
            }
            tauri::RunEvent::Exit => {
                app.state::<creative::Studio>().close();
                app.state::<mail_archive::Archive>().close();
                lifecycle(&dir, "desktop-exit");
            },
            _ => {}
        }),
        Err(e) => {
            desktop_start_error(&dir, &build, "Tauri initialization", e);
            std::process::exit(1);
        }
    }
}
