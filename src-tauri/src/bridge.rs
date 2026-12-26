use crate::{Result, channel::Channel, db, err, home};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tauri::Manager;
const MANIFEST: &str = include_str!("../../extension/manifest.json");
pub fn expected_version() -> &'static str {
    static VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VERSION.get_or_init(|| {
        let manifest: Value = serde_json::from_str(MANIFEST).expect("valid extension manifest");
        manifest["version"]
            .as_str()
            .expect("extension version")
            .to_owned()
    })
}
const FILES: &[(&str, &str)] = &[
    ("worker.js", include_str!("../../extension/worker.js")),
    ("lookup.js", include_str!("../../extension/lookup.js")),
    ("popup.html", include_str!("../../extension/popup.html")),
    ("popup.js", include_str!("../../extension/popup.js")),
];
fn identity(channel: Channel) -> Value {
    serde_json::from_str(channel.extension_identity()).expect("extension identity")
}

pub fn origin(channel: Channel) -> String {
    let identity = identity(channel);
    format!(
        "chrome-extension://{}/",
        identity["id"].as_str().expect("extension ID")
    )
}

fn extension_manifest(channel: Channel) -> Result<String> {
    match channel {
        Channel::Production => Ok(MANIFEST.to_owned()),
        Channel::Test => {
            let mut manifest: Value = serde_json::from_str(MANIFEST).map_err(err)?;
            manifest["name"] = json!("CHIMON 开发信工作台（测试版）");
            manifest["key"] = identity(channel)["key"].clone();
            serde_json::to_string_pretty(&manifest).map_err(err)
        }
    }
}
fn write_if_changed(path: &Path, contents: &[u8]) -> Result<()> {
    if std::fs::read(path).as_deref().ok() == Some(contents) {
        return Ok(());
    }
    let directory = path.parent().ok_or("无法确定 Chrome 扩展文件所在目录")?;
    let mut staging = tempfile::NamedTempFile::new_in(directory).map_err(err)?;
    staging.write_all(contents).map_err(err)?;
    staging.persist(path).map_err(|e| err(e.error))?;
    Ok(())
}

fn prepare_dev_host(data: &Path, contents: &[u8]) -> Result<PathBuf> {
    // Windows locks a running EXE. Keep each build at its own path so both Cargo
    // and extension preparation can proceed while the previous port is open.
    let directory = data.join("chrome-host-dev");
    std::fs::create_dir_all(&directory).map_err(err)?;
    let digest = format!("{:x}", Sha256::digest(contents));
    let target = directory.join(format!("chimon-outreach-{digest}.exe"));
    write_if_changed(&target, contents)?;
    Ok(target)
}

fn native_host_executable(data: &Path) -> Result<PathBuf> {
    let current = std::env::current_exe().map_err(err)?;
    if !cfg!(debug_assertions) {
        return Ok(current);
    }
    prepare_dev_host(data, &std::fs::read(current).map_err(err)?)
}

pub fn firefox_id(channel:Channel)->&'static str {
    match channel {Channel::Production=>"outreach@chimon.local",Channel::Test=>"outreach-test@chimon.local"}
}

