use crate::{Result, err};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    fs,
    io::Write,
    net::{IpAddr, TcpListener},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

pub const DATABASE: &str = "email_db";
pub const OWNER: &str = "chimon_mail";
const ADMIN: &str = "chimon_mail_admin";

pub fn hidden(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 15) as usize] as char);
    }
    out
}

pub fn random() -> Result<String> {
    let mut bytes = [0; 24];
    OsRng.try_fill_bytes(&mut bytes).map_err(err)?;
    Ok(hex(&bytes))
}

pub fn sql_text(text: &str) -> String {
    format!(
        "convert_from(decode('{}','hex'),'UTF8')",
        hex(text.as_bytes())
    )
}

pub fn ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

#[derive(Clone)]
pub struct Bins {
    directory: PathBuf,
    #[cfg(windows)]
    _link: Option<std::sync::Arc<PathLink>>,
}

// PostgreSQL passes its own executable path back through cmd.exe. A Win32
// verbatim prefix becomes "//?/" after PostgreSQL normalizes the separators,
// which cmd.exe cannot run. Prefer a short alias where the volume has one.
#[cfg(windows)]
fn subprocess_path(path: &Path) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let size = unsafe { GetShortPathNameW(wide.as_ptr(), std::ptr::null_mut(), 0) };
    let mut short = vec![0; size as usize];
    let len = if size > 0 {
        unsafe { GetShortPathNameW(wide.as_ptr(), short.as_mut_ptr(), size) }
    } else { 0 };
    let path = if len > 0 && len < size { &short[..len as usize] } else { &wide[..wide.len() - 1] };
    const VERBATIM: [u16; 4] = [92, 92, 63, 92];
    const UNC: [u16; 4] = [85, 78, 67, 92];
    let normal = match path.strip_prefix(&VERBATIM) {
        Some(rest) if rest.get(1) == Some(&58) => rest.to_vec(),
        Some(rest) if rest.starts_with(&UNC) => [vec![92, 92], rest[4..].to_vec()].concat(),
        _ => path.to_vec(),
    };
    std::ffi::OsString::from_wide(&normal).into()
}

#[cfg(not(windows))]
fn subprocess_path(path: &Path) -> PathBuf { path.to_owned() }

#[cfg(windows)]
struct PathLink {
    path: PathBuf,
    temporary: Option<tempfile::TempDir>,
    preserve: std::sync::atomic::AtomicBool,
}

#[cfg(windows)]
impl PathLink {
    fn new(target: &Path) -> Result<Self> {
        use std::{
            os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
            path::{Component, Prefix},
        };
        use windows_sys::Win32::{
            Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT},
            System::{IO::DeviceIoControl, Ioctl::FSCTL_SET_REPARSE_POINT, SystemServices::IO_REPARSE_TAG_MOUNT_POINT},
        };
        let real = target.canonicalize().map_err(err)?;
        if !matches!(real.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::VerbatimDisk(_))) {
            return Err("内置 PostgreSQL 需要位于本机磁盘。".into());
        }
        let tmp = [Some(std::env::temp_dir()), dirs::data_local_dir()]
            .into_iter()
            .flatten()
            .map(|dir| subprocess_path(&dir))
            .filter(|dir| dir.is_absolute() && dir.to_str().is_some_and(|s| s.is_ascii() && s.len() < 160))
            .find_map(|dir| tempfile::Builder::new().prefix("chimon-pg-").tempdir_in(dir).ok())
            .ok_or("内置 PostgreSQL 需要可写且只含英文字符的临时目录。可将当前 Windows 用户的 TEMP 指向这类目录后重启工作台。")?;
        let path = subprocess_path(tmp.path()).join("pg");
        fs::create_dir(&path).map_err(err)?;
        let directory = fs::OpenOptions::new().write(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(&path).map_err(err)?;
        // Junctions use a native \??\ substitute name and a separate display
        // name. Both strings are UTF-16, even when the target name is Chinese.
        let extended: Vec<u16> = real.as_os_str().encode_wide().collect();
        let display = &extended[4..];
        let substitute: Vec<u16> = [92, 63, 63, 92].into_iter().chain(display.iter().copied()).collect();
        let size = 8 + (substitute.len() + 1 + display.len() + 1) * 2;
        if size > 16 * 1024 - 8 { return Err("内置 PostgreSQL 路径过长。".into()); }
        let mut buffer = Vec::with_capacity(8 + size);
        buffer.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
        for field in [size, 0, 0, substitute.len() * 2, (substitute.len() + 1) * 2, display.len() * 2] {
            buffer.extend_from_slice(&(field as u16).to_le_bytes());
        }
        for ch in substitute.iter().copied().chain([0]).chain(display.iter().copied()).chain([0]) {
            buffer.extend_from_slice(&ch.to_le_bytes());
        }
        let mut returned = 0;
        if unsafe {
            DeviceIoControl(directory.as_raw_handle().cast(), FSCTL_SET_REPARSE_POINT,
                buffer.as_ptr().cast(), buffer.len() as u32, std::ptr::null_mut(), 0,
                &mut returned, std::ptr::null_mut())
        } == 0 {
            return Err(format!("无法为内置 PostgreSQL 创建临时路径：{}", std::io::Error::last_os_error()));
        }
        Ok(Self { path, temporary: Some(tmp), preserve: false.into() })
    }
}

