use crate::{Result, daily, db, err, quote::store};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

fn str_at<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args[key].as_str().ok_or_else(|| format!("缺少字段 {key}"))
}
fn id(args: &Value, key: &str) -> Result<i64> {
    args[key]
        .as_i64()
        .filter(|id| *id > 0)
        .ok_or_else(|| format!("无效编号 {key}"))
}

fn request(name: &str, args: &Value) -> Result<Value> {
    match name {
        "daily_board" => daily::mobile_board(str_at(args, "day")?),
        "daily_change" => daily::mobile_change(args["action"].clone()),
        "jobs" => Ok(json!(db::jobs()?)),
        "workbook" => Ok(json!(db::detail_round(
            id(args, "id")?,
            args["offset"].as_u64().unwrap_or(0).min(500_000) as usize,
            "",
            args["search"].as_str().unwrap_or(""),
            25,
            args["round"].as_i64()
        )?)),
        "company" => Ok(json!(db::company_detail(
            id(args, "id")?,
            id(args, "company")?
        )?)),
        "quote_api" => quote(args),
        _ => Err("移动端不支持该操作".into()),
    }
}

fn quote(payload: &Value) -> Result<Value> {
    let name = str_at(payload, "action")?;
    let args = &payload["args"];
    if name == "boot" {
        return Ok(json!({"needsSetup":store::needs_setup()?}));
    }
    if name == "login" {
        let (token, user) =
            store::login(str_at(args, "username")?, str_at(args, "password")?, false)?;
        return Ok(json!({"token":token,"user":user}));
    }
    let token = str_at(payload, "token")?;
    let user = store::actor(token)?;
    match name {
        "me" => Ok(json!(user)),
        "logout" => {
            store::logout(token)?;
            Ok(Value::Null)
        }
        "list" => Ok(json!(store::list(
            &user,
            args["term"].as_str().unwrap_or(""),
            args["status"].as_str().unwrap_or("")
        )?)),
        "get" => Ok(json!(store::get(&user, id(args, "id")?)?)),
        "save" => Ok(json!(store::save(
            &user,
            serde_json::from_value(args["inquiry"].clone()).map_err(err)?
        )?)),
        "review" => Ok(json!(store::review(
            &user,
            id(args, "id")?,
            id(args, "revision")?,
            str_at(args, "decision")?,
            args["note"].as_str().unwrap_or("")
        )?)),
        "history" => store::history(&user, id(args, "id")?),
        "version" => Ok(json!(store::version(
            &user,
            id(args, "id")?,
            id(args, "revision")?
        )?)),
        "ai_translate" => tauri::async_runtime::block_on(crate::quote::ai::run("translate",args.clone())),
        "pref" if matches!(args["key"].as_str(),Some("styles"|"reply-templates"|"reply-copy-style")) => store::pref(
            &user,
            str_at(args,"key")?,
            args.get("value").map(Value::to_string).as_deref(),
        ),
        "search_mail" => db::search_content(str_at(args, "term")?),
        _ => Err("此询盘操作请在 Windows 工作台完成".into()),
    }
}

pub(crate) fn serve() -> Result<()> {
    let input = io::stdin();
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in input.lock().lines() {
        let line = line.map_err(err)?;
        let reply = serde_json::from_str::<Value>(&line)
            .map_err(err)
            .and_then(|data| request(str_at(&data, "command")?, &data["args"]));
        let reply = match reply {
            Ok(value) => json!({"ok":true,"value":value}),
            Err(msg) => json!({"ok":false,"error":msg}),
        };
        writeln!(out, "{reply}").map_err(err)?;
        out.flush().map_err(err)?;
    }
    Ok(())
}