pub fn install(app: &tauri::AppHandle, browser:&str) -> Result<String> {
    let _ = app.path().app_data_dir().map_err(err)?;
    let h = home()?;
    let registry=match browser {
        "chrome" => r"Google\Chrome",
        "edge" => r"Microsoft\Edge",
        "brave" => r"BraveSoftware\Brave-Browser",
        "vivaldi" => "Vivaldi",
        "firefox" => "Mozilla",
        _ => return Err("未知浏览器".into()),
    };
    let firefox=browser=="firefox";
    let path = h.join(if firefox {"firefox-host.json"} else {"chrome-host.json"});
    let exe = native_host_executable(&h)?;
    let channel = Channel::current();
    let host_name = channel.native_host();
    let mut host = json!({"name":host_name,"description":"Chimon Outreach Browser Bridge","path":exe,"type":"stdio"});
    if firefox {host["allowed_extensions"]=json!([firefox_id(channel)]);}else{host["allowed_origins"]=json!([origin(channel)]);}
    write_if_changed(&path, &serde_json::to_vec_pretty(&host).map_err(err)?)?;
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("reg.exe");
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let result = cmd
        .arg("add")
        .arg(format!(
            r"HKCU\Software\{registry}\NativeMessagingHosts\{host_name}"
        ))
        .args(["/ve", "/t", "REG_SZ", "/d"])
        .arg(path)
        .arg("/f")
        .output()
        .map_err(err)?;
    if !result.status.success() {
        return Err("浏览器本地连接注册失败，请检查当前用户的安装权限".into());
    }
    let folder = h.join(if firefox {"firefox-extension"} else {"chrome-extension"});
    std::fs::create_dir_all(&folder).map_err(err)?;
    for (name, contents) in FILES {
        if firefox&&name.ends_with(".js") {
            let compatible=contents.replace("chrome.runtime.lastError?.message","connection.error?.message || browser.runtime.lastError?.message").replace("chrome.","browser.");
            write_if_changed(&folder.join(name),compatible.as_bytes())?;
        } else {write_if_changed(&folder.join(name),contents.as_bytes())?;}
    }
    let browser_config = format!("export const nativeHost = '{host_name}';\n");
    write_if_changed(&folder.join("native-host.js"), browser_config.as_bytes())?;
    let mut manifest=extension_manifest(channel)?;
    if firefox {
        let mut json:Value=serde_json::from_str(&manifest).map_err(err)?;
        let obj=json.as_object_mut().ok_or("浏览器扩展配置无效")?;
        obj.remove("key");
        obj.insert("background".into(),json!({"scripts":["worker.js"],"type":"module"}));
        obj.insert("browser_specific_settings".into(),json!({"gecko":{"id":firefox_id(channel),"strict_min_version":"128.0"}}));
        manifest=serde_json::to_string_pretty(&json).map_err(err)?;
    }
    write_if_changed(&folder.join("manifest.json"),manifest.as_bytes())?;
    Ok(folder.to_string_lossy().into_owned())
}
pub(crate) fn message(v: Value) -> Result<Value> {
    let kind = v["kind"].as_str().unwrap_or_default();
    if !matches!(kind, "poll" | "pulse" | "done" | "off") {
        return Err("未知浏览器消息".into());
    }
    let expected = expected_version();
    let reported = v["extensionVersion"].as_str();
    let compatible = reported == Some(expected);
    // Record unknown versions in one bucket; never let their requests lease or finish a search.
    db::browser_heartbeat(if compatible { expected } else { "legacy" }, kind != "off")?;
    if !compatible {
        let observed = match reported {
            Some(version)
                if version.len() <= 24
                    && version.bytes().all(|b| b.is_ascii_digit() || b == b'.') =>
            {
                format!("当前扩展 {version}")
            }
            _ => "当前扩展未报告版本".into(),
        };
        return Ok(
            json!({"error":format!("{observed}，工作台需要 {expected}。请准备扩展后，在 Chrome 扩展页重新加载 CHIMON。")}),
        );
    }
    // Chrome owns this process, so it can survive a desktop exit or crash.
    // Use the OS lock, not a saved job status, to decide whether to do work.
    if kind != "off" && !crate::desktop_is_running() {
        let cancel = if let (Some(id), Some(revision)) = (v["id"].as_i64(), v["revision"].as_i64())
        {
            db::release_search(id, revision)?;
            json!({"id":id,"revision":revision})
        } else {
            Value::Null
        };
        return Ok(json!({"desktopClosed":true,"cancel":cancel,"extensionVersion":expected}));
    }
    match kind {
        "poll" => Ok(json!({"task":db::search()?,"extensionVersion":expected})),
        "pulse" => {
            if let (Some(id), Some(revision)) = (v["id"].as_i64(), v["revision"].as_i64()) {
                if !db::renew_search(id, revision)? {
                    return Ok(
                        json!({"cancel":{"id":id,"revision":revision},"extensionVersion":expected}),
                    );
                }
            }
            Ok(json!({"ok":true,"extensionVersion":expected}))
        }
        "done" => {
            db::found(serde_json::from_value(v).map_err(err)?)?;
            Ok(json!({"ok":true,"extensionVersion":expected}))
        }
        _ => {
            if let (Some(id), Some(revision)) = (v["id"].as_i64(), v["revision"].as_i64()) {
                db::release_search(id, revision)?;
            }
            Ok(json!({"ok":true}))
        }
    }
}
pub fn serve() {
    if db::initialize().is_err() {
        return;
    }
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    loop {
        let mut len = [0u8; 4];
        if input.read_exact(&mut len).is_err() {
            break;
        }
        let len = u32::from_le_bytes(len) as usize;
        if !(1..=65_536).contains(&len) {
            break;
        }
        let mut b = vec![0; len];
        if input.read_exact(&mut b).is_err() {
            break;
        }
        let v = match serde_json::from_slice(&b).map_err(err).and_then(message) {
            Ok(v) => v,
            Err(e) => json!({"error":e}),
        };
        let Ok(b) = serde_json::to_vec(&v) else {
            break;
        };
        if output
            .write_all(&(b.len() as u32).to_le_bytes())
            .and_then(|_| output.write_all(&b))
            .and_then(|_| output.flush())
            .is_err()
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preparing_new_dev_host_preserves_the_open_previous_build() {
        let temp = tempfile::tempdir().unwrap();
        let previous = prepare_dev_host(temp.path(), b"old build").unwrap();
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1); // FILE_SHARE_READ, deny write and delete.
        }
        let _open = options.open(&previous).unwrap();
        let next = prepare_dev_host(temp.path(), b"new build").unwrap();
        assert_ne!(previous, next);
        assert_eq!(std::fs::read(previous).unwrap(), b"old build");
        assert_eq!(std::fs::read(&next).unwrap(), b"new build");
        assert_eq!(prepare_dev_host(temp.path(), b"new build").unwrap(), next);
    }
}