#[cfg(windows)]
impl Drop for PathLink {
    fn drop(&mut self) {
        if *self.preserve.get_mut() {
            if let Some(dir) = self.temporary.take() { let _ = dir.keep(); }
        } else {
            let _ = fs::remove_dir(&self.path);
        }
    }
}

#[cfg(windows)]
fn postgres_dir(dir: &Path) -> Result<(PathBuf, Option<PathLink>)> {
    let normal = subprocess_path(dir);
    if normal.to_str().is_some_and(|s| s.is_ascii() && s.len() < 230) {
        return Ok((normal, None));
    }
    let link = PathLink::new(dir)?;
    Ok((link.path.clone(), Some(link)))
}

fn diagnostic(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_owned();
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};
        if let Ok(len) = i32::try_from(bytes.len()) {
            let size = unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), len, std::ptr::null_mut(), 0) };
            if size > 0 {
                let mut wide = vec![0; size as usize];
                let written = unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), len, wide.as_mut_ptr(), size) };
                if written > 0 {
                    return String::from_utf16_lossy(&wide[..written as usize]);
                }
            }
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

impl Bins {
    pub fn find(resource: Option<&Path>) -> Result<Self> {
        let bundled = resource.map(|p| p.join("postgres-runtime/bin"));
        if let Some(p) = bundled.filter(|p| Self::valid(p)) {
            return Self::from_dir(p);
        }
        #[cfg(debug_assertions)]
        {
            let path = std::env::var_os("PATH").unwrap_or_default();
            if let Some(p) =
                std::env::split_paths(&path).find(|p| p.is_absolute() && Self::valid(p))
            {
                return Self::from_dir(p);
            }
        }
        Err("工作台缺少 PostgreSQL 运行组件。请使用包含邮件归档组件的安装包；开发测试可将 PostgreSQL 的 bin 加入 PATH 后重启。".into())
    }

    fn from_dir(directory: PathBuf) -> Result<Self> {
        #[cfg(windows)]
        {
            // Link the distribution root, so PostgreSQL can still find its
            // bin, share, and lib directories relative to its executable.
            let parent = directory.parent().ok_or("没有找到 PostgreSQL 运行目录。")?;
            let (base, link) = postgres_dir(parent)?;
            return Ok(Self {
                directory: base.join(directory.file_name().ok_or("没有找到 PostgreSQL bin 目录。")?),
                _link: link.map(std::sync::Arc::new),
            });
        }
        #[cfg(not(windows))]
        Ok(Self { directory })
    }

    fn valid(p: &Path) -> bool {
        [
            "psql.exe",
            "initdb.exe",
            "postgres.exe",
            "pg_ctl.exe",
            "pg_dump.exe",
            "pg_restore.exe",
        ]
        .iter()
        .all(|name| p.join(name).is_file())
    }

    fn cmd(&self, executable: &str) -> Command {
        let mut command = hidden(self.directory.join(executable));
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_ascii_uppercase().starts_with("PG") {
                command.env_remove(key);
            }
        }
        command.stdin(Stdio::null()).env("PGCLIENTENCODING", "UTF8");
        command
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Profile {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    #[serde(default)]
    pub root_certificate: Option<PathBuf>,
}

impl Profile {
    pub fn is_local(&self) -> bool {
        self.host.eq_ignore_ascii_case("localhost")
            || self.host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
    }

