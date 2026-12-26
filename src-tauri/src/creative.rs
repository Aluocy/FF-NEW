use crate::{Channel, Result, blocking, err, home, mail_archive::pg::{self, Bins, Private}};
use std::{fs, net::TcpListener, path::{Path, PathBuf}, process::{Child, Command, Stdio}, sync::Mutex, time::{Duration, Instant}};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

const DATABASE: &str = "creative";
const OWNER: &str = "chimon_creative";

#[derive(Default)]
pub struct Studio(Mutex<Option<Session>>);

struct Session {
    processes: ProcessGroup,
    _db: Private,
    base: String,
    token: String,
}

impl Studio {
    pub fn check_idle(&self) -> Result<()> {
        self.0.try_lock().map(|_| ()).map_err(|_| "作图与视频正在启动、备份或恢复，请完成后再关闭。".into())
    }

    pub fn close(&self) {
        if let Ok(mut studio) = self.0.try_lock() { studio.take(); }
    }
}

struct ProcessGroup {
    children: Vec<Child>,
    #[cfg(windows)]
    job: usize,
}

impl ProcessGroup {
    fn new() -> Result<Self> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::JobObjects::*;
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if job.is_null() { return Err(err(std::io::Error::last_os_error())); }
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if unsafe { SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), std::mem::size_of_val(&limits) as u32) } == 0 {
                let failure = std::io::Error::last_os_error();
                unsafe { windows_sys::Win32::Foundation::CloseHandle(job); }
                return Err(err(failure));
            }
            Ok(Self { children: vec![], job: job as usize })
        }
        #[cfg(not(windows))]
        Ok(Self { children: vec![] })
    }

    fn spawn(&mut self, mut cmd: Command) -> Result<()> {
        let mut child = cmd.spawn().map_err(err)?;
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            if unsafe { windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(self.job as _, child.as_raw_handle().cast()) } == 0 {
                let failure = std::io::Error::last_os_error();
                let _=child.kill(); let _=child.wait();
                return Err(format!("无法隔离媒体子进程：{failure}"));
            }
        }
        self.children.push(child);
        Ok(())
    }
    fn alive(&mut self) -> bool { self.children.iter_mut().all(|c| matches!(c.try_wait(), Ok(None))) }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.job as _); }
        for child in &mut self.children { let _ = child.kill(); let _ = child.wait(); }
    }
}

fn credential(name: &str) -> Result<String> {
    let entry = keyring::Entry::new(Channel::current().credential_service(), name).map_err(err)?;
    match entry.get_password() {
        Ok(value) => Ok(value),
        Err(keyring::Error::NoEntry) => { let value = pg::random()?; entry.set_password(&value).map_err(err)?; Ok(value) }
        Err(e) => Err(err(e)),
    }
}

fn desktop_resources(app: &tauri::AppHandle) -> Result<PathBuf> {
    let base = app.path().resource_dir().map_err(err)?;
    #[cfg(debug_assertions)]
    if !base.join("creative-runtime/api.exe").is_file() {
        let staged = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/release-inputs");
        if staged.join("creative-runtime/api.exe").is_file() { return Ok(staged); }
    }
    Ok(base)
}

fn database(resources: &Path, root: &Path) -> Result<Private> {
    let bins = Bins::find(Some(resources))?;
    Private::start_named(bins, &root.join("postgres"), &credential("creative-postgres-admin")?, &credential("creative-postgres-owner")?, DATABASE, OWNER)
}

fn media_path(resources: &Path, root: &Path) -> Result<Option<PathBuf>> {
    let pref = root.with_file_name("creative-ffmpeg.txt");
    let valid = |p: &Path| p.is_absolute() && ["ffmpeg.exe","ffprobe.exe"].iter().all(|name| p.join(name).is_file());
    if pref.is_file() {
        let dir = PathBuf::from(fs::read_to_string(pref).map_err(err)?.trim());
        if valid(&dir) { return Ok(Some(dir)); }
    }
    let bundled = resources.join("creative-runtime/ffmpeg");
    if valid(&bundled) { return Ok(Some(bundled)); }
    Ok(std::env::var_os("PATH").and_then(|paths|std::env::split_paths(&paths).find(|p|valid(p))))
}

