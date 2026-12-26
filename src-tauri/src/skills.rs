use crate::{Result, blocking, err};
use calamine::{Data, Reader, Xls, open_workbook};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tauri::Manager;

include!(concat!(env!("OUT_DIR"), "/skill_resources.rs"));

fn read_legacy(path: &Path) -> Result<Value> {
    if std::fs::metadata(path).map_err(err)?.len() > 80_000_000 {
        return Err("XLS 文件超过 80 MB。".into());
    }
    let mut wb: Xls<_> = open_workbook(path).map_err(err)?;
    let mut sheets = Vec::new();
    for name in wb.sheet_names().to_vec() {
        let range = wb.worksheet_range(&name).map_err(err)?;
        if range.get_size().0.saturating_mul(range.get_size().1) > 4_000_000 {
            return Err("XLS 工作表过大。".into());
        }
        let (start_row, start_col) = range.start().unwrap_or((0, 0));
        let mut rows = vec![Vec::new(); start_row as usize];
        for row in range.rows() {
            let mut out = vec![Value::Null; start_col as usize];
            out.extend(row.iter().map(|v| match v {
                Data::Empty => Value::Null,
                Data::String(s) => json!(s),
                Data::Int(n) => json!(n),
                Data::Float(n) => json!(n),
                Data::Bool(b) => json!(b),
                _ => json!(v.to_string()),
            }));
            rows.push(out);
        }
        sheets.push(json!([name, rows]));
    }
    Ok(json!(sheets))
}

fn run(mut request: Value, bundled: Option<PathBuf>) -> Result<Value> {
    let work = tempfile::Builder::new()
        .prefix("chimon-skills-")
        .tempdir()
        .map_err(err)?;
    for (name, bytes) in SKILL_RESOURCES {
        let path = work.path().join(name);
        std::fs::create_dir_all(path.parent().ok_or("无效的程序资源路径")?).map_err(err)?;
        std::fs::write(path, bytes).map_err(err)?;
    }
    if matches!(
        request["kind"].as_str(),
        Some("inspect" | "table" | "exportTable")
    ) {
        let mut legacy = BTreeSet::new();
        for path in request["paths"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(PathBuf::from)
        {
            let paths = if path.is_dir() {
                std::fs::read_dir(&path)
                    .map_err(err)?
                    .filter_map(|e| e.ok().map(|entry| entry.path()))
                    .collect()
            } else {
                vec![path]
            };
            for x in paths {
                if x.is_absolute()
                    && x.is_file()
                    && x.extension().is_some_and(|e| e.eq_ignore_ascii_case("xls"))
                    && !x
                        .file_name()
                        .is_some_and(|e| e.to_string_lossy().starts_with("~$"))
                {
                    legacy.insert(x.canonicalize().map_err(err)?);
                }
            }
        }
        if legacy.len() > 300 {
            return Err("最多处理 300 份表格。".into());
        }
        request["legacy"] = json!({});
        for (i, path) in legacy.into_iter().enumerate() {
            let dst = work.path().join(format!("legacy-{i}.json"));
            std::fs::write(&dst, serde_json::to_vec(&read_legacy(&path)?).map_err(err)?)
                .map_err(err)?;
            let display = path.to_string_lossy();
            let key = if let Some(unc) = display.strip_prefix(r"\\?\UNC\") {
                format!(r"\\{unc}")
            } else {
                display.trim_start_matches(r"\\?\").to_owned()
            };
            request["legacy"][key.to_lowercase()] = json!(dst);
        }
    }
    let raw = serde_json::to_vec(&request).map_err(err)?;
    if raw.len() > 24_000_000 {
        return Err("请求过大，请分批操作。".into());
    }
    let mut command = Command::new(crate::jc_local::interpreter(bundled)?);
    command
        .args(["-I", "-B", "-X", "utf8"])
        .arg(work.path().join("bridge.py"))
        .current_dir(work.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn().map_err(err)?;
    if let Some(mut input) = child.stdin.take() {
        input.write_all(&raw).map_err(err)?;
    }
    let output = child.wait_with_output().map_err(err)?;
    if !output.status.success() {
        return Err(format!(
            "技能处理程序启动失败：{}",
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .last()
                .unwrap_or("请检查 Python 环境。")
        ));
    }
    let result: Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "技能没有返回可解析的结果。".to_string())?;
    if let Some(e) = result["error"].as_str() {
        return Err(e.to_owned());
    }
    result
        .get("value")
        .cloned()
        .ok_or("技能没有返回结果。".into())
}

#[tauri::command]
pub(crate) async fn skill_workbench(
    window: tauri::WebviewWindow,
    mut request: Value,
) -> Result<Value> {
    if window.label() != "main" || !request.is_object() {
        return Err("请在桌面主窗口操作技能。".into());
    }
    let kind = request["kind"].as_str().unwrap_or("").to_owned();
    if !matches!(
        kind.as_str(),
        "inspect"
            | "table"
            | "exportTable"
            | "cleanup"
            | "applyCleanup"
            | "contentCatalog"
            | "loadPreset"
            | "importBatch"
            | "checkContent"
            | "exportContent"
            | "exportPriceSource"
            | "generateContent"
    ) {
        return Err("未知的技能操作。".into());
    }
    let bundled = window
        .path()
        .resource_dir()
        .ok()
        .map(|p| p.join("python-runtime/python.exe"));
    if matches!(kind.as_str(), "inspect" | "table" | "exportTable") {
        let mut data = Vec::new();
        let refs = request["jc"].as_array().cloned().unwrap_or_default();
        if refs.len() > 25 {
            return Err("每批最多选择 25 个 JC 国家名单。".into());
        }
        for selection in refs {
            let profile = selection["profile"]
                .as_str()
                .ok_or("请选择 JC 资料夹。")?
                .to_owned();
            let country = selection["country"]
                .as_str()
                .ok_or("请选择 JC 国家名单。")?
                .to_owned();
            let p = bundled.clone();
            data.push(
                blocking(move || {
                    crate::jc_local::run(
                        crate::jc_local::Request::SkillRows { profile, country },
                        p,
                    )
                })
                .await?,
            );
        }
        request["jcData"] = json!(data);
    }
    if kind == "generateContent" {
        let mut input = request.clone();
        input["kind"] = json!("generationPrompt");
        let p = bundled.clone();
        let work = blocking(move || run(input, p)).await?;
        let count = request["count"].as_u64().unwrap_or(0);
        let model = blocking(crate::db::selected_model).await?;
        let data = crate::model::skill_batch_json(
            &model,
            work["instructions"].as_str().unwrap_or(""),
            work["input"].as_str().unwrap_or(""),
            (6500 + count * 1200).min(35000) as u32,
            request["mode"] == "ice",
        )
        .await?;
        request["items"] = data;
        request["kind"] = json!("checkContent");
    }
    blocking(move || run(request, bundled)).await
}