    pub fn validate(&self) -> Result<()> {
        if self.host.is_empty()
            || self.host.len() > 253
            || self.host.contains(',')
            || !self
                .host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.:".contains(&c))
            || self.port == 0
        {
            return Err("请输入有效的数据库主机名和端口。".into());
        }
        // libpq tools accept connection strings in a positional database argument.
        if self.database.is_empty()
            || self.database.len() > 63
            || self.database.contains(['=', ':', '/', '\\'])
            || self.database.starts_with('-')
            || self.database.chars().any(char::is_control)
            || self.user.is_empty()
            || self.user.len() > 63
            || self.user.chars().any(char::is_control)
        {
            return Err("请输入有效的数据库名和账号。".into());
        }
        if let Some(path) = &self.root_certificate
            && (!path.is_absolute() || !path.is_file())
        {
            return Err("找不到所选的服务器 CA 证书。".into());
        }
        Ok(())
    }

    pub fn credential_id(&self) -> Result<String> {
        use sha2::{Digest, Sha256};
        Ok(format!(
            "mail-archive-external-{}",
            hex(&Sha256::digest(serde_json::to_vec(self).map_err(err)?))
        ))
    }

    pub fn with_database(&self, database: &str) -> Self {
        Self {
            database: database.into(),
            ..self.clone()
        }
    }
}

#[derive(Clone)]
pub struct Connection {
    pub profile: Profile,
    pub password: String,
    pub bins: Bins,
}

impl Connection {
    pub fn cmd(&self, executable: &str) -> Command {
        let p = &self.profile;
        let mut cmd = self.bins.cmd(executable);
        cmd.args([
            "-w",
            "-h",
            &p.host,
            "-p",
            &p.port.to_string(),
            "-U",
            &p.user,
        ])
        .env("PGPASSWORD", &self.password)
        .env("PGCONNECT_TIMEOUT", "5")
        .env("PGAPPNAME", "Chimon Mail Archive")
        .env(
            "PGOPTIONS",
            "-c statement_timeout=120000 -c lock_timeout=10000 -c search_path=pg_catalog",
        );
        if p.is_local() && p.root_certificate.is_none() {
            cmd.env("PGSSLMODE", "prefer");
        } else {
            cmd.env("PGSSLMODE", "verify-full");
            cmd.env("PGGSSENCMODE", "disable");
            cmd.env(
                "PGSSLROOTCERT",
                p.root_certificate
                    .as_deref()
                    .unwrap_or_else(|| Path::new("system")),
            );
        }
        cmd
    }

    pub fn query(&self, sql: &str) -> Result<String> {
        let mut cmd = self.cmd("psql.exe");
        cmd.args([
            "-X",
            "-qAt",
            "-v",
            "ON_ERROR_STOP=1",
            "-v",
            "VERBOSITY=terse",
            "-d",
            &self.profile.database,
        ]);
        let output = with_input(cmd, sql.as_bytes())?;
        self.result(output, "PostgreSQL 操作失败")
    }

    pub fn result(&self, output: Output, operation: &str) -> Result<String> {
        let result = checked(output, operation);
        if self.password.is_empty() {
            result
        } else {
            result.map_err(|e| e.replace(&self.password, "[已隐藏]"))
        }
    }

    pub fn database(&self, database: &str) -> Self {
        Self {
            profile: self.profile.with_database(database),
            ..self.clone()
        }
    }
}

pub fn with_input(mut cmd: Command, input: &[u8]) -> Result<Output> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(err)?;
    let mut stdin = child.stdin.take().ok_or("无法写入子进程。")?;
    std::thread::scope(|scope| {
        let write = scope.spawn(move || stdin.write_all(input));
        let response = child.wait_with_output().map_err(err)?;
        if response.status.success() {
            write
                .join()
                .map_err(|_| "向子进程写入时出错。")?
                .map_err(err)?;
        }
        Ok(response)
    })
}

fn checked(output: Output, operation: &str) -> Result<String> {
    if output.status.success() {
        return String::from_utf8(output.stdout).map_err(err);
    }
    let details = diagnostic(&output.stderr);
    let details = details
        .trim()
        .lines()
        .take(4)
        .collect::<Vec<_>>()
        .join("\n");
    Err(format!(
        "{operation}：{}",
        if details.is_empty() {
            output.status.to_string()
        } else {
            details.chars().take(1000).collect()
        }
    ))
}

pub struct Private {
    pub admin: Connection,
    pub app: Connection,
    data: PathBuf,
    started_here: bool,
    #[cfg(windows)]
    _data_link: Option<PathLink>,
}

impl Private {
    pub fn start(
        bins: Bins,
        root: &Path,
        admin_password: &str,
        app_password: &str,
    ) -> Result<Self> {
        Self::start_named(bins, root, admin_password, app_password, DATABASE, OWNER)
    }

