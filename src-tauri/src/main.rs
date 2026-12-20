#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod bridge;
mod channel;
mod daily;
mod db;
mod jc_local;
#[cfg(debug_assertions)]
mod mobile_test;
mod model;
mod power;
mod quote;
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
async fn test_model() -> Result<()> {
    let selected = blocking(db::selected_model).await?;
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
async fn chrome_setup(app: tauri::AppHandle) -> Result<String> {
    blocking(move || bridge::install(&app)).await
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
    let context = tauri::generate_context!();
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
    let Ok(dir) = home() else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(lock) = open_desktop_lock(&dir) else {
        return;
    };
    if lock.try_lock().is_err() {
        return;
    }
    lifecycle(&dir, "desktop-start");
    let fallback = std::panic::take_hook();
    let panic_dir = dir.clone();
    std::panic::set_hook(Box::new(move |info| {
        lifecycle(&panic_dir, "rust-panic");
        fallback(info);
    }));
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(quote::Windows::default())
        .manage(Worker::default())
        .manage(power::KeepAwake::default())
        .setup(move |app| {
            quote::store::initialize()
                .and_then(|_| db::initialize())
                .and_then(|_| db::recover())
                .map_err(std::io::Error::other)?;
            #[cfg(debug_assertions)]
            if smoke { quote::smoke(app.handle()).map_err(std::io::Error::other)?; }
            app.state::<Worker>().0.store(true, Ordering::Relaxed);
            tauri::async_runtime::spawn(process(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            save_outreach_html,
            jc_local::jc_local,
            daily::daily_board,
            daily::daily_change,
            quote::quote_api,
            settings,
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
                if label == "main" { quote::close_all(app); }
                lifecycle(&dir, "window-close-requested");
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
            tauri::RunEvent::Exit => lifecycle(&dir, "desktop-exit"),
            _ => {}
        }),
        Err(e) => {
            lifecycle(&dir, "startup-failed");
            eprintln!("启动失败：{e}");
        }
    }
}
