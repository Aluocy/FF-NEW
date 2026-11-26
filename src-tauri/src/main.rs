#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod bridge;
mod db;
mod model;
mod workbook;

use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tauri::Manager;

type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn home() -> Result<PathBuf> {
    #[cfg(test)]
    if let Some(p) = TEST_HOME.with(|h| h.borrow().clone()) {
        return Ok(p);
    }
    dirs::data_local_dir()
        .map(|p| p.join("ChimonOutreach"))
        .ok_or_else(|| "无法定位本地数据目录".into())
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
    key_saved: bool,
    base_url: &'static str,
    model: &'static str,
    reasoning: &'static str,
    bridge_status: &'static str,
    bridge_version: &'static str,
    concurrency: usize,
}
#[tauri::command]
fn settings() -> Result<Settings> {
    Ok(Settings {
        key_saved: model::key()?.is_some(),
        base_url: model::BASE_URL,
        model: model::MODEL,
        reasoning: model::REASONING,
        bridge_status: db::browser_status(bridge::expected_version())?,
        bridge_version: bridge::expected_version(),
        concurrency: db::concurrency()?,
    })
}
#[tauri::command]
fn save_concurrency(value: usize) -> Result<()> {
    db::set_concurrency(value)
}
#[tauri::command]
fn save_key(api_key: String) -> Result<()> {
    model::save(&api_key)
}
#[tauri::command]
async fn test_model() -> Result<()> {
    model::test().await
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
) -> Result<i64> {
    tauri::async_runtime::spawn_blocking(move || {
        let t = match template {
            Some(p) => workbook::template(Path::new(&p))?,
            None => workbook::doc_text(include_bytes!("../../resources/template.docx"))?,
        };
        let r = match routes {
            Some(p) => std::fs::read_to_string(p).map_err(err)?,
            None => include_str!("../../resources/routes.txt").to_string(),
        };
        let r: String = r
            .chars()
            .filter(|c| !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}'))
            .collect();
        if t.trim().is_empty()
            || r.trim().is_empty()
            || t.chars().count() > 60000
            || r.chars().count() > 30000
        {
            return Err("模板或航线文件为空，或超过参考资料长度限制".into());
        }
        db::import(Path::new(&path), &sheet, &t, &r, mapping)
    })
    .await
    .map_err(err)?
}
#[tauri::command]
fn jobs() -> Result<Vec<db::Job>> {
    db::jobs()
}
#[tauri::command]
fn job_detail(
    id: i64,
    offset: usize,
    filter: String,
    search: String,
    page_size: usize,
) -> Result<db::Detail> {
    db::detail(id, offset, &filter, &search, page_size)
}
#[tauri::command]
fn pause_job(id: i64) -> Result<()> {
    db::pause(id)
}
#[tauri::command]
fn stop_job(id: i64) -> Result<()> {
    db::stop(id)
}
#[tauri::command]
fn retry_lookups(id: i64) -> Result<usize> {
    db::retry_lookups(id)
}
fn ensure_key() -> Result<()> {
    if model::key()?.is_none() {
        return Err("请先在模型设置保存 API Key".into());
    }
    Ok(())
}
#[tauri::command]
fn retry_review_and_continue(id: i64) -> Result<usize> {
    ensure_key()?;
    db::retry_review_and_continue(id)
}
#[tauri::command]
fn run_job(id: i64, limit: usize, start_row: Option<usize>) -> Result<()> {
    ensure_key()?;
    db::run(id, limit, start_row)
}
#[tauri::command]
fn regenerate_job(id: i64) -> Result<()> {
    ensure_key()?;
    db::regenerate_all(id)
}
#[tauri::command]
fn enqueue_regeneration(id: i64, companies: Vec<i64>) -> Result<db::Enqueued> {
    ensure_key()?;
    db::enqueue_regeneration(id, &companies)
}
#[tauri::command]
fn run_queued(id: i64) -> Result<()> {
    ensure_key()?;
    db::run_queued(id)
}
#[tauri::command]
fn company_detail(id: i64, company: i64) -> Result<db::Company> {
    db::company_detail(id, company)
}
#[tauri::command]
fn retry_item(id: i64, company: i64) -> Result<()> {
    db::retry(id, company)
}
#[tauri::command]
fn save_profile(id: i64, company: i64, profile: db::Profile) -> Result<()> {
    db::manual(id, company, profile)
}
#[tauri::command]
async fn export_job(id: i64, path: String) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || db::export(id, Path::new(&path)))
        .await
        .map_err(err)?
}
#[tauri::command]
fn chrome_setup(app: tauri::AppHandle) -> Result<String> {
    bridge::install(&app)
}
#[tauri::command]
fn open_directory(path: String) -> Result<()> {
    if Path::new(&path) != home()?.join("chrome-extension") {
        return Err("目录不受支持".into());
    }
    std::process::Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map_err(err)?;
    Ok(())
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
    let origin = bridge::origin();
    if std::env::args().skip(1).any(|v| v == origin) {
        bridge::serve();
        return;
    }
    let Ok(dir) = home() else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(lock) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("desktop.lock"))
    else {
        return;
    };
    if lock.try_lock().is_err() {
        return;
    }
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Worker::default())
        .setup(|app| {
            db::initialize()
                .and_then(|_| db::recover())
                .map_err(std::io::Error::other)?;
            app.state::<Worker>().0.store(true, Ordering::Relaxed);
            tauri::async_runtime::spawn(process(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            settings,
            save_key,
            save_concurrency,
            test_model,
            inspect,
            inspect_columns,
            import_file,
            jobs,
            job_detail,
            pause_job,
            stop_job,
            retry_lookups,
            retry_review_and_continue,
            run_job,
            regenerate_job,
            enqueue_regeneration,
            run_queued,
            company_detail,
            retry_item,
            save_profile,
            export_job,
            chrome_setup,
            open_directory
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("启动失败：{e}");
    }
}
