use crate::{Result, err, home};
use serde::Deserialize;
use serde_json::Value;
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
};

static SERIAL: Mutex<()> = Mutex::new(());
static LAST_EXPORT: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Deserialize, serde::Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Request {
    Overview,
    Doctor,
    Create {
        name: String,
    },
    Select {
        profile: String,
    },
    SetProject {
        source: String,
    },
    ProjectLauncher {
        launcher: Launcher,
    },
    Scan {
        source: String,
    },
    Claim {
        source: String,
        profile: String,
        ids: Vec<String>,
        same_account: bool,
    },
    ImportCsv {
        profile: String,
        path: String,
        country: String,
    },
    CompanyList {
        profile: String,
        country: String,
        pending_only: bool,
        page: u32,
    },
    OpenDirectory,
    PreviewExport {
        profile: String,
        country: String,
        page: u32,
    },
    Export {
        profile: String,
        country: String,
        revision: String,
        path: String,
    },
    Reveal {
        path: String,
    },
}

#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Launcher {
    Menu,
    Test,
    All,
}

fn interpreter() -> Result<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute() && !dir.ends_with("WindowsApps"))
        .map(|dir| {
            dir.join(if cfg!(windows) {
                "python.exe"
            } else {
                "python3"
            })
        })
        .find(|p| p.is_file())
        .ok_or_else(|| {
            "未找到可用的 Python。请先安装 Python 3.10 或更新版本并加入 PATH，再重启工作台。".into()
        })
}

fn run(request: Request) -> Result<Value> {
    if matches!(request, Request::OpenDirectory) {
        tauri_plugin_opener::open_url("https://www.jctrans.com/cn/company/", None::<&str>)
            .map_err(err)?;
        return Ok(Value::Null);
    }
    let _guard = SERIAL.lock().map_err(err)?;
    if let Request::Reveal { path } = &request {
        let file = PathBuf::from(path).canonicalize().map_err(err)?;
        if !file.is_file() || LAST_EXPORT.lock().map_err(err)?.as_ref() != Some(&file) {
            return Err("只能定位本功能生成的 Excel 文件。".into());
        }
        tauri_plugin_opener::reveal_item_in_dir(&file).map_err(err)?;
        return Ok(Value::Null);
    }
    let body = serde_json::to_vec(&request).map_err(err)?;
    if body.len() > 64_000 {
        return Err("资料夹请求内容过长。".into());
    }
    let python = interpreter()?;
    let root = home()?.join("jc-local");
    let temp = tempfile::Builder::new()
        .prefix("chimon-jc-local-")
        .tempdir()
        .map_err(err)?;
    for (name, code) in [
        (
            "desktop_bridge.py",
            include_str!("../jc_local/desktop_bridge.py"),
        ),
        (
            "offline_manager.py",
            include_str!("../jc_local/offline_manager.py"),
        ),
        ("xlsx_export.py", include_str!("../jc_local/xlsx_export.py")),
    ] {
        std::fs::write(temp.path().join(name), code).map_err(err)?;
    }
    let mut cmd = Command::new(python);
    cmd.args(["-I", "-B", "-X", "utf8"])
        .arg(temp.path().join("desktop_bridge.py"))
        .arg(&root)
        .current_dir(temp.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut process = cmd
        .spawn()
        .map_err(|_| "无法启动本地资料处理程序。请检查 Python 环境。".to_string())?;
    if let Some(mut input) = process.stdin.take() {
        input.write_all(&body).map_err(err)?;
    }
    let result = process.wait_with_output().map_err(err)?;
    if !result.status.success() {
        return Err("无法处理本地资料。请检查 Python 环境或重新选择文件。".into());
    }
    let response: Value = serde_json::from_slice(&result.stdout).map_err(err)?;
    if let Some(message) = response["error"].as_str() {
        return Err(message.to_owned());
    }
    if matches!(request, Request::ProjectLauncher { .. }) {
        let path = response["value"]
            .as_str()
            .ok_or("找不到原版采集启动文件。")?;
        let file = PathBuf::from(path).canonicalize().map_err(err)?;
        tauri_plugin_opener::reveal_item_in_dir(&file).map_err(err)?;
        return Ok(Value::Null);
    }
    if matches!(request, Request::Export { .. }) {
        let path = response["value"]["path"]
            .as_str()
            .ok_or("没有返回导出路径。")?;
        *LAST_EXPORT.lock().map_err(err)? = Some(PathBuf::from(path).canonicalize().map_err(err)?);
    }
    Ok(response["value"].clone())
}

#[tauri::command]
pub(crate) async fn jc_local(window: tauri::WebviewWindow, request: Request) -> Result<Value> {
    if window.label() != "main" {
        return Err("请在桌面主窗口操作 JC 客户资料夹。".into());
    }
    crate::blocking(move || run(request)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_runner_uses_an_isolated_archive() {
        if interpreter().is_err() {
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| *h.borrow_mut() = Some(temp.path().to_path_buf()));
        let env = run(Request::Doctor).unwrap();
        assert_eq!(env["version"], "2.1.6");
        assert_eq!(
            env["dataRoot"].as_str().map(PathBuf::from),
            Some(temp.path().join("jc-local/data/offline"))
        );
        let result = run(Request::Create {
            name: "后台验证".into(),
        })
        .unwrap();
        assert_eq!(result["profiles"][0]["name"], "后台验证");
        assert!(
            temp.path()
                .join("jc-local/data/offline/profiles.json")
                .is_file()
        );
        assert_eq!(run(Request::Overview).unwrap()["active"], result["active"]);
        crate::TEST_HOME.with(|h| *h.borrow_mut() = None);
    }
}
