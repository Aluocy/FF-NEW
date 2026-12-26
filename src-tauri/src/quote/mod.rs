use crate::{Result, err};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
pub mod ai;
pub mod clipboard;
pub mod store;
const LABELS: [&str; 3] = ["quote-goods", "quote-business", "quote-truck"];
const PARTS: [&str; 3] = ["goods", "business", "truck"];
#[derive(Clone)]
struct Binding {
    token: String,
    id: i64,
    section: String,
    ready: bool,
    open: bool,
    normal_size: Option<tauri::LogicalSize<f64>>,
}
const FLOAT_MIN: tauri::LogicalSize<f64> = tauri::LogicalSize::new(270., 140.);
const FLOAT_COMPACT: tauri::LogicalSize<f64> = tauri::LogicalSize::new(270., 40.);
#[derive(Default)]
pub struct Windows(
    Mutex<HashMap<String, Binding>>,
    Mutex<HashMap<String, (i32, i32)>>,
    Mutex<()>,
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
fn notify_windows(app: &tauri::AppHandle) {
    let open = app.state::<Windows>().0.lock().unwrap().values().any(|b| b.open);
    let _ = app.emit_to(tauri::EventTarget::webview_window("main"), "quote-floats-visible", open);
}
pub fn window_destroyed(app: &tauri::AppHandle, label: &str) {
    if LABELS.contains(&label) {
        let state=app.state::<Windows>();
        state.0.lock().unwrap().remove(label);
        state.1.lock().unwrap().remove(label);
        let _ = app.emit_to(tauri::EventTarget::webview_window("main"), "quote-float-closed", label);
        notify_windows(app);
    }
}
fn flush_targets(bindings: &mut HashMap<String, Binding>) -> (Vec<String>, Vec<String>) {
    let mut ready = Vec::new();
    let mut discard = Vec::new();
    for label in LABELS {
        if let Some(b) = bindings.get_mut(label) {
            if !b.open || !b.ready {
                // The editor has never been displayed, so there is nothing to save.
                b.open = false;
                discard.push(label.to_string());
            } else {
                ready.push(label.to_string());
            }
        }
    }
    (ready, discard)
}
#[cfg(test)]
mod window_tests {
    use super::*;

    #[test]
    fn flush_only_waits_on_open_editors_and_cancels_delayed_startup() {
        let binding = |ready, open| Binding { token: "test".into(), id: 1, section: "goods".into(), ready, open, normal_size: None };
        let mut windows = HashMap::from([
            (LABELS[0].to_string(), binding(true, true)),
            (LABELS[1].to_string(), binding(false, true)),
            (LABELS[2].to_string(), binding(true, false)),
        ]);
        let (save, discard) = flush_targets(&mut windows);
        assert_eq!(save, [LABELS[0]]);
        assert_eq!(discard, [LABELS[1], LABELS[2]]);
        assert!(!windows[LABELS[1]].open);
        // A late ready message does not put the window back in the set to show.
        windows.get_mut(LABELS[1]).unwrap().ready = true;
        assert_eq!(flush_targets(&mut windows).0, [LABELS[0]]);
        windows.get_mut(LABELS[0]).unwrap().open = false;
        assert!(flush_targets(&mut windows).0.is_empty());
    }
}
pub fn close_all(app: &tauri::AppHandle) {
    app.state::<Windows>().1.lock().unwrap().clear();
    for label in LABELS {
        let _ = remember_layout(app, label);
    }
    for binding in app.state::<Windows>().0.lock().unwrap().values_mut(){binding.open=false;binding.ready=false;}
    for label in LABELS {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.hide();
        }
    }
    notify_windows(app);
}
fn show(app: &tauri::AppHandle, main: &WebviewWindow, token: &str, id: i64) -> Result<Value> {
    let u = store::actor(token)?;
    store::get(&u, id)?;
    let state = app.state::<Windows>();
    let _creating = state.2.lock().map_err(err)?;
    if state.0.lock().unwrap().values().any(|b| b.open && (b.id != id || b.token != token)) {
        return Err("另一条询盘仍有悬浮窗未关闭。请先处理该悬浮窗中的提示。".into());
    }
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
    let monitors = main.available_monitors().map_err(err)?;
    for (i, label) in LABELS.iter().enumerate() {
        let fallback = (
            pos.0 + (mw - 435. * scale).max(0.),
            pos.1 + 15. * scale + i as f64 * ((mh - 30. * scale) / 3.).min(245. * scale),
        );
        let specific = store::pref(&u, &format!("floating-{label}"), None)?;
        let s = if specific.is_object() { &specific } else { &saved[*label] };
        let mut x = s["x"].as_f64().unwrap_or(fallback.0);
        let mut y = s["y"].as_f64().unwrap_or(fallback.1);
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
        if let Some(existing)=app.get_webview_window(label) {
            if state.0.lock().unwrap().get(*label).is_some_and(|b|b.open) {
                return Err("悬浮窗正在切换，请稍后重试。".into());
            }
            existing.set_min_size(Some(FLOAT_MIN)).map_err(err)?;
            existing.set_size(tauri::LogicalSize::new(width,height)).map_err(err)?;
            existing.set_position(tauri::PhysicalPosition::new(x as i32,y as i32)).map_err(err)?;
            state.0.lock().unwrap().insert(label.to_string(),Binding{token:token.into(),id,section:PARTS[i].into(),ready:false,open:true,normal_size:None});
            app.emit_to(tauri::EventTarget::webview_window(*label), "quote-float-open", json!({"id":id})).map_err(err)?;
            continue;
        }
        state.0.lock().unwrap().insert(label.to_string(), Binding {
            token: token.into(), id, section: PARTS[i].into(), ready: false, open: true, normal_size: None,
        });
        let builder = WebviewWindowBuilder::new(
            app,
            *label,
            WebviewUrl::App(format!("quote-float.html?quoteFloat={}", PARTS[i]).into()),
        )
        .title(format!(
            "CHIMON · {}",
            ["整理货物", "商务回复", "卡车回复"][i]
        ))
        .inner_size(width, height)
        .min_inner_size(FLOAT_MIN.width, FLOAT_MIN.height)
        .visible(false)
        .decorations(false)
        .transparent(true)
        .zoom_hotkeys_enabled(false)
        .focused(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true);
        let built = crate::webview_profile(app, builder).build();
        let w = match built {
            Ok(w) => w,
            Err(e) => {
                state.0.lock().unwrap().remove(*label);
                notify_windows(app);
                return Err(err(e));
            }
        };
        w.set_position(tauri::PhysicalPosition::new(x as i32, y as i32))
            .map_err(err)?;
    }
    notify_windows(app);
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
    let size = match b.normal_size {
        Some(size) => size,
        None => w.inner_size().map_err(err)?.to_logical::<f64>(s),
    };
    let p = json!({"x":pos.x,"y":pos.y,"width":size.width,"height":size.height});
    store::pref(&u, &format!("floating-{label}"), Some(&p.to_string()))?;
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
    if label != "main" && action == "float_ack" {
        let result = val(&args, "result");
        if result != "failed" {
            return Err("未知便笺保存结果".into());
        }
        let _ = app.emit_to(
            tauri::EventTarget::webview_window("main"),
            "quote-float-flushed",
            json!({"request":args["request"],"label":label,"result":result}),
        );
        return Ok(Value::Null);
    }
    if label == "main" && action == "float_hide_all" {
        // The UI also needs to clear these windows after the login has expired.
        close_all(&app);
        return Ok(Value::Null);
    }
    if LABELS.contains(&label.as_str()) && action == "float_pending" {
        return Ok(json!(app.state::<Windows>().0.lock().unwrap().get(&label).is_some_and(|b| b.open && !b.ready)));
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
        binding.as_ref().ok_or("便笺会话已关闭")?;
        if !matches!(
            action.as_str(),
            "float_load"
                | "float_ready"
                | "float_close"
                | "float_zoom"
                | "float_compact"
                | "float_save"
                | "float_layout"
                | "ai_scan"
        ) {
            return Err("便笺不支持此操作".into());
        }
    } else if action.starts_with("float_")
        && !matches!(action.as_str(), "float_show" | "float_flush_request" | "float_prewarm") {
        return Err("此操作仅限便笺窗口".into());
    }
    match action.as_str() {
        "float_prewarm" => {
            if label!="main" { return Err("请从询盘主窗口预热便笺".into()); }
            let state = app.state::<Windows>();
            let _creating = state.2.lock().map_err(err)?;
            for (i,name) in LABELS.iter().enumerate(){
                if app.get_webview_window(name).is_none(){
                    let builder=WebviewWindowBuilder::new(&app,*name,WebviewUrl::App(format!("quote-float.html?quoteFloat={}&idle=1",PARTS[i]).into()))
                        .title("CHIMON · 询盘便笺").inner_size(410.,220.).min_inner_size(FLOAT_MIN.width,FLOAT_MIN.height)
                        .visible(false).decorations(false).transparent(true).zoom_hotkeys_enabled(false).focused(false).always_on_top(true).skip_taskbar(true).resizable(true);
                    crate::webview_profile(&app,builder).build().map_err(err)?;
                }
            }
            Ok(Value::Null)
        }
        "ai_scan" => ai::run("scan",args).await,
        "ai_fill" => ai::run("fill",args).await,
        "ai_translate" => ai::run("translate",args).await,
        "float_ready" => {
            let state = app.state::<Windows>();
            let mut bindings = state.0.lock().unwrap();
            let b = bindings.get_mut(&label).ok_or("便笺会话已关闭")?;
            if !b.open || b.id != num(&args, "id") { return Ok(json!(false)); }
            b.ready = true;
            if b.open { window.show().map_err(err)?; }
            Ok(json!(true))
        }
        "float_close" => {
            if binding.as_ref().is_none_or(|b| b.id != num(&args, "id")) {
                return Err("悬浮窗已切换到另一条询盘".into());
            }
            let _ = remember_layout(&app, &label);
            window.hide().map_err(err)?;
            if let Some(b)=app.state::<Windows>().0.lock().unwrap().get_mut(&label){b.open=false;b.ready=false;}
            let _ = app.emit_to(tauri::EventTarget::webview_window("main"), "quote-float-closed", &label);
            notify_windows(&app);
            Ok(Value::Null)
        }
        "float_layout" => {
            remember_layout(&app, &label)?;
            Ok(Value::Null)
        }
        "float_compact" => {
            let b = binding.as_ref().ok_or("便笺会话已关闭")?;
            let compact = args["compact"].as_bool().ok_or("缺少便笺缩略状态")?;
            if compact == b.normal_size.is_some() { return Ok(json!(compact)); }
            let scale = window.scale_factor().map_err(err)?;
            let (next, size, minimum, previous_minimum) = if compact {
                let full = window.inner_size().map_err(err)?.to_logical::<f64>(scale);
                (Some(full), FLOAT_COMPACT, FLOAT_COMPACT, FLOAT_MIN)
            } else {
                (None, b.normal_size.unwrap(), FLOAT_MIN, FLOAT_COMPACT)
            };
            window.set_min_size(Some(minimum)).map_err(err)?;
            if let Err(error) = window.set_size(size) {
                let _ = window.set_min_size(Some(previous_minimum));
                return Err(err(error));
            }
            if let Some(active) = app.state::<Windows>().0.lock().unwrap().get_mut(&label) {
                active.normal_size = next;
            }
            Ok(json!(compact))
        }
        "float_zoom" => {
            if binding.as_ref().is_some_and(|b| b.normal_size.is_some()) {
                return Err("请先展开便笺再缩放".into());
            }
            let z = args["zoom"].as_f64().unwrap_or(1.).clamp(0.6, 2.0);
            let old = store::pref(&user, &format!("zoom-{label}"), None)?
                .as_f64()
                .unwrap_or(1.).clamp(0.6, 2.0);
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
        "float_flush_request" => {
            let (ready, discard) = flush_targets(&mut app.state::<Windows>().0.lock().unwrap());
            if !ready.is_empty() {
                app.emit("quote-float-flush",json!({"request":args["request"],"windows":ready})).map_err(err)?;
            }
            for label in &discard {
                if let Some(window) = app.get_webview_window(label) {
                    window.hide().map_err(err)?;
                }
            }
            notify_windows(&app);
            Ok(json!(ready))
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
                "list" => Ok(json!(store::ledger(
                    &user,
                    val(&args, "term"),
                    val(&args, "status")
                )?)),
                "get" => Ok(json!(store::get(&user, num(&args, "id"))?)),
                "recovery" => store::recovery(&user,num(&args,"id"),args.get("value")),
                "reserve_number" => Ok(json!(store::reserve_number()?)),
                "company_template"=>store::company_template(&user,args.get("value")),
                "save" => {
                    let d = store::save_mode(
                        &user,
                        serde_json::from_value(args["inquiry"].clone()).map_err(err)?,
                        args["checkpoint"].as_bool().unwrap_or(true),
                    )?;
                    for label in LABELS {let _=app.emit_to(tauri::EventTarget::webview_window(label),"quote-changed",d.id);}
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
                    store::float_payload(&user,b.id,&b.section,&label,b.open&&!b.ready)
                }
                "float_save" => {
                    let b = binding.ok_or("不是便笺窗口")?;
                    if !b.open || !b.ready || b.id != num(&args, "id") || b.section != val(&args, "section") { return Err("悬浮窗已切换到另一条询盘，当前内容尚未保存。".into()); }
                    let previous = serde_json::from_value::<store::Block>(args["previous"].clone()).map_err(err)?;
                    let block = serde_json::from_value::<store::Block>(args["block"].clone()).map_err(err)?;
                    let d = store::save_section_draft(&user, b.id, &b.section, &previous, &block)?;
                    notify(&app,d.id);
                    Ok(json!({"id":d.id,"number":d.number,"title":d.title,"sections":{(b.section.clone()):d.sections.get(&b.section)}}))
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