impl Session {
    fn start(resources: &Path) -> Result<Self> {
        let runtime = resources.join("creative-runtime");
        let python = resources.join("python-runtime/python.exe");
        for path in [runtime.join("api.exe"),runtime.join("worker.exe"),runtime.join("web/dist/index.html"),runtime.join("media-worker/main.py"),python.clone()] {
            if !path.is_file() { return Err("缺少作图与视频运行组件。请使用完整安装包，源码调试请先运行 Stage-CreativeRuntime.ps1。".into()); }
        }
        let root = home()?.join("creative");
        fs::create_dir_all(root.join("logs")).map_err(err)?;
        let hold = root.join("worker-hold");
        if hold.exists() { fs::remove_file(hold).map_err(err)?; }
        let db = database(resources, &root)?;
        let listener = TcpListener::bind(("127.0.0.1",0)).map_err(err)?;
        let bind = listener.local_addr().map_err(err)?.to_string();
        drop(listener);
        let token = pg::random()?;
        let base = format!("http://{bind}");
        let ffmpeg = media_path(resources, &root)?;
        let mut processes = ProcessGroup::new()?;
        for (program, instance) in [("api", "1"), ("worker", "2")] {
            let log = fs::File::create(root.join("logs").join(format!("{program}.log"))).map_err(err)?;
            let mut cmd = pg::hidden(runtime.join(format!("{program}.exe")));
            cmd.current_dir(&runtime).stdin(Stdio::null()).stdout(log.try_clone().map_err(err)?).stderr(log)
                .env("CHIMON_CREATIVE_LOCAL","1").env("CHIMON_CREATIVE_SESSION",&token)
                .env("AI_VIDEO_BIND",&bind).env("AI_VIDEO_ROOT",&runtime).env("AI_VIDEO_DATA", &root)
                .env("INSTANCE_ID",instance).env("CHIMON_CREATIVE_PYTHON",&python)
                .env("DATABASE_URL",format!("postgresql://{OWNER}:{}@127.0.0.1:{}/{DATABASE}",db.app.password,db.app.profile.port));
            if let Some(dir)=&ffmpeg {
                cmd.env("FFMPEG_PATH",dir.join("ffmpeg.exe")).env("FFPROBE_PATH",dir.join("ffprobe.exe"));
            } else {
                cmd.env("FFMPEG_PATH",runtime.join("missing-ffmpeg.exe")).env("FFPROBE_PATH",runtime.join("missing-ffprobe.exe"));
            }
            processes.spawn(cmd)?;
        }
        let client = reqwest::blocking::Client::builder().no_proxy().timeout(Duration::from_secs(2)).build().map_err(err)?;
        let started=Instant::now();
        while started.elapsed()<Duration::from_secs(40) && processes.alive() {
            let port = bind.rsplit(':').next().unwrap_or_default();
            if let Ok(response)=client.get(format!("{base}/api/health")).header("Cookie",format!("chimon_creative_{port}={token}")).send()
                && response.status().is_success()
                && let Ok(status)=response.json::<serde_json::Value>()
                && status["postgres"]==true && status["worker"]==true && status["redis"]==true {
                return Ok(Self {processes, _db:db, base, token});
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Err(format!("作图与视频启动失败。请检查 {}。", root.join("logs").display()))
    }
}

fn main_only(window: &tauri::WebviewWindow) -> Result<()> {
    if window.label()=="main" { Ok(()) } else { Err("请从工作台主窗口操作。".into()) }
}

fn ensure_session(app:&tauri::AppHandle) -> Result<(String, String)> {
    let state=app.state::<Studio>(); let mut active=state.0.lock().map_err(err)?;
    if active.as_mut().is_some_and(|s|!s.processes.alive()) { active.take(); }
    if active.is_none() { *active=Some(Session::start(&desktop_resources(app)?)?); }
    let running=active.as_ref().ok_or("作图与视频服务没有启动")?;
    Ok((running.base.clone(),running.token.clone()))
}

#[tauri::command]
pub async fn creative_open(window:tauri::WebviewWindow, app:tauri::AppHandle, image:Option<bool>) -> Result<()> {
    main_only(&window)?;
    let (label,path,title)=if image.unwrap_or(false) {("creative-image","desktop-image","生图工作台")} else {("creative","desktop-open","视频工作台 · 制作画布")};
    let app_for_start=app.clone();
    let (base,token)=blocking(move||ensure_session(&app_for_start)).await?;
    if let Some(previous)=app.get_webview_window(label) { return previous.set_focus().map_err(err); }
    let endpoint=format!("{base}/{path}?{token}").parse().map_err(err)?;
    let origin:tauri::Url=base.parse().map_err(err)?;
    WebviewWindowBuilder::new(&app,label,WebviewUrl::External(endpoint))
        .title(title).inner_size(1370.0,900.0).min_inner_size(840.0,600.0)
        .on_navigation(move |url| url.origin()==origin.origin() || url.scheme()=="blob")
        .build().map(|_|()).map_err(err)
}

#[tauri::command]
pub async fn creative_providers(window:tauri::WebviewWindow, app:tauri::AppHandle, patch:Option<serde_json::Value>, check:Option<serde_json::Value>) -> Result<serde_json::Value> {
    main_only(&window)?;
    blocking(move||{
        let (base,token)=ensure_session(&app)?;
        let port=base.rsplit(':').next().ok_or("无法获得本机服务端口")?;
        let client=reqwest::blocking::Client::builder().no_proxy().timeout(Duration::from_secs(34)).build().map_err(err)?;
        let endpoint=format!("{base}/api/desktop-providers");
        let request=if let Some(data)=check {client.post(format!("{endpoint}/check")).json(&data)} else if let Some(data)=patch {client.patch(endpoint).json(&data)} else {client.get(endpoint)};
        let response=request.header("Origin",&base).header("X-Workbench-Request","1").header("Cookie",format!("chimon_creative_{port}={token}")).send().map_err(err)?;
        let status=response.status();
        let body:serde_json::Value=response.json().map_err(err)?;
        if status.is_success(){Ok(body)} else {Err(body["error"].as_str().unwrap_or("创作模型设置失败").to_owned())}
    }).await
}

#[derive(serde::Serialize)]
#[serde(rename_all="camelCase")]
pub struct StudioSettings { folder:String, ffmpeg:Option<String> }

#[tauri::command]
pub async fn creative_settings(window:tauri::WebviewWindow, app:tauri::AppHandle, ffmpeg_dir:Option<String>) -> Result<StudioSettings> {
    main_only(&window)?;
    blocking(move||{
        let state=app.state::<Studio>();
        let mut active=state.0.try_lock().map_err(|_|"请等待作图与视频的当前操作完成。")?;
        let root=home()?.join("creative");
        if let Some(dir)=ffmpeg_dir {
            if ["creative","creative-image"].iter().any(|label|app.get_webview_window(label).is_some()) { return Err("请先保存并关闭制作画布，再切换 FFmpeg。".into()); }
            let directory=PathBuf::from(dir);
            if !directory.is_absolute()||!["ffmpeg.exe","ffprobe.exe"].iter().all(|name|directory.join(name).is_file()) { return Err("请选择同时包含 ffmpeg.exe、ffprobe.exe 的 bin 文件夹。".into()); }
            quiesce(&mut active, &root)?;
            fs::write(root.with_file_name("creative-ffmpeg.txt"),directory.to_string_lossy().as_bytes()).map_err(err)?;
        }
        Ok(StudioSettings {folder:root.display().to_string(),ffmpeg:media_path(&desktop_resources(&app)?,&root)?.map(|p|p.display().to_string())})
    }).await
}

const BACKUP_FORMAT:&str="chimon-creative-v1";

fn zip_path(path:String) -> Result<PathBuf> {
    let path=PathBuf::from(path);
    if path.is_absolute()&&path.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("zip")) { return Ok(path); }
    Err("请选择有效的 ZIP 文件。".into())
}

fn validate_entry(name:&str) -> bool {
    if matches!(name,"manifest.json"|"creative.dump") {return true;}
    let mut parts = name.split('/');
    matches!(parts.next(),Some("files"|"jobs")) && parts.clone().next().is_some() && parts.all(|part| {
        !part.is_empty() && part!="." && part!=".." && !part.ends_with(['.',' ']) && !part.chars().any(|c| c.is_control()||r#"\:<>|?*""#.contains(c))
            && !matches!(part.split('.').next().unwrap_or_default().to_ascii_uppercase().as_str(),"CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9")
    })
}

fn add_tree(out:&mut zip::ZipWriter<fs::File>, root:&Path, dir:&Path) -> Result<()> {
    for child in fs::read_dir(dir).map_err(err)? {
        let child=child.map_err(err)?;
        let entry=child.path();
        let kind=child.file_type().map_err(err)?;
        #[cfg(windows)]
        { use std::os::windows::fs::MetadataExt;
          if fs::symlink_metadata(&entry).map_err(err)?.file_attributes()&0x400!=0 {return Err("备份目录内不能包含链接。".into());} }
        if kind.is_dir() {add_tree(out,root,&entry)?;}
        else if kind.is_file() {
            let name=entry.strip_prefix(root).map_err(err)?.to_string_lossy().replace(std::path::MAIN_SEPARATOR,"/");
            if !validate_entry(&name) {return Err("素材路径不可迁移。".into());}
            out.start_file(name,zip::write::SimpleFileOptions::default().large_file(true)).map_err(err)?;
            std::io::copy(&mut fs::File::open(&entry).map_err(err)?,out).map_err(err)?;
        } else {return Err("备份目录内只允许普通文件。".into());}
    }
    Ok(())
}

fn snapshot(app:&tauri::AppHandle,path:&Path) -> Result<()> {
    use std::io::Write;
    let root=home()?.join("creative");
    if !root.join("postgres/initialized").is_file() {return Err("尚无作图与视频作品库可备份。".into());}
    let dest=path.parent().ok_or("无法定位输出文件夹。")?.canonicalize().map_err(err)?;
    if dest.starts_with(root.canonicalize().map_err(err)?) {return Err("请把备份存到作品库以外的文件夹。".into());}
    let scratch=tempfile::tempdir_in(&dest).map_err(err)?;
    let dump=scratch.path().join("creative.dump");
    let db=database(&desktop_resources(app)?,&root)?;
    let output=db.app.cmd("pg_dump.exe").args(["--format=custom","--no-owner","--no-privileges","--file"]).arg(&dump).arg(DATABASE).output().map_err(err)?;
    if !output.status.success() {return Err(format!("作品数据库备份失败：{}",String::from_utf8_lossy(&output.stderr)));}
    let mut temp=tempfile::NamedTempFile::new_in(&dest).map_err(err)?;
    let mut out=zip::ZipWriter::new(temp.reopen().map_err(err)?);
    let options=zip::write::SimpleFileOptions::default().large_file(true);
    out.start_file("manifest.json",options).map_err(err)?;
    out.write_all(serde_json::json!({"format":BACKUP_FORMAT}).to_string().as_bytes()).map_err(err)?;
    out.start_file("creative.dump",options).map_err(err)?;
    std::io::copy(&mut fs::File::open(dump).map_err(err)?,&mut out).map_err(err)?;
    for area in ["files","jobs"] { let dir=root.join(area); if dir.is_dir(){add_tree(&mut out,&root,&dir)?;} }
    out.finish().map_err(err)?.sync_all().map_err(err)?;
    temp.as_file_mut().sync_all().map_err(err)?;
    temp.persist_noclobber(path).map_err(err)?;
    Ok(())
}

fn unpack(path:&Path,stage:&Path) -> Result<()> {
    use std::io::Read;
    let mut zip=zip::ZipArchive::new(fs::File::open(path).map_err(err)?).map_err(err)?;
    if zip.len()>100_000 {return Err("备份含过多文件。".into());}
    let mut names=std::collections::HashSet::new();
    for i in 0..zip.len() {
        let mut file=zip.by_index(i).map_err(err)?;
        let name=file.name().to_owned();
        if !validate_entry(&name)||!file.is_file()||!names.insert(name.to_lowercase()) {return Err("备份内有非法路径或重复文件。".into());}
        if name=="manifest.json" {
            let mut manifest=String::new();
            file.take(4096).read_to_string(&mut manifest).map_err(err)?;
            let value:serde_json::Value=serde_json::from_str(&manifest).map_err(err)?;
            if value["format"]!=BACKUP_FORMAT {return Err("不是受支持的作图与视频备份。".into());}
            continue;
        }
        let target=stage.join(name);
        fs::create_dir_all(target.parent().ok_or("无效备份路径")?).map_err(err)?;
        let mut output=fs::OpenOptions::new().write(true).create_new(true).open(target).map_err(err)?;
        std::io::copy(&mut file,&mut output).map_err(err)?;
    }
    if !names.contains("manifest.json")||!names.contains("creative.dump") {return Err("备份缺少清单或作品数据库。".into());}
    Ok(())
}

fn restore(app:&tauri::AppHandle,path:&Path) -> Result<()> {
    let home=home()?;
    let root=home.join("creative");
    if root.exists() {return Err("已有作品库。先导出备份，完全退出工作台，将 creative 文件夹改名，再重开主工作台后导入。不会覆盖或合并。".into());}
    let stage=tempfile::tempdir_in(&home).map_err(err)?;
    unpack(path,stage.path())?;
    let dump=stage.path().join("creative.dump");
    {
        let db=database(&desktop_resources(app)?,stage.path())?;
        let output=db.app.cmd("pg_restore.exe").args(["--no-owner","--no-privileges","--single-transaction","--exit-on-error","--dbname",DATABASE]).arg(&dump).output().map_err(err)?;
        if !output.status.success(){return Err(format!("恢复作品数据库失败：{}",String::from_utf8_lossy(&output.stderr)));}
        db.app.query("UPDATE public.jobs SET state=CASE WHEN remote_id IS NULL AND submission_started_at IS NOT NULL THEN 'submission_unknown' ELSE 'interrupted' END,owner=NULL,lease_until=NULL,message='迁入后已暂停，请先核对原任务再恢复。' WHERE state IN ('queued','running','waiting_remote'); DELETE FROM public.events WHERE kind='worker.heartbeat';")?;
    }
    fs::remove_file(dump).map_err(err)?;
    if root.exists() {return Err("目标作品库已存在，未覆盖。".into());}
    fs::rename(stage.path(), &root).map_err(err)?;
    Ok(())
}

fn quiesce(active:&mut Option<Session>,root:&Path)->Result<()> {
    if let Some(s)=active.as_ref() {
        let hold = root.join("worker-hold");
        fs::write(&hold, b"").map_err(err)?;
        let running = s._db.app.query("BEGIN; SELECT pg_advisory_xact_lock(734815); SELECT count(*) FROM public.jobs WHERE state = 'running'; COMMIT;");
        let idle = running.as_ref().is_ok_and(|result| result.lines().last().is_some_and(|line| line.trim()=="0"));
        if !idle {
            fs::remove_file(&hold).map_err(err)?;
            running?;
            return Err("还有作图或视频任务在处理，请等待本轮操作结束再重启媒体工作进程或迁移。".into());
        }
        active.take();
        fs::remove_file(&hold).map_err(err)?;
    }
    Ok(())
}

async fn transfer(window:tauri::WebviewWindow,app:tauri::AppHandle,path:String,import:bool)->Result<()> {
    main_only(&window)?;
    let path=zip_path(path)?;
    if ["creative","creative-image"].iter().any(|label|app.get_webview_window(label).is_some()) { return Err("请先保存并关闭制作画布，再迁移。".into()); }
    blocking(move||{
        let state=app.state::<Studio>();
        let mut active=state.0.try_lock().map_err(|_|"请等待作图与视频的当前操作完成。")?;
        quiesce(&mut active, &home()?.join("creative"))?;
        if import {restore(&app,&path)} else {snapshot(&app,&path)}
    }).await
}

#[tauri::command]
pub async fn creative_export(window:tauri::WebviewWindow,app:tauri::AppHandle,path:String)->Result<()> {transfer(window,app,path,false).await}

#[tauri::command]
pub async fn creative_import(window:tauri::WebviewWindow,app:tauri::AppHandle,path:String)->Result<()> {transfer(window,app,path,true).await}
