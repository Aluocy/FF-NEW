use crate::{Result, err};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
pub mod store;
const LABELS: [&str; 3] = ["quote-goods", "quote-business", "quote-truck"];
const PARTS: [&str; 3] = ["goods", "business", "truck"];
#[derive(Clone)]
struct Binding {
    token: String,
    id: i64,
    section: String,
}
#[derive(Default)]
pub struct Windows(
    Mutex<HashMap<String, Binding>>,
    Mutex<HashMap<String, (i32, i32)>>,
);

#[cfg(windows)]
fn cursor() -> Result<tauri::PhysicalPosition<i32>> {
    use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
    let mut p = POINT { x: 0, y: 0 };
    // GetCursorPos writes to this stack allocation in desktop pixel coordinates.
    if unsafe { GetCursorPos(&mut p) } == 0 {
        return Err(err(std::io::Error::last_os_error()));
    }
    Ok(tauri::PhysicalPosition::new(p.x, p.y))
}
#[cfg(not(windows))]
fn cursor() -> Result<tauri::PhysicalPosition<i32>> {
    Err("桌面便笺目前支持 Windows".into())
}
fn entry(name: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(crate::Channel::current().credential_service(), name).map_err(err)
}
fn secret(name: &str) -> Result<Option<String>> {
    match entry(name)?.get_password() {
        Ok(s) => Ok(Some(s)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(err(e)),
    }
}
fn write_secret(name: &str, value: Option<&str>) -> Result<()> {
    let e = entry(name)?;
    if let Some(v) = value {
        e.set_password(v).map_err(err)
    } else {
        match e.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(err(e)),
        }
    }
}
fn val<'a>(args: &'a Value, key: &str) -> &'a str {
    args[key].as_str().unwrap_or("")
}
fn num(args: &Value, key: &str) -> i64 {
    args[key].as_i64().unwrap_or(0)
}
fn notify(app: &tauri::AppHandle, id: i64) {
    let _ = app.emit("quote-changed", id);
}
pub fn close_all(app: &tauri::AppHandle) {
    app.state::<Windows>().1.lock().unwrap().clear();
    for label in LABELS {
        let _ = remember_layout(app, label);
    }
    app.state::<Windows>().0.lock().unwrap().clear();
    for label in LABELS {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.destroy();
        }
    }
}
fn show(app: &tauri::AppHandle, main: &WebviewWindow, token: &str, id: i64) -> Result<Value> {
    let u = store::actor(token)?;
    store::get(&u, id)?;
    let monitor = main.current_monitor().map_err(err)?;
    let scale = monitor.as_ref().map(|m| m.scale_factor()).unwrap_or(1.0);
    let (pos, mw, mh) = monitor
        .as_ref()
        .map(|m| {
            let a = m.work_area();
            (
                (a.position.x as f64, a.position.y as f64),
                a.size.width as f64,
                a.size.height as f64,
            )
        })
        .unwrap_or(((40., 40.), 1280., 800.));
    let saved = store::pref(&u, "floating", None)?;
    for (i, label) in LABELS.iter().enumerate() {
        app.state::<Windows>().0.lock().unwrap().insert(
            label.to_string(),
            Binding {
                token: token.into(),
                id,
                section: PARTS[i].into(),
            },
        );
        if let Some(w) = app.get_webview_window(label) {
            w.set_always_on_top(true).map_err(err)?;
            w.show().map_err(err)?;
            let _ = w.emit("quote-changed", id);
            continue;
        }
        let fallback = (
            pos.0 + (mw - 435. * scale).max(0.),
            pos.1 + 15. * scale + i as f64 * ((mh - 30. * scale) / 3.).min(245. * scale),
        );
        let s = &saved[*label];
        let mut x = s["x"].as_f64().unwrap_or(fallback.0);
        let mut y = s["y"].as_f64().unwrap_or(fallback.1);
        let monitors = main.available_monitors().map_err(err)?;
        let on_screen = monitors.iter().any(|m| {
            let p = m.position();
            let sz = m.size();
            x >= p.x as f64
                && x + 100. < (p.x + sz.width as i32) as f64
                && y >= p.y as f64
                && y + 50. < (p.y + sz.height as i32) as f64
        });
        if !on_screen {
            x = fallback.0;
            y = fallback.1
        }
        let width = s["width"].as_f64().unwrap_or(410.).clamp(270., 1000.);
        let height = s["height"].as_f64().unwrap_or(220.).clamp(140., 800.);
        let w = WebviewWindowBuilder::new(
            app,
            *label,
            WebviewUrl::App(format!("index.html?quoteFloat={}", PARTS[i]).into()),
        )
        .title(format!(
            "CHIMON · {}",
            ["整理货物", "商务回复", "卡车回复"][i]
        ))
        .inner_size(width, height)
        .min_inner_size(270., 140.)
        .visible(false)
        .decorations(false)
        .focused(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true)
        .build()
        .map_err(err)?;
        w.set_position(tauri::PhysicalPosition::new(x as i32, y as i32))
            .map_err(err)?;
        w.show().map_err(err)?;
    }
    Ok(json!(true))
}
fn remember_layout(app: &tauri::AppHandle, label: &str) -> Result<()> {
    let bind = app.state::<Windows>().0.lock().unwrap().get(label).cloned();
    let Some(b) = bind else { return Ok(()) };
    let Ok(u) = store::actor(&b.token) else {
        return Ok(());
    };
    let Some(w) = app.get_webview_window(label) else {
        return Ok(());
    };
    let s = w.scale_factor().map_err(err)?;
    let pos = w.outer_position().map_err(err)?;
    let size = w.inner_size().map_err(err)?;
    let mut p = store::pref(&u, "floating", None)?;
    if !p.is_object() {
        p = json!({})
    }
    p[label] =
        json!({"x":pos.x,"y":pos.y,"width":size.width as f64/s,"height":size.height as f64/s});
    store::pref(&u, "floating", Some(&p.to_string()))?;
    Ok(())
}
#[tauri::command]
pub async fn quote_api(
    app: tauri::AppHandle,
    window: WebviewWindow,
    action: String,
    token: Option<String>,
    args: Option<Value>,
) -> Result<Value> {
    let args = args.unwrap_or(json!({}));
    let label = window.label().to_string();
    if label != "main" && !LABELS.contains(&label.as_str()) {
        return Err("未知窗口".into());
    }
    // Track the pointer in physical desktop coordinates. WebView pointer capture
    // keeps the drag active even if the pointer has already left the note.
    if label != "main"
        && matches!(
            action.as_str(),
            "float_drag_begin" | "float_drag_move" | "float_drag_end"
        )
    {
        let state = app.state::<Windows>();
        if !state.0.lock().unwrap().contains_key(&label) {
            return Err("便笺会话已关闭".into());
        }
        match action.as_str() {
            "float_drag_begin" => {
                let scale = window.scale_factor().map_err(err)?;
                let x = args["clientX"].as_f64().ok_or("缺少拖动起点")?;
                let y = args["clientY"].as_f64().ok_or("缺少拖动起点")?;
                state.1.lock().unwrap().insert(
                    label,
                    ((x * scale).round() as i32, (y * scale).round() as i32),
                );
            }
            "float_drag_move" => {
                let offset = state.1.lock().unwrap().get(&label).copied();
                if let Some((x, y)) = offset {
                    let p = cursor()?;
                    window
                        .set_position(tauri::PhysicalPosition::new(p.x - x, p.y - y))
                        .map_err(err)?;
                }
            }
            _ => {
                let offset = state.1.lock().unwrap().remove(&label);
                if let Some((x, y)) = offset {
                    let p = cursor()?;
                    window
                        .set_position(tauri::PhysicalPosition::new(p.x - x, p.y - y))
                        .map_err(err)?;
                }
            }
        }
        return Ok(Value::Null);
    }
    if label == "main" && action == "boot" {
        #[cfg(debug_assertions)]
        if let Some(smoke) = app.try_state::<Smoke>() {
            return Ok(
                json!({"needsSetup":false,"token":smoke.0,"user":store::actor(&smoke.0)?,"saved":null}),
            );
        }
        return crate::blocking(move || {
            let needs = store::needs_setup()?;
            let auto = secret("quote-auto-session")?;
            let restored = auto.as_deref().and_then(|t| store::actor(t).ok());
            let saved = secret("quote-saved-login")?.and_then(|v| serde_json::from_str::<Value>(&v).ok());
            Ok(json!({"needsSetup":needs,"token":if restored.is_some(){auto}else{None},"user":restored,"saved":saved}))
        }).await;
    }
    if label == "main" && matches!(action.as_str(), "setup" | "login") {
        return crate::blocking(move || {
            let username = val(&args, "username").trim();
            let pass = val(&args, "password");
            let persistent = args["auto"].as_bool().unwrap_or(false);
            let (t, u) = if action == "setup" {
                store::setup(username, pass, persistent)?
            } else {
                store::login(username, pass, persistent)?
            };
            let saved = args["remember"]
                .as_bool()
                .unwrap_or(false)
                .then(|| json!({"username":username,"password":pass}).to_string());
            let saved_result = write_secret("quote-auto-session", persistent.then_some(t.as_str()))
                .and_then(|_| write_secret("quote-saved-login", saved.as_deref()));
            if let Err(e) = saved_result {
                let _ = store::logout(&t);
                return Err(format!("无法保存此设备凭据，请重新登录：{e}"));
            }
            Ok(json!({"token":t,"user":u}))
        })
        .await;
    }
    let binding = if label != "main" {
        app.state::<Windows>()
            .0
            .lock()
            .unwrap()
            .get(&label)
            .cloned()
    } else {
        None
    };
    let effective = binding
        .as_ref()
        .map(|b| b.token.clone())
        .or(token)
        .ok_or("请先登录询盘工作台")?;
    let user = store::actor(&effective)?;
    if label != "main" {
        let b = binding.as_ref().ok_or("便笺会话已关闭")?;
        if !matches!(
            action.as_str(),
            "float_load" | "float_close" | "float_zoom" | "float_save" | "float_layout"
        ) {
            return Err("便笺不支持此操作".into());
        }
        store::get(&user, b.id)?;
    }
    match action.as_str() {
        "float_close" => {
            let _ = remember_layout(&app, &label);
            window.hide().map_err(err)?;
            Ok(Value::Null)
        }
        "float_layout" => {
            remember_layout(&app, &label)?;
            Ok(Value::Null)
        }
        "float_zoom" => {
            let z = args["zoom"].as_f64().unwrap_or(1.).clamp(0.6, 2.0);
            let old = store::pref(&user, &format!("zoom-{label}"), None)?
                .as_f64()
                .unwrap_or(1.);
            let size = window.inner_size().map_err(err)?;
            let scale = window.scale_factor().map_err(err)?;
            window
                .set_size(tauri::LogicalSize::new(
                    (size.width as f64 / scale * z / old).clamp(270., 1200.),
                    (size.height as f64 / scale * z / old).clamp(140., 1000.),
                ))
                .map_err(err)?;
            store::pref(&user, &format!("zoom-{label}"), Some(&z.to_string()))?;
            Ok(json!(z))
        }
        "float_show" => show(&app, &window, &effective, num(&args, "id")),
        "float_hide_all" => {
            for l in LABELS {
                if let Some(w) = app.get_webview_window(l) {
                    let _ = remember_layout(&app, l);
                    w.hide().map_err(err)?
                }
            }
            Ok(Value::Null)
        }
        "logout" => {
            close_all(&app);
            write_secret("quote-auto-session", None)?;
            store::logout(&effective)?;
            Ok(Value::Null)
        }
        _ => {
            crate::blocking(move || match action.as_str() {
                "me" => Ok(json!(user)),
                "search_mail" => crate::db::search_content(val(&args, "term")),
                "list" => Ok(json!(store::list(
                    &user,
                    val(&args, "term"),
                    val(&args, "status")
                )?)),
                "get" => Ok(json!(store::get(&user, num(&args, "id"))?)),
                "save" => {
                    let d = store::save(
                        &user,
                        serde_json::from_value(args["inquiry"].clone()).map_err(err)?,
                    )?;
                    notify(&app, d.id);
                    Ok(json!(d))
                }
                "review" => {
                    let d = store::review(
                        &user,
                        num(&args, "id"),
                        num(&args, "revision"),
                        val(&args, "decision"),
                        val(&args, "note"),
                    )?;
                    notify(&app, d.id);
                    Ok(json!(d))
                }
                "history" => store::history(&user, num(&args, "id")),
                "version" => Ok(json!(store::version(
                    &user,
                    num(&args, "id"),
                    num(&args, "revision")
                )?)),
                "users" => Ok(json!(store::users(&user)?)),
                "user_create" => {
                    store::create_user(&user, val(&args, "username"), val(&args, "password"))?;
                    Ok(Value::Null)
                }
                "user_set_admin" => {
                    store::set_admin(
                        &user,
                        val(&args, "username"),
                        args["grant"].as_bool().ok_or("缺少权限设置")?,
                    )?;
                    Ok(Value::Null)
                }
                "user_set_supervisor" => {
                    let username = match args.get("username") {
                        Some(Value::Null) => None,
                        Some(Value::String(username)) => Some(username.as_str()),
                        _ => return Err("请选择主管用户名".into()),
                    };
                    store::set_supervisor(&user, username)?;
                    Ok(Value::Null)
                }
                "user_change" => {
                    store::change_user(
                        &user,
                        num(&args, "id"),
                        args["active"].as_bool(),
                        args["password"].as_str(),
                        args["oldPassword"].as_str(),
                    )?;
                    close_all(&app);
                    Ok(Value::Null)
                }
                "pref" => {
                    let key = val(&args, "key");
                    let value = args.get("value").map(Value::to_string);
                    let saved = store::pref(&user, key, value.as_deref())?;
                    if key == "desktop-typography" && value.is_some() {
                        let _ = app.emit("quote-typography-changed", ());
                    }
                    Ok(saved)
                }
                "float_load" => {
                    let b = binding.ok_or("不是便笺窗口")?;
                    let d = store::get(&user, b.id)?;
                    let zoom = store::pref(&user, &format!("zoom-{label}"), None)?;
                    let fonts = store::pref(&user, "desktop-typography", None)?;
                    let legacy = store::pref(&user, "styles", None)?;
                    let legacy_section = &legacy[&b.section];
                    Ok(json!({"inquiry":d,"section":b.section,"zoom":zoom.as_f64().unwrap_or(1.),
                        "typography":fonts[&b.section],"legacyStyle":{
                            "font":legacy_section["font"],"size":legacy_section["size"],"spacing":legacy_section["spacing"]
                        }}))
                }
                "float_save" => {
                    let b = binding.ok_or("不是便笺窗口")?;
                    let mut d = store::get(&user, b.id)?;
                    if d.id != num(&args, "id") || d.revision != num(&args, "revision") {
                        return Err("询盘已更新，请载入最新内容后再编辑便笺".into());
                    }
                    d.sections.insert(
                        b.section,
                        serde_json::from_value(args["block"].clone()).map_err(err)?,
                    );
                    let d = store::save(&user, d)?;
                    notify(&app, d.id);
                    Ok(json!(d))
                }
                _ => Err("未知询盘操作".into()),
            })
            .await
        }
    }
}