    pub fn start_named(bins: Bins, root: &Path, admin_password: &str, app_password: &str, database: &'static str, owner: &'static str) -> Result<Self> {
        fs::create_dir_all(root).map_err(|e| format!("无法创建内置 PostgreSQL 目录：{e}"))?;
        let log_path = root.join("postgres.log");
        #[cfg(windows)]
        let (root, data_link) = postgres_dir(root)?;
        #[cfg(not(windows))]
        let root = root.to_owned();
        let data = root.join("cluster");
        let initialized = root.join("initialized");
        if !initialized.is_file() {
            if data.exists() && fs::read_dir(&data).map_err(err)?.next().is_some() {
                return Err(
                    "内置 PostgreSQL 上次没有完成初始化。请保留现有数据目录供检查。".into(),
                );
            }
            let staging = tempfile::tempdir_in(&root)
                .map_err(|e| format!("无法创建 PostgreSQL 初始化目录：{e}"))?;
            let mut passwd = tempfile::NamedTempFile::new_in(staging.path()).map_err(err)?;
            writeln!(passwd, "{admin_password}").map_err(err)?;
            passwd.flush().map_err(err)?;
            let output = bins
                .cmd("initdb.exe")
                .args([
                    "--username",
                    ADMIN,
                    "--auth=scram-sha-256",
                    "--encoding=UTF8",
                    "--locale=C",
                    "--pwfile",
                ])
                .arg(subprocess_path(passwd.path()))
                .arg("-D")
                .arg(&data)
                .output()
                .map_err(|e| format!("无法运行 initdb.exe：{e}"))?;
            // Successful initdb output may contain paths or a Windows account name
            // in the active system code page, rather than UTF-8.
            if !output.status.success() {
                checked(output, "初始化内置 PostgreSQL 失败")?;
            }
            fs::write(&initialized, b"1\n")
                .map_err(|e| format!("无法标记已初始化的 PostgreSQL 数据目录：{e}"))?;
        }
        if !data.join("PG_VERSION").is_file() {
            return Err("内置 PostgreSQL 数据目录不完整。请保留该目录并检查数据文件。".into());
        }

        let connection = |port| Connection {
            profile: Profile {
                host: "127.0.0.1".into(),
                port,
                database: "postgres".into(),
                user: ADMIN.into(),
                root_certificate: None,
            },
            password: admin_password.into(),
            bins: bins.clone(),
        };
        let checking = Instant::now();
        let existing = loop {
            let status = bins.cmd("pg_ctl.exe").args(["status", "-D"]).arg(&data).output().map_err(err)?;
            if status.status.code() == Some(3) { break None; }
            if !status.status.success() { checked(status, "检查内置 PostgreSQL 失败")?; }
            let port: Option<u16> = fs::read_to_string(data.join("postmaster.pid")).ok()
                .and_then(|pid| pid.lines().nth(3)?.trim().parse().ok());
            if let Some(port) = port {
                // pg_ctl status sees the PID for a while after the server has
                // stopped accepting connections. Let a prior shutdown finish.
                match connection(port).query("SELECT 1;") {
                    Ok(_) => break Some(port),
                    Err(error) if checking.elapsed() >= Duration::from_secs(16) => return Err(error),
                    Err(_) => {}
                }
            } else if checking.elapsed() >= Duration::from_secs(16) {
                return Err("无法读取内置 PostgreSQL 的端口。".into());
            }
            std::thread::sleep(Duration::from_millis(250));
        };
        let port = if let Some(port) = existing {
            port
        } else {
            let mut port = None;
            let mut last = String::new();
            for _ in 0..3 {
                let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(err)?;
                let candidate = listener.local_addr().map_err(err)?.port();
                drop(listener);
                // On Windows the server can inherit pg_ctl's pipe handles. Capture
                // startup diagnostics in a file and wait only for pg_ctl itself.
                let startup_log = root.join("startup.log");
                let log = fs::File::create(&startup_log).map_err(err)?;
                let log_err = log.try_clone().map_err(err)?;
                let status = bins
                    .cmd("pg_ctl.exe")
                    .args(["start", "-w", "-t", "12", "-D"])
                    .arg(&data)
                    .arg("-l")
                    .arg(root.join("postgres.log"))
                    .arg("-o")
                    .arg(format!("-h 127.0.0.1 -p {candidate}"))
                    .stdout(Stdio::from(log))
                    .stderr(Stdio::from(log_err))
                    .status()
                    .map_err(err)?;
                if status.success() {
                    port = Some(candidate);
                    break;
                }
                last = fs::read(&startup_log)
                    .map(|bytes| {
                        diagnostic(&bytes)
                            .lines()
                            .take(4)
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_else(|_| status.to_string());
            }
            port.ok_or_else(|| {
                format!(
                    "启动内置 PostgreSQL 失败：{last}。日志：{}。",
                    log_path.display()
                )
            })?
        };
        let admin = connection(port);
        let mut app = admin.database(database);
        app.profile.user = owner.into();
        app.password = app_password.into();
        let mut private = Self {
            admin,
            app,
            data,
            started_here: existing.is_none(),
            #[cfg(windows)]
            _data_link: data_link,
        };
        // The private credentials also prevent mistaking another listener for our server.
        private.admin.query("SELECT 1;")?;
        private.started_here = true;
        if private
            .admin
            .query(&format!(
                "SELECT count(*) FROM pg_roles WHERE rolname={};",
                sql_text(owner)
            ))?
            .trim()
            == "0"
        {
            if !app_password.bytes().all(|b| b.is_ascii_hexdigit()) || app_password.is_empty() {
                return Err("内置 PostgreSQL 凭据格式无效。".into());
            }
            private.admin.query(&format!(
                "CREATE ROLE {owner} LOGIN PASSWORD '{app_password}';"
            ))?;
        }
        if private
            .admin
            .query(&format!(
                "SELECT count(*) FROM pg_database WHERE datname={};",
                sql_text(database)
            ))?
            .trim()
            == "0"
        {
            private.admin.query(&format!(
                "CREATE DATABASE {database} OWNER {owner} TEMPLATE template0;"
            ))?;
        }
        Ok(private)
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        if self.started_here {
            let log = self.data.with_file_name("shutdown.log");
            let mut command = self
                .admin
                .bins
                .cmd("pg_ctl.exe");
            command.args(["stop", "-w", "-t", "20", "-m", "fast", "-D"]).arg(&self.data)
                .stdout(Stdio::null()).stderr(Stdio::null());
            if let Ok(log) = fs::File::create(log) { command.stderr(log); }
            let stopped = command.status().is_ok_and(|status| status.success());
            #[cfg(windows)]
            if !stopped {
                // A server still shutting down may need these paths to finish
                // flushing its database. Keep only the tiny links in this case.
                use std::sync::atomic::Ordering::Relaxed;
                if let Some(link) = &self._data_link { link.preserve.store(true, Relaxed); }
                if let Some(link) = &self.admin.bins._link { link.preserve.store(true, Relaxed); }
            }
            #[cfg(not(windows))]
            let _ = stopped;
        }
    }
}

#[cfg(all(test, windows))]
mod windows_install_tests {
    use super::*;

    #[test]
    #[ignore = "requires the staged Windows PostgreSQL runtime"]
    fn starts_private_postgres_from_verbatim_install_path() {
        fn link_runtime(source: &Path, target: &Path) {
            fs::create_dir_all(target).unwrap();
            for item in fs::read_dir(source).unwrap() {
                let item = item.unwrap();
                let out = target.join(item.file_name());
                if item.file_type().unwrap().is_dir() {
                    link_runtime(&item.path(), &out);
                } else {
                    fs::hard_link(item.path(), out).unwrap();
                }
            }
        }
        let staged = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/release-inputs");
        let root = tempfile::tempdir_in(staged.parent().unwrap()).unwrap();
        let install = root.path().join("货代开发工作台 1.0");
        link_runtime(&staged.join("postgres-runtime"), &install.join("postgres-runtime"));
        let resources = install.canonicalize().unwrap();
        assert!(resources.to_string_lossy().starts_with(r"\\?\"));
        let root_path = root.path().canonicalize().unwrap().join("报价 数据");
        let bins = Bins::find(Some(&resources)).unwrap();
        let admin = random().unwrap();
        let owner = random().unwrap();
        {
            let initial = Private::start(bins.clone(), &root_path, &admin, &owner).unwrap();
            initial.app.query("CREATE TABLE public.preserved (value text); INSERT INTO public.preserved VALUES ('keep');").unwrap();
        }
        let reopened = Private::start(bins, &root_path, &admin, &owner).unwrap_or_else(|error| {
            let log = |name| fs::read(root_path.join(name)).map(|bytes| diagnostic(&bytes)).unwrap_or_default();
            panic!("{error}\nshutdown: {}\nserver: {}", log("shutdown.log"), log("postgres.log"));
        });
        assert_eq!(reopened.app.query("SELECT value FROM public.preserved;").unwrap().trim(), "keep");
    }
}
