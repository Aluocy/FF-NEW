pub(crate) mod pg;
mod store;

use crate::{Channel, Result, err};
use pg::{Bins, Connection, Private, Profile, ident};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::Manager;

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
enum Selection {
    #[default]
    Managed,
    Existing {
        profile: Profile,
    },
}

#[derive(Default)]
struct Session {
    private: Option<Private>,
}

#[derive(Default)]
pub(crate) struct Archive {
    session: Mutex<Session>,
    progress: Mutex<Report>,
}

impl Archive {
    pub(crate) fn check_can_close(&self) -> Result<()> {
        self.session
            .try_lock()
            .map(|_| ())
            .map_err(|_| "邮件归档正在处理，请等当前操作完成后再关闭。".into())
    }

    pub(crate) fn close(&self) {
        if let Ok(mut session) = self.session.try_lock() {
            session.private.take();
        }
    }
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    total: u64,
    processed: u64,
    added: u64,
    duplicate: u64,
    failed: u64,
    issues: Vec<Failure>,
}

#[derive(Clone, Serialize)]
struct Failure {
    file: String,
    reason: String,
}

impl Report {
    fn failure(&mut self, file: String, reason: String) {
        self.failed += 1;
        if self.issues.len() < 50 {
            self.issues.push(Failure { file, reason });
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub(crate) enum Request {
    Open,
    Settings,
    Progress,
    UseManaged,
    Probe { profile: Profile, password: String },
    UseExisting { profile: Profile, password: String },
    CreateDatabase { profile: Profile, password: String },
    Import { paths: Vec<PathBuf> },
    List { keyword: String, offset: u32 },
    Detail { id: String },
    ImportLegacy,
    Restore { path: PathBuf },
    Backup { path: PathBuf },
}

fn set_progress(state: &Archive, report: &Report) -> Result<()> {
    *state.progress.lock().map_err(err)? = report.clone();
    Ok(())
}

fn credential(key: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(Channel::current().credential_service(), key).map_err(err)
}

fn managed_secret(key: &str, cluster_exists: bool) -> Result<String> {
    let entry = credential(key)?;
    match entry.get_password() {
        Ok(password) => Ok(password),
        Err(keyring::Error::NoEntry) if !cluster_exists => {
            let password = pg::random()?;
            entry.set_password(&password).map_err(err)?;
            Ok(password)
        }
        Err(keyring::Error::NoEntry) => {
            Err("找不到内置邮件数据库的 Windows 凭据。现有数据已保留。".into())
        }
        Err(e) => Err(err(e)),
    }
}

fn config(root: &Path) -> Result<Selection> {
    match fs::read(root.join("connection.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| "邮件归档连接配置无法读取。请在数据库设置中重新保存连接。".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Selection::Managed),
        Err(e) => Err(err(e)),
    }
}

fn save(root: &Path, selection: &Selection) -> Result<()> {
    fs::create_dir_all(root).map_err(err)?;
    let mut file = tempfile::NamedTempFile::new_in(root).map_err(err)?;
    serde_json::to_writer(&mut file, selection).map_err(err)?;
    file.as_file().sync_all().map_err(err)?;
    file.persist(root.join("connection.json")).map_err(err)?;
    Ok(())
}

impl Session {
    fn managed(&mut self, bins: &Bins, root: &Path) -> Result<&Private> {
        if let Some(private) = &self.private
            && private.admin.query("SELECT 1;").is_err()
        {
            self.private.take();
        }
        if self.private.is_none() {
            let target = root.join("postgres");
            let exists = target.join("cluster/PG_VERSION").exists();
            self.private = Some(Private::start(
                bins.clone(),
                &target,
                &managed_secret("mail-archive-managed-admin", exists)?,
                &managed_secret("mail-archive-managed-app", exists)?,
            )?);
        }
        self.private
            .as_ref()
            .ok_or_else(|| "无法启动内置 PostgreSQL。".into())
    }

    fn connect(&mut self, bins: &Bins, root: &Path) -> Result<Connection> {
        match config(root)? {
            Selection::Managed => Ok(self.managed(bins, root)?.app.clone()),
            Selection::Existing { profile } => existing(bins, profile, String::new()),
        }
    }
}

fn existing(bins: &Bins, profile: Profile, password: String) -> Result<Connection> {
    profile.validate()?;
    let password = if password.is_empty() {
        credential(&profile.credential_id()?)?
            .get_password()
            .map_err(|_| "请输入这个 PostgreSQL 账号的密码。")?
    } else {
        password
    };
    if password.len() > 4096 || password.contains('\0') {
        return Err("数据库密码格式无效。".into());
    }
    Ok(Connection {
        bins: bins.clone(),
        profile,
        password,
    })
}

fn handle(
    state: &Archive,
    root: &Path,
    resource: Option<&Path>,
    request: Request,
) -> Result<Value> {
    if matches!(request, Request::Progress) {
        return serde_json::to_value(&*state.progress.lock().map_err(err)?).map_err(err);
    }
    if matches!(request, Request::Settings) {
        return serde_json::to_value(config(root)?).map_err(err);
    }
    let mut session = state
        .session
        .try_lock()
        .map_err(|_| "邮件归档正在处理，请等当前操作完成。")?;
    let bins = Bins::find(resource)?;
    match request {
        Request::Open => {
            let db = session.connect(&bins, root)?;
            store::create_schema(&db)?;
            store::db_info(&db)
        }
        Request::UseManaged => {
            let db = session.managed(&bins, root)?.app.clone();
            store::create_schema(&db)?;
            let info = store::db_info(&db)?;
            save(root, &Selection::Managed)?;
            Ok(info)
        }
        Request::Probe { profile, password } => {
            let db = existing(&bins, profile, password)?;
            let version = db.query("SHOW server_version;")?;
            Ok(json!({"version":version.trim()}))
        }
        Request::CreateDatabase { profile, password } => {
            let db = existing(&bins, profile, password)?;
            db.database("postgres").query(&format!(
                "CREATE DATABASE {} TEMPLATE template0;",
                ident(&db.profile.database)
            ))?;
            Ok(Value::Null)
        }
        Request::UseExisting { profile, password } => {
            let db = existing(&bins, profile, password)?;
            store::create_schema(&db)?;
            let info = store::db_info(&db)?;
            credential(&db.profile.credential_id()?)?
                .set_password(&db.password)
                .map_err(err)?;
            save(
                root,
                &Selection::Existing {
                    profile: db.profile,
                },
            )?;
            session.private.take();
            Ok(info)
        }
        Request::Settings | Request::Progress => unreachable!(),
        request => {
            if matches!(
                request,
                Request::Import { .. } | Request::ImportLegacy | Request::Restore { .. }
            ) {
                set_progress(state, &Report::default())?;
            }
            let db = session.connect(&bins, root)?;
            match request {
                Request::List { keyword, offset } => store::query_list(&db, &keyword, offset),
                Request::Detail { id } => store::detail(&db, &id),
                Request::Backup { path } => {
                    store::backup(&db, &path)?;
                    Ok(Value::Null)
                }
                Request::Import { paths } => {
                    serde_json::to_value(store::import_eml(state, &db, resource, paths)?)
                        .map_err(err)
                }
                Request::ImportLegacy => {
                    serde_json::to_value(store::transfer(state, &db, &db, true)?).map_err(err)
                }
                Request::Restore { path } => {
                    set_progress(state, &Report::default())?;
                    let already_running =
                        session.private.is_some() || matches!(config(root)?, Selection::Managed);
                    let result = store::restore(state, session.managed(&bins, root)?, &db, &path);
                    if !already_running {
                        session.private.take();
                    }
                    serde_json::to_value(result?).map_err(err)
                }
                _ => unreachable!(),
            }
        }
    }
}

#[tauri::command]
pub(crate) async fn mail_archive(window: tauri::WebviewWindow, request: Request) -> Result<Value> {
    if window.label() != "main" {
        return Err("请在工作台主窗口操作邮件归档。".into());
    }
    let app = window.app_handle().clone();
    let resource = window.path().resource_dir().ok();
    let root = crate::home()?.join("mail-archive");
    crate::blocking(move || handle(&app.state::<Archive>(), &root, resource.as_deref(), request))
        .await
}