// Available only in debug builds. The caller has already selected an isolated
// temporary data directory; this never reads/writes real accounts or keyring.
#[cfg(debug_assertions)]
struct Smoke(String);
#[cfg(debug_assertions)]
pub fn smoke(app: &tauri::AppHandle) -> Result<()> {
    use std::collections::BTreeMap;
    let (token, user) = store::setup("窗口验收账号", "temporary-only-quote-smoke", false)?;
    let blocks = [
        (
            "original",
            "<p>Please quote airfreight for tyre moulds.</p><table><tr><th>Weight</th><th>Dimensions</th></tr><tr><td>135 KG</td><td>78 × 78 × 140 CM</td></tr></table>",
            "Please quote airfreight for tyre moulds. 135 KG 78 × 78 × 140 CM",
        ),
        (
            "goods",
            "<p>FOB QINGDAO - DEL//135KGS//1CASE//0.86CBM</p><p>78 × 78 × 140 CM</p><p>货交青岛，可送北京、郑州、上海。不要 JL。</p>",
            "FOB QINGDAO - DEL//135KGS//1CASE//0.86CBM\n78 × 78 × 140 CM\n货交青岛，可送北京、郑州、上海。不要 JL。",
        ),
        (
            "business",
            "<p>朗越 北京SQ DEL +100 19.5</p><p>泽坤 郑州CX DEL +100 17</p><p>涉鹿迅 上海MU/AI DEL +100 18</p>",
            "朗越 北京SQ DEL +100 19.5\n泽坤 郑州CX DEL +100 17\n涉鹿迅 上海MU/AI DEL +100 18",
        ),
        (
            "truck",
            "<p>首都 240 元 / 次日</p><p>浦东、郑州 280 元 / 次日</p>",
            "首都 240 元 / 次日\n浦东、郑州 280 元 / 次日",
        ),
    ];
    let mut sections = BTreeMap::new();
    for key in store::SECTIONS {
        sections.insert(key.into(), store::Block::default());
    }
    for (key, html, text) in blocks {
        sections.insert(
            key.into(),
            store::Block {
                html: html.into(),
                text: text.into(),
            },
        );
    }
    let d = store::save(
        &user,
        store::Inquiry {
            title: "青岛 → 新德里 · 原生三窗验收".into(),
            customer: "Demo Logistics".into(),
            source: "邮件".into(),
            received: "2026-12-06T10:00".into(),
            route: "FOB QINGDAO → DEL".into(),
            cargo: "135 KG · 1 CASE · 0.86 CBM".into(),
            stage: "待报价".into(),
            sections,
            ..Default::default()
        },
    )?;
    app.manage(Smoke(token.clone()));
    if let Some(main) = app.get_webview_window("main") {
        show(app, &main, &token, d.id)?;
    }
    Ok(())
}
