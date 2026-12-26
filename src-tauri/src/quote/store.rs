use crate::{Result, err, home};
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{
        SaltString,
        rand_core::{OsRng, RngCore},
    },
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub fn open() -> Result<Connection> {
    let c = Connection::open(home()?.join("inquiries.sqlite3")).map_err(err)?;
    c.busy_timeout(Duration::from_secs(8)).map_err(err)?;
    c.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
    Ok(c)
}
pub fn initialize() -> Result<()> {
    let mut c = open()?;
    c.execute_batch(r#"
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS quote_users(id INTEGER PRIMARY KEY,username TEXT NOT NULL UNIQUE COLLATE NOCASE,name TEXT NOT NULL,role TEXT NOT NULL CHECK(role IN ('staff','supervisor')),password TEXT NOT NULL,active INTEGER NOT NULL DEFAULT 1,failures INTEGER NOT NULL DEFAULT 0,locked_until INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS quote_sessions(token TEXT PRIMARY KEY,user INTEGER NOT NULL REFERENCES quote_users(id),expires INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS inquiries(id INTEGER PRIMARY KEY,owner INTEGER NOT NULL REFERENCES quote_users(id),revision INTEGER NOT NULL,data TEXT NOT NULL,search TEXT NOT NULL,received TEXT NOT NULL,updated INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS inquiries_received ON inquiries(received DESC,id DESC);
CREATE TABLE IF NOT EXISTS quote_versions(inquiry INTEGER NOT NULL REFERENCES inquiries(id),revision INTEGER NOT NULL,data TEXT NOT NULL,actor INTEGER NOT NULL REFERENCES quote_users(id),created INTEGER NOT NULL,PRIMARY KEY(inquiry,revision));
CREATE TABLE IF NOT EXISTS quote_reviews(id INTEGER PRIMARY KEY,inquiry INTEGER NOT NULL REFERENCES inquiries(id),revision INTEGER NOT NULL,decision TEXT NOT NULL,note TEXT NOT NULL,actor INTEGER NOT NULL REFERENCES quote_users(id),created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS quote_preferences(user INTEGER NOT NULL REFERENCES quote_users(id),key TEXT NOT NULL,value TEXT NOT NULL,PRIMARY KEY(user,key));
CREATE TABLE IF NOT EXISTS quote_number_settings(id INTEGER PRIMARY KEY CHECK(id=1),prefix TEXT NOT NULL,next INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS quote_workspace_settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);
INSERT OR IGNORE INTO quote_number_settings SELECT 1,'CMZY',COALESCE(MAX(id),0)+1 FROM inquiries;
"#).map_err(err)?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let migrated = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('quote_users') WHERE name='is_admin')",
            [],
            |r| r.get::<_, bool>(0),
        )
        .map_err(err)?;
    if !migrated {
        // Preserve the account-management access that legacy supervisors already had.
        tx.execute_batch("ALTER TABLE quote_users ADD COLUMN is_admin INTEGER NOT NULL DEFAULT 0 CHECK(is_admin IN (0,1)); UPDATE quote_users SET is_admin=1 WHERE role='supervisor';").map_err(err)?;
    }
    let legacy:Vec<(i64,String,String)>={
        let mut stmt=tx.prepare("SELECT id,data,search FROM inquiries WHERE length(json_extract(data,'$.number')) BETWEEN 7 AND 18 AND json_extract(data,'$.number') GLOB '*[0-9][0-9][0-9][0-9][0-9][0-9]'").map_err(err)?;
        stmt.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(err)?.collect::<rusqlite::Result<_>>().map_err(err)?
    };
    for (id,raw,search) in legacy {
        let mut data:Value=serde_json::from_str(&raw).map_err(err)?;
        let Some(old)=data["number"].as_str().map(str::to_owned) else{continue};
        let Some(number)=upgrade_legacy_number(&old) else{continue};
        if existing_number(&tx, &number, id)? { continue; }
        data["number"]=json!(&number);
        let updated_search=search.replace(&old,&number);
        tx.execute("UPDATE inquiries SET data=?,search=? WHERE id=?",params![data.to_string(),updated_search,id]).map_err(err)?;
    }
    tx.commit().map_err(err)
}
fn upgrade_legacy_number(number:&str)->Option<String>{
    let prefix_len=number.bytes().take_while(u8::is_ascii_uppercase).count();
    if !(1..=12).contains(&prefix_len)||number.len()!=prefix_len+6{return None;}
    let prefix=&number[..prefix_len];let digits=&number[prefix_len..];
    if !digits.bytes().all(|c|c.is_ascii_digit()){return None;}
    Some(format!("{prefix}{:08}",digits.parse::<u32>().ok()?))
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn hash(v: &str) -> String {
    format!("{:x}", Sha256::digest(v.as_bytes()))
}
fn password(v: &str) -> Result<String> {
    if v.is_empty() {
        return Err("请输入密码".into());
    }
    Argon2::default()
        .hash_password(v.as_bytes(), &SaltString::generate(&mut OsRng))
        .map(|v| v.to_string())
        .map_err(err)
}
fn normalized_username(v: &str) -> Result<&str> {
    let v = v.trim();
    if v.is_empty() || v.chars().count() > 80 || v.chars().any(char::is_control) {
        return Err("请输入有效的用户名（可包含空格，最多 80 个字符）".into());
    }
    Ok(v)
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: i64,
    pub username: String,
    pub is_admin: bool,
    pub is_supervisor: bool,
    pub active: bool,
}
fn user_row(r: &rusqlite::Row) -> rusqlite::Result<User> {
    Ok(User {
        id: r.get(0)?,
        username: r.get(1)?,
        is_admin: r.get(2)?,
        is_supervisor: r.get(3)?,
        active: r.get(4)?,
    })
}
pub fn needs_setup() -> Result<bool> {
    open()?
        .query_row("SELECT COUNT(*)=0 FROM quote_users", [], |r| r.get(0))
        .map_err(err)
}
pub fn actor(token: &str) -> Result<User> {
    open()?.query_row("SELECT u.id,u.username,u.is_admin,u.role='supervisor',u.active FROM quote_users u JOIN quote_sessions s ON s.user=u.id WHERE s.token=? AND s.expires>? AND u.active=1",params![hash(token),now()],user_row)
        .optional().map_err(err)?.ok_or_else(|| "登录已过期，请重新登录".into())
}
fn insert_user(c: &Connection, username: &str, pw: &str, is_admin: bool) -> Result<()> {
    c.execute(
        "INSERT INTO quote_users(username,name,role,password,is_admin) VALUES(?1,?1,'staff',?2,?3)",
        params![username, pw, is_admin],
    )
    .map_err(|e| match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::ConstraintViolation) => "用户名已存在".into(),
        _ => err(e),
    })?;
    Ok(())
}
pub fn setup(username: &str, pass: &str, persistent: bool) -> Result<(String, User)> {
    let username = normalized_username(username)?;
    let pw = password(pass)?;
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    if !tx
        .query_row("SELECT COUNT(*)=0 FROM quote_users", [], |r| {
            r.get::<_, bool>(0)
        })
        .map_err(err)?
    {
        return Err("管理员账号已创建，请登录".into());
    }
    insert_user(&tx, username, &pw, true)?;
    tx.commit().map_err(err)?;
    login(username, pass, persistent)
}
pub fn login(username: &str, pass: &str, persistent: bool) -> Result<(String, User)> {
    let username = username.trim();
    let c = open()?;
    let rec:Option<(i64,String,i64,i64)>=c.query_row("SELECT id,password,failures,locked_until FROM quote_users WHERE username=? AND active=1",[username],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional().map_err(err)?;
    let Some((id, pw, failures, locked)) = rec else {
        return Err("账号或密码不正确".into());
    };
    if locked > now() {
        return Err("尝试次数过多，请 5 分钟后重试".into());
    }
    if PasswordHash::new(&pw).ok().is_none_or(|p| {
        Argon2::default()
            .verify_password(pass.as_bytes(), &p)
            .is_err()
    }) {
        let f = if locked > 0 { 1 } else { failures + 1 };
        c.execute(
            "UPDATE quote_users SET failures=?,locked_until=? WHERE id=?",
            params![f, if f >= 5 { now() + 300 } else { 0 }, id],
        )
        .map_err(err)?;
        return Err("账号或密码不正确".into());
    }
    c.execute(
        "UPDATE quote_users SET failures=0,locked_until=0 WHERE id=?",
        [id],
    )
    .map_err(err)?;
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let token = bytes.iter().map(|v| format!("{v:02x}")).collect::<String>();
    let ttl = if persistent { 30 * 86400 } else { 12 * 3600 };
    c.execute(
        "INSERT INTO quote_sessions VALUES(?,?,?)",
        params![hash(&token), id, now() + ttl],
    )
    .map_err(err)?;
    c.execute("DELETE FROM quote_sessions WHERE expires<?", [now()])
        .map_err(err)?;
    let u = actor(&token)?;
    Ok((token, u))
}
pub fn logout(token: &str) -> Result<()> {
    open()?
        .execute("DELETE FROM quote_sessions WHERE token=?", [hash(token)])
        .map_err(err)?;
    Ok(())
}
fn supervisor(u: &User) -> Result<()> {
    if !u.is_supervisor {
        return Err("需要主管权限".into());
    }
    Ok(())
}
fn administrator(c: &Connection, u: &User) -> Result<()> {
    let permitted: bool = c
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM quote_users WHERE id=? AND active=1 AND is_admin=1)",
            [u.id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !permitted {
        return Err("需要管理员权限".into());
    }
    Ok(())
}
pub fn users(u: &User) -> Result<Vec<User>> {
    let c = open()?;
    administrator(&c, u)?;
    c.prepare("SELECT id,username,is_admin,role='supervisor',active FROM quote_users ORDER BY username COLLATE NOCASE")
        .map_err(err)?
        .query_map([], user_row)
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)
}
pub fn create_user(u: &User, username: &str, pass: &str) -> Result<()> {
    let username = normalized_username(username)?;
    let mut c = open()?;
    administrator(&c, u)?;
    let pw = password(pass)?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    administrator(&tx, u)?;
    insert_user(&tx, username, &pw, false)?;
    tx.commit().map_err(err)
}
pub fn set_admin(u: &User, username: &str, grant: bool) -> Result<()> {
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    administrator(&tx, u)?;
    let id: i64 = tx
        .query_row(
            "SELECT id FROM quote_users WHERE username=? AND active=1",
            [username.trim()],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?
        .ok_or("请选择有效的用户")?;
    if id == u.id && !grant {
        return Err("不能撤销自己的管理员权限".into());
    }
    tx.execute(
        "UPDATE quote_users SET is_admin=? WHERE id=?",
        params![grant, id],
    )
    .map_err(err)?;
    tx.commit().map_err(err)
}
pub fn set_supervisor(u: &User, username: Option<&str>) -> Result<()> {
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    administrator(&tx, u)?;
    let id = username
        .map(|name| {
            tx.query_row(
                "SELECT id FROM quote_users WHERE username=? AND active=1",
                [name.trim()],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .map_err(err)?
            .ok_or_else(|| "请选择有效的用户".to_string())
        })
        .transpose()?;
    tx.execute(
        "UPDATE quote_users SET role='staff' WHERE role='supervisor' AND id IS NOT ?",
        [id],
    )
    .map_err(err)?;
    if let Some(id) = id {
        tx.execute("UPDATE quote_users SET role='supervisor' WHERE id=?", [id])
            .map_err(err)?;
    }
    tx.commit().map_err(err)
}
pub fn change_user(
    u: &User,
    id: i64,
    active: Option<bool>,
    new_pass: Option<&str>,
    old_pass: Option<&str>,
) -> Result<()> {
    if id == u.id && active.is_some() {
        return Err("不能停用当前账号".into());
    }
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    if id != u.id {
        administrator(&tx, u)?;
    }
    if let Some(pass) = new_pass {
        if id == u.id {
            let pw: String = tx
                .query_row("SELECT password FROM quote_users WHERE id=?", [id], |r| {
                    r.get(0)
                })
                .map_err(err)?;
            if PasswordHash::new(&pw).ok().is_none_or(|p| {
                Argon2::default()
                    .verify_password(old_pass.unwrap_or("").as_bytes(), &p)
                    .is_err()
            }) {
                return Err("当前密码不正确".into());
            }
        }
        tx.execute(
            "UPDATE quote_users SET password=?,failures=0,locked_until=0 WHERE id=?",
            params![password(pass)?, id],
        )
        .map_err(err)?;
        tx.execute("DELETE FROM quote_sessions WHERE user=?", [id])
            .map_err(err)?;
    }
    if let Some(active) = active {
        if !active {
            tx.execute("UPDATE quote_users SET role='staff' WHERE id=?", [id])
                .map_err(err)?;
            tx.execute("DELETE FROM quote_sessions WHERE user=?", [id])
                .map_err(err)?;
        }
        tx.execute(
            "UPDATE quote_users SET active=? WHERE id=?",
            params![active, id],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)
}
#[derive(Default, Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Block {
    pub html: String,
    pub text: String,
}
#[derive(Default, Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Rate {
    pub supplier: String,
    pub origin: String,
    pub airline: String,
    pub destination: String,
    pub band: String,
    pub price: String,
    pub sell_price: String,
    pub currency: String,
    pub unit: String,
    pub valid_until: String,
    pub note: String,
    pub confirmed: bool,
    pub kind: String,
}
#[derive(Default, Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Inquiry {
    pub id: i64,
    pub revision: i64,
    pub edit_sequence: i64,
    pub draft_pending: bool,
    pub number: String,
    pub auto_title: bool,
    pub stage_manual: Option<bool>,
    pub workflow: Value,
    pub owner: i64,
    pub owner_name: String,
    pub title: String,
    pub customer: String,
    pub source: String,
    pub contact: String,
    pub received: String,
    pub route: String,
    pub cargo: String,
    pub stage: String,
    pub note: String,
    pub sections: BTreeMap<String, Block>,
    pub rates: Vec<Rate>,
    pub approved: bool,
    pub updated: i64,
}
pub const SECTIONS: [&str; 7] = [
    "original",
    "goods",
    "businessAsk",
    "truckAsk",
    "business",
    "truck",
    "reply",
];
fn block_has_content(block: &Block) -> bool {
    !block.text.trim().is_empty() || block.html.contains("<img ")
}
fn extra_replies(d: &Inquiry) -> &[Value] {
    d.workflow["replies"].as_array().map(Vec::as_slice).unwrap_or_default()
}
fn json_block_has_content(block: &Value) -> bool {
    block["text"].as_str().is_some_and(|s| !s.trim().is_empty())
        || block["html"].as_str().is_some_and(|s| s.contains("<img "))
}
fn update_reply_times(d: &mut Inquiry, previous: Option<&Inquiry>, at: i64) {
    let old_first = previous.and_then(|p| p.sections.get("reply"));
    let first_exists = d.sections.get("reply").is_some_and(block_has_content)
        || d.workflow["replyTemplate"].is_string()
        || old_first.is_some_and(block_has_content);
    let mut changed = false;
    if first_exists {
        let current = &d.sections["reply"];
        let same = old_first.is_some_and(|b| b.html == current.html && b.text.trim() == current.text.trim());
        let old_time = previous.and_then(|p| p.workflow["replySavedAt"].as_i64().or_else(|| p.workflow["order"]["reply"].as_i64()));
        changed = !same || !old_first.is_some_and(block_has_content)
            && previous.is_none_or(|p| !p.workflow["replyTemplate"].is_string());
        if !d.workflow.is_object() { d.workflow = json!({}); }
        d.workflow["replySavedAt"] = json!(if changed { at } else { old_time.unwrap_or(0) });
    }
    if let Some(replies) = d.workflow.get_mut("replies").and_then(Value::as_array_mut) {
        let old_replies = previous.map(extra_replies).unwrap_or_default();
        for row in replies {
            let old = old_replies.iter().find(|p| p["id"] == row["id"]);
            let same = old.is_some_and(|p| p["block"]["html"] == row["block"]["html"]
                && p["block"]["text"].as_str().map(str::trim) == row["block"]["text"].as_str().map(str::trim));
            let time = if same { old.and_then(|p| p["savedAt"].as_i64()).unwrap_or(0) }
                else { changed = true; at };
            row["savedAt"] = json!(time);
        }
    }
    if changed {
        if !d.workflow["order"].is_object() { d.workflow["order"] = json!({}); }
        d.workflow["order"]["reply"] = json!(at);
    }
}
fn uses_manual_stage(d: &Inquiry) -> bool {
    // Older records do not have stageManual. Preserve explicit business outcomes.
    d.stage_manual.unwrap_or_else(|| matches!(d.stage.as_str(), "已报价" | "已成交" | "未成交" | "已归档"))
}
fn inferred_stage(d: &Inquiry) -> &'static str {
    let filled = |key: &str| d.sections.get(key).is_some_and(block_has_content);
    let asked = |key: &str| filled(key) || d.workflow["rounds"][key].as_array().is_some_and(|blocks| {
        blocks.iter().any(|block| {
            block["text"].as_str().is_some_and(|text| !text.trim().is_empty())
                || block["html"].as_str().is_some_and(|html| html.contains("<img "))
        })
    });
    let quoted = d.rates.iter().any(|rate| {
        rate.kind != "truck" && [
            &rate.supplier, &rate.origin, &rate.airline, &rate.destination,
            &rate.band, &rate.price, &rate.sell_price, &rate.currency,
            &rate.unit, &rate.valid_until, &rate.note,
        ].iter().any(|value| !value.trim().is_empty())
    });
    if filled("reply") || extra_replies(d).iter().any(|row| json_block_has_content(&row["block"])) { "待回复" }
    else if filled("truck") { "待报价" }
    else if filled("business") || quoted { "待卡车回复" }
    else if filled("goods") || asked("businessAsk") || asked("truckAsk") { "待商务回复" }
    else { "待整理" }
}
fn validate(d: &Inquiry) -> Result<()> {
    if d.title.chars().count() > 200 || d.number.chars().count() > 40 {
        return Err("询盘标题或编号过长".into());
    }
    let received = &d.received;
    let bytes = received.as_bytes();
    if bytes.len() < 16
        || bytes.len() > 25
        || !received.is_ascii()
        || !bytes
            .iter()
            .all(|b| b.is_ascii_digit() || b"-:T. ".contains(b))
        || bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || bytes.get(10) != Some(&b'T')
        || bytes.get(13) != Some(&b':')
    {
        return Err("请填写有效的收到时间".into());
    }
    let month = received[5..7].parse::<u8>().unwrap_or(0);
    let day = received[8..10].parse::<u8>().unwrap_or(0);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err("收到日期不正确".into());
    }
    if d.sections.keys().any(|k| !SECTIONS.contains(&k.as_str()))
        || d.sections
            .values()
            .any(|b| b.html.len() > 12_000_000 || b.text.len() > 500_000)
        || d.rates.len() > 150
        || serde_json::to_vec(d).map_err(err)?.len() > 24_000_000
    {
        return Err("询盘内容过大或包含未知模块".into());
    }
    if let Some(pre) = d.workflow.get("preRates") {
        let rows = pre.as_array().ok_or("供应商预报价格式无效")?;
        if rows.len() > 150 || rows.iter().any(|row| !row.is_object()) {
            return Err("供应商预报价格式无效或超过 150 条".into());
        }
    }
    if let Some(replies) = d.workflow.get("replies") {
        let rows = replies.as_array().ok_or("客户报价回复格式无效")?;
        let mut ids = std::collections::HashSet::new();
        if rows.len() > 99 || rows.iter().any(|row| {
            row["id"].as_str().is_none_or(|id| id.is_empty() || id.len() > 64 || id == "first" || !ids.insert(id))
                || row["template"].as_str().is_none_or(|s| s.len() > 100)
                || row["block"]["text"].as_str().is_none_or(|s| s.len() > 500_000)
                || row["block"]["html"].as_str().is_none_or(|s| s.len() > 12_000_000)
        }) {
            return Err("客户报价回复格式无效或超过保存上限".into());
        }
    }
    for v in [
        &d.customer,
        &d.source,
        &d.contact,
        &d.route,
        &d.cargo,
        &d.stage,
        &d.note,
    ] {
        if v.len() > 30_000 {
            return Err("字段内容过长".into());
        }
    }
    Ok(())
}
fn access(u: &User, owner: i64) -> Result<()> {
    if !u.is_supervisor && u.id != owner {
        return Err("无权访问这票询盘".into());
    }
    Ok(())
}
fn get_from(c: &Connection, u: &User, id: i64) -> Result<Inquiry> {
    let (owner, rev, data, updated): (i64, i64, String, i64) = c
        .query_row(
            "SELECT owner,revision,data,updated FROM inquiries WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| "询盘不存在或已移除".to_string())?;
    access(u, owner)?;
    let mut d: Inquiry = serde_json::from_str(&data).map_err(err)?;
    d.stage_manual = Some(uses_manual_stage(&d));
    d.id = id;
    if d.number.is_empty() {
        d.number = format!("CMZY{id:08}");
    }
    d.owner = owner;
    d.revision = rev;
    d.updated = updated;
    d.owner_name = c
        .query_row(
            "SELECT username FROM quote_users WHERE id=?",
            [owner],
            |r| r.get(0),
        )
        .map_err(err)?;
    let decision:Option<String>=c.query_row("SELECT decision FROM quote_reviews WHERE inquiry=? AND revision=? ORDER BY id DESC LIMIT 1",params![id,rev],|r|r.get(0)).optional().map_err(err)?;
    let snapshot: Option<i64> = c
        .query_row(
            "SELECT COALESCE(json_extract(data,'$.editSequence'),0) FROM quote_versions WHERE inquiry=? AND revision=?",
            params![id, rev],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    d.draft_pending = snapshot != Some(d.edit_sequence);
    d.approved = decision.as_deref() == Some("approved") && !d.draft_pending;
    Ok(d)
}
pub fn get(u: &User, id: i64) -> Result<Inquiry> {
    get_from(&open()?, u, id)
}
pub fn float_payload(u:&User,id:i64,section:&str,label:&str,opening:bool)->Result<Value> {
    let c=open()?;
    let (owner,raw,number,title):(i64,Option<String>,String,String)=c.query_row(
        "SELECT owner,json_extract(data,?),coalesce(json_extract(data,'$.number'),''),coalesce(json_extract(data,'$.title'),'') FROM inquiries WHERE id=?",
        params![format!("$.sections.{section}"),id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(|_|"询盘不存在或已移除")?;
    access(u,owner)?;
    let block:Block=raw.and_then(|s|serde_json::from_str(&s).ok()).unwrap_or_default();
    let rows=c.prepare("SELECT key,value FROM quote_preferences WHERE user=? AND key IN (?,'desktop-typography','styles')").map_err(err)?
        .query_map(params![u.id,format!("zoom-{label}")],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).map_err(err)?
        .collect::<rusqlite::Result<BTreeMap<_,_>>>().map_err(err)?;
    let pref=|key:&str|rows.get(key).and_then(|s|serde_json::from_str::<Value>(s).ok()).unwrap_or(Value::Null);
    let seconds=c.query_row("SELECT value FROM quote_workspace_settings WHERE key='autosave-seconds'",[],|r|r.get::<_,String>(0)).optional().map_err(err)?.and_then(|v|v.parse::<i64>().ok()).unwrap_or(3);
    let styles=pref("styles");
    let style=&styles[section];
    Ok(json!({"inquiry":{"id":id,"number":number,"title":title,"sections":{(section):block}},"section":section,"opening":opening,"zoom":pref(&format!("zoom-{label}")).as_f64().unwrap_or(1.),"supportsCompact":true,"supportsOpacity":true,
        "autosaveSeconds":seconds,"typography":pref("desktop-typography")[section],"legacyStyle":{"font":style["font"],"size":style["size"],"spacing":style["spacing"]}}))
}
pub fn list(u: &User, term: &str, status: &str) -> Result<Vec<Inquiry>> {
    let c = open()?;
    let ids:Vec<i64>=c.prepare("SELECT id FROM inquiries WHERE (? OR owner=?) AND (?='' OR instr(lower(search),lower(?))>0) ORDER BY received DESC,id DESC").map_err(err)?.query_map(params![u.is_supervisor,u.id,term,term],|r|r.get(0)).map_err(err)?.collect::<rusqlite::Result<_>>().map_err(err)?;
    let mut out = Vec::new();
    for id in ids {
        let d = get_from(&c, u, id)?;
        if status == "approved" && !d.approved || status == "pending" && d.approved {
            continue;
        }
        out.push(d)
    }
    Ok(out)
}
pub fn ledger(u: &User, term: &str, status: &str) -> Result<Vec<Inquiry>> {
    let mut rows = list(u, term, status)?;
    for row in &mut rows {
        for block in row.sections.values_mut() {
            block.html = if block.html.contains("<img ") {
                "<img ".into()
            } else {
                String::new()
            };
        }
        if let Some(rounds) = row.workflow["rounds"].as_object_mut() {
            for blocks in rounds.values_mut().filter_map(Value::as_array_mut) {
                for block in blocks {
                    if let Some(html) = block["html"].as_str() {
                        block["html"] = json!(if html.contains("<img ") { "<img " } else { "" });
                    }
                }
            }
        }
        if let Some(replies) = row.workflow.get_mut("replies").and_then(Value::as_array_mut) {
            for reply in replies {
                let image = reply["block"]["html"].as_str().is_some_and(|html| html.contains("<img "));
                reply["block"]["html"] = json!(if image { "<img " } else { "" });
            }
        }
    }
    Ok(rows)
}
pub fn autosave_seconds(seconds: Option<i64>) -> Result<i64> {
    let c = open()?;
    if let Some(value) = seconds {
        if !(1..=600).contains(&value) {
            return Err("请输入 1–600 秒".into());
        }
        c.execute("INSERT INTO quote_workspace_settings VALUES('autosave-seconds',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[value.to_string()]).map_err(err)?;
    }
    let value: Option<String> = c
        .query_row(
            "SELECT value FROM quote_workspace_settings WHERE key='autosave-seconds'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    Ok(value.and_then(|v| v.parse().ok()).unwrap_or(3))
}
pub fn company_template(user: &User, value: Option<&Value>) -> Result<Value> {
    let c = open()?;
    if let Some(value) = value {
        administrator(&c, user)?;
        let raw = value.to_string();
        if raw.len() > 64000 {
            return Err("公司默认模板过大".into());
        }
        c.execute("INSERT INTO quote_workspace_settings VALUES('company-template',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[raw]).map_err(err)?;
    }
    let value: Option<String> = c
        .query_row(
            "SELECT value FROM quote_workspace_settings WHERE key='company-template'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    Ok(value
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or(Value::Null))
}
pub fn number_settings(prefix: Option<&str>, next: Option<i64>) -> Result<Value> {
    let c = open()?;
    if let (Some(prefix), Some(next)) = (prefix, next) {
        if prefix.is_empty()
            || prefix.len() > 12
            || !prefix.bytes().all(|b| b.is_ascii_uppercase())
            || !(1..=99999999).contains(&next)
        {
            return Err("编号前缀须为 1–12 个大写英文字母，起始号须为 1–99999999".into());
        }
        c.execute(
            "UPDATE quote_number_settings SET prefix=?,next=? WHERE id=1",
            params![prefix, next],
        )
        .map_err(err)?;
    }
    c.query_row(
        "SELECT prefix,next FROM quote_number_settings WHERE id=1",
        [],
        |r| Ok(json!({"prefix":r.get::<_,String>(0)?,"next":r.get::<_,i64>(1)?})),
    )
    .map_err(err)
}
fn existing_number(c: &Connection, n: &str, id: i64) -> Result<bool> {
    c.query_row("SELECT EXISTS(SELECT 1 FROM inquiries WHERE id<>? AND upper(COALESCE(NULLIF(json_extract(data,'$.number'),''),printf('CMZY%08d',id)))=upper(?))",params![id,n],|r|r.get(0)).map_err(err)
}
fn next_number(c: &Connection) -> Result<String> {
    let (prefix, mut next): (String, i64) = c
        .query_row(
            "SELECT prefix,next FROM quote_number_settings WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    while next <= 99999999 {
        let n = format!("{prefix}{next:08}");
        next += 1;
        if !existing_number(c, &n, 0)? {
            c.execute("UPDATE quote_number_settings SET next=? WHERE id=1", [next])
                .map_err(err)?;
            return Ok(n);
        }
    }
    Err("询盘编号已用完，请在系统管理中更换前缀".into())
}
pub fn reserve_number() -> Result<String> {
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let n = next_number(&tx)?;
    tx.commit().map_err(err)?;
    Ok(n)
}
pub fn recovery(u: &User, id: i64, value: Option<&Value>) -> Result<Value> {
    let dir = home()?.join("quote-recovery");
    let path = dir.join(format!("{}-{id}.json", u.id));
    match value {
        Some(Value::Null) => {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(err(e)),
            };
            Ok(Value::Null)
        }
        Some(value) => {
            use std::io::Write;
            std::fs::create_dir_all(&dir).map_err(err)?;
            let raw = serde_json::to_vec(value).map_err(err)?;
            if raw.len() > 48_000_000 {
                return Err("恢复草稿超过保存上限".into());
            }
            let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(err)?;
            tmp.write_all(&raw).map_err(err)?;
            tmp.persist(path).map_err(err)?;
            Ok(Value::Null)
        }
        None => match std::fs::read(path) {
            Ok(raw) => serde_json::from_slice(&raw).map_err(err),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
            Err(e) => Err(err(e)),
        },
    }
}
pub fn save(u: &User, d: Inquiry) -> Result<Inquiry> {
    save_mode(u, d, true)
}
pub fn save_section_draft(u: &User, id: i64, section: &str, previous: &Block, block: &Block) -> Result<Inquiry> {
    let same = |a: &Block, b: &Block| a.html == b.html && a.text == b.text;
    for _ in 0..4 {
        let mut d = get(u, id)?;
        let current = d.sections.get(section).cloned().unwrap_or_default();
        if same(&current, block) {
            return Ok(d);
        }
        if !same(&current, previous) {
            return Err("同一栏已被修改，当前窗口内容尚未保存。".into());
        }
        d.sections.insert(section.into(), block.clone());
        if !d.workflow.is_object() { d.workflow = json!({}); }
        if !d.workflow["order"].is_object() { d.workflow["order"] = json!({}); }
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
        if block_has_content(block) { d.workflow["order"][section] = json!(ms); }
        else if let Some(order)=d.workflow["order"].as_object_mut() { order.remove(section); }
        if section == "goods" {
            for key in ["businessAsk", "truckAsk"] {
                if d.sections.get(key).is_none_or(|value| !block_has_content(value) || same(value, previous) || value.text==ask_text(&previous.text,key)) {
                    let text=ask_text(&block.text,key);
                    let out=if text==block.text { block.clone() } else { Block{html:String::new(),text:text.into()} };
                    d.sections.insert(key.into(), out);
                }
            }
        }
        match save_mode(u, d, false) {
            Err(e) if e.starts_with("记录已在其他窗口") => continue,
            result => return result,
        }
    }
    Err("其他窗口正在保存，请稍后重试".into())
}
fn ask_text<'a>(text:&'a str, kind:&str)->&'a str {
    if kind=="businessAsk" {
        return text.find(" - ").filter(|index|!text[..*index].contains('\n')).map_or(text,|index|&text[index+3..]);
    }
    for (index, _) in text.to_ascii_uppercase().match_indices("KG") {
        let suffix=text[index+2..].trim_start_matches(['s','S']);
        if suffix.starts_with(|c:char|c.is_ascii_alphanumeric()||c=='_') { continue; }
        let before=text[..index].trim_end();
        let start=before.rfind(|c:char|!c.is_ascii_digit()&&c!=','&&c!='.').map_or(0,|i|i+before[i..].chars().next().unwrap().len_utf8());
        if before[start..].starts_with(|c:char|c.is_ascii_digit()){return &text[start..];}
    }
    text
}
pub fn save_mode(u: &User, mut d: Inquiry, checkpoint: bool) -> Result<Inquiry> {
    validate(&d)?;
    for key in SECTIONS {
        d.sections.entry(key.into()).or_default();
    }
    let manual_stage = uses_manual_stage(&d);
    d.stage_manual = Some(manual_stage);
    if !manual_stage { d.stage = inferred_stage(&d).into(); }
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let reply_clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
    if d.id > 0 {
        let prev = get_from(&tx, u, d.id)?;
        if prev.revision != d.revision || prev.edit_sequence != d.edit_sequence {
            return Err(
                "记录已在其他窗口修改，请先重新载入再保存。当前编辑内容仍保留在页面。".into(),
            );
        }
        update_reply_times(&mut d, Some(&prev), reply_clock);
        d.owner = prev.owner;
        d.revision += i64::from(checkpoint);
        d.edit_sequence += 1;
    } else {
        update_reply_times(&mut d, None, reply_clock);
        d.owner = u.id;
        d.revision = i64::from(checkpoint);
        d.edit_sequence = 1;
    }
    d.approved = false;
    d.updated = now();
    d.title = d.title.trim().into();
    if d.number.trim().is_empty() {
        d.number = next_number(&tx)?;
    }
    d.number = d.number.trim().into();
    if existing_number(&tx, &d.number, d.id)? {
        return Err("该询盘号已被使用，请修改后重试".into());
    }
    if d.title.is_empty() || d.auto_title {
        d.title = ["original", "goods"]
            .iter()
            .filter_map(|k| d.sections.get(*k))
            .filter_map(|b| b.text.lines().find(|l| !l.trim().is_empty()))
            .map(str::trim)
            .next()
            .or_else(|| {
                [
                    d.customer.as_str(),
                    d.route.as_str(),
                    d.cargo.as_str(),
                    d.note.as_str(),
                ]
                .into_iter()
                .map(str::trim)
                .find(|v| !v.is_empty())
            })
            .unwrap_or("未命名询盘")
            .split_whitespace().take(5).collect::<Vec<_>>().join(" ").chars()
            .take(32)
            .collect();
        d.auto_title = true;
    }
    if d.id == 0 {
        tx.execute("INSERT INTO inquiries(owner,revision,data,search,received,updated) VALUES(?,?,'{}','',?,?)",params![d.owner,d.revision,d.received,d.updated]).map_err(err)?;
        d.id = tx.last_insert_rowid();
    }
    let raw = serde_json::to_string(&d).map_err(err)?;
    let search = [
        d.title.as_str(),
        &d.number,
        &d.customer,
        &d.source,
        &d.contact,
        &d.route,
        &d.cargo,
        &d.note,
    ]
    .into_iter()
    .map(str::to_string)
    .chain(d.sections.values().map(|v| v.text.clone()))
    .chain(extra_replies(&d).iter().filter_map(|row| row["block"]["text"].as_str().map(str::to_owned)))
    .chain(
        d.workflow["rounds"]
            .as_object()
            .into_iter()
            .flat_map(|rounds| rounds.values())
            .flat_map(|blocks| blocks.as_array().into_iter().flatten())
            .filter_map(|block| block["text"].as_str().map(str::to_owned)),
    )
    .chain(d.rates.iter().map(|r| {
        format!(
            "{} {} {} {} {} {} {} {} {}",
            r.supplier,
            r.origin,
            r.airline,
            r.destination,
            r.band,
            r.price,
            r.currency,
            r.unit,
            r.note
        )
    }))
    .chain(d.workflow["preRates"].as_array().into_iter().flatten().map(|row| {
        ["supplier", "origin", "airline", "destination", "band", "price", "currency", "unit", "note"]
            .into_iter().filter_map(|field| row[field].as_str()).collect::<Vec<_>>().join(" ")
    }))
    .collect::<Vec<_>>()
    .join("\n");
    tx.execute(
        "UPDATE inquiries SET revision=?,data=?,search=?,received=?,updated=? WHERE id=?",
        params![d.revision, raw, search, d.received, d.updated, d.id],
    )
    .map_err(err)?;
    if checkpoint {
        tx.execute(
            "INSERT INTO quote_versions VALUES(?,?,?,?,?)",
            params![
                d.id,
                d.revision,
                serde_json::to_string(&d).map_err(err)?,
                u.id,
                d.updated
            ],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    get(u, d.id)
}
pub fn review(u: &User, id: i64, rev: i64, decision: &str, note: &str) -> Result<Inquiry> {
    supervisor(u)?;
    if !matches!(decision, "approved" | "returned" | "revoked") || note.len() > 10_000 {
        return Err("审核参数不正确".into());
    }
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let d = get_from(&tx, u, id)?;
    if d.revision != rev {
        return Err("报价版本已更新，请重新载入后审核".into());
    }
    if d.draft_pending {
        return Err("有尚未更新版本的草稿，请先保存并更新，再审核。".into());
    }
    tx.execute("INSERT INTO quote_reviews(inquiry,revision,decision,note,actor,created) VALUES(?,?,?,?,?,?)",params![id,rev,decision,note,u.id,now()]).map_err(err)?;
    tx.commit().map_err(err)?;
    get(u, id)
}
pub fn history(u: &User, id: i64) -> Result<Value> {
    let c = open()?;
    get_from(&c, u, id)?;
    let versions:Vec<Value>=c.prepare("SELECT v.revision,u.username,v.created FROM quote_versions v JOIN quote_users u ON v.actor=u.id WHERE inquiry=? ORDER BY revision DESC").map_err(err)?.query_map([id],|r|Ok(json!({"revision":r.get::<_,i64>(0)?,"actor":r.get::<_,String>(1)?,"created":r.get::<_,i64>(2)?}))).map_err(err)?.collect::<rusqlite::Result<_>>().map_err(err)?;
    let reviews:Vec<Value>=c.prepare("SELECT r.revision,r.decision,r.note,u.username,r.created FROM quote_reviews r JOIN quote_users u ON r.actor=u.id WHERE inquiry=? ORDER BY r.id DESC").map_err(err)?.query_map([id],|r|Ok(json!({"revision":r.get::<_,i64>(0)?,"decision":r.get::<_,String>(1)?,"note":r.get::<_,String>(2)?,"actor":r.get::<_,String>(3)?,"created":r.get::<_,i64>(4)?}))).map_err(err)?.collect::<rusqlite::Result<_>>().map_err(err)?;
    Ok(json!({"versions":versions,"reviews":reviews}))
}
pub fn version(u: &User, id: i64, rev: i64) -> Result<Inquiry> {
    let c = open()?;
    get_from(&c, u, id)?;
    let raw: String = c
        .query_row(
            "SELECT data FROM quote_versions WHERE inquiry=? AND revision=?",
            params![id, rev],
            |r| r.get(0),
        )
        .map_err(err)?;
    let mut d: Inquiry = serde_json::from_str(&raw).map_err(err)?;
    d.stage_manual = Some(uses_manual_stage(&d));
    Ok(d)
}
pub fn pref(u: &User, key: &str, value: Option<&str>) -> Result<Value> {
    if key.len() > 80 || value.is_some_and(|v| v.len() > 20_000) {
        return Err("偏好配置过大".into());
    }
    let c = open()?;
    if let Some(v) = value {
        c.execute("INSERT INTO quote_preferences VALUES(?,?,?) ON CONFLICT(user,key) DO UPDATE SET value=excluded.value",params![u.id,key,v]).map_err(err)?;
    }
    let raw: Option<String> = c
        .query_row(
            "SELECT value FROM quote_preferences WHERE user=? AND key=?",
            params![u.id, key],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    Ok(raw
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or(Value::Null))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reply_times_follow_only_the_reply_that_changes() {
        let mut legacy = Inquiry::default();
        legacy.sections.insert("reply".into(), Block { html: "<p>Old offer</p>".into(), text: "Old offer".into() });
        legacy.workflow = json!({"replyTemplate":"fob","order":{"reply":1000}});
        let mut current = legacy.clone();
        current.workflow["replies"] = json!([{"id":"extra","template":"exw","block":{"html":"<p>Revised offer</p>","text":"Revised offer"},"savedAt":1}]);
        validate_reply_test_data(&mut current);
        update_reply_times(&mut current, Some(&legacy), 2000);
        assert_eq!(current.workflow["replySavedAt"], 1000);
        assert_eq!(current.workflow["replies"][0]["savedAt"], 2000);
        let changed = current.clone();
        current.note = "Unrelated note".into();
        current.workflow["replies"][0]["template"] = json!("default");
        update_reply_times(&mut current, Some(&changed), 3000);
        assert_eq!(current.workflow["replySavedAt"], 1000);
        assert_eq!(current.workflow["replies"][0]["savedAt"], 2000);
        assert_eq!(current.workflow["order"]["reply"], 2000);
        let changed = current.clone();
        current.workflow["replies"][0]["block"]["html"] = json!("<p><strong>Revised offer</strong></p>");
        update_reply_times(&mut current, Some(&changed), 4000);
        assert_eq!(current.workflow["replySavedAt"], 1000);
        assert_eq!(current.workflow["replies"][0]["savedAt"], 4000);
        current.sections.insert("reply".into(), Block::default());
        assert_eq!(inferred_stage(&current), "待回复");
    }

    #[test]
    fn legacy_inquiry_numbers_upgrade_from_six_to_eight_digits() {
        assert_eq!(upgrade_legacy_number("CMZY000042").as_deref(),Some("CMZY00000042"));
        assert_eq!(upgrade_legacy_number("AB123456").as_deref(),Some("AB00123456"));
        assert!(upgrade_legacy_number("CMZY00000042").is_none());
        assert!(upgrade_legacy_number("CMZY12A456").is_none());
        assert!(upgrade_legacy_number("#000042").is_none());
    }

    #[test]
    fn saved_six_digit_numbers_are_upgraded_once_without_changing_inquiry_id() {
        let dir=tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h|*h.borrow_mut()=Some(dir.path().to_path_buf()));
        initialize().unwrap();
        let (_,user)=setup("Number Migration","password",false).unwrap();
        let mut old=Inquiry{number:"CMZY000042".into(),received:"2026-12-23T12:30".into(),title:"Old quote".into(),..Default::default()};
        old.owner=user.id;
        save_mode(&user,old,false).unwrap();
        initialize().unwrap();
        let migrated=list(&user,"CMZY00000042","").unwrap();
        assert_eq!(migrated.len(),1);
        assert_eq!(migrated[0].id,1);
        assert_eq!(migrated[0].number,"CMZY00000042");
    }

    fn validate_reply_test_data(d: &mut Inquiry) {
        d.received = "2026-12-23T12:30".into();
        validate(d).unwrap();
    }

    #[test]
    fn legacy_inquiry_and_history_survive_first_draft_and_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| *h.borrow_mut() = Some(dir.path().to_path_buf()));
        initialize().unwrap();
        let (_, user) = setup("Existing Owner", "previous-password", false).unwrap();
        let previous = json!({
            "id":42, "revision":8, "owner":user.id, "title":"已登记询盘",
            "received":"2026-12-20T08:30", "customer":"Existing Customer", "stage":"已成交",
            "sections":{"original":{"text":"ORIGINAL MESSAGE","html":"<p>ORIGINAL MESSAGE</p>"}}
        });
        let c = open().unwrap();
        c.execute("INSERT INTO inquiries(id,owner,revision,data,search,received,updated) VALUES(42,?,8,?,'ORIGINAL MESSAGE','2026-12-20T08:30',1)",params![user.id,previous.to_string()]).unwrap();
        c.execute(
            "INSERT INTO quote_versions VALUES(42,8,?,?,1)",
            params![previous.to_string(), user.id],
        )
        .unwrap();
        drop(c);
        initialize().unwrap();
        let mut doc = get(&user, 42).unwrap();
        assert_eq!(doc.number, "CMZY00000042");
        assert_eq!(doc.stage_manual, Some(true));
        assert!(!doc.draft_pending);
        doc.note = "新版草稿".into();
        let draft = save_mode(&user, doc, false).unwrap();
        assert_eq!(draft.revision, 8);
        assert_eq!(draft.stage, "已成交");
        assert_eq!(
            history(&user, 42).unwrap()["versions"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            version(&user, 42, 8).unwrap().sections["original"].text,
            "ORIGINAL MESSAGE"
        );
        let published = save_mode(&user, draft, true).unwrap();
        assert_eq!(published.revision, 9);
        assert_eq!(published.customer, "Existing Customer");
        assert_eq!(history(&user, 42).unwrap()["versions"][0]["revision"], 9);
        assert_eq!(version(&user, 42, 8).unwrap().note, "");
    }
    #[test]
    fn drafts_keep_partial_content_and_only_explicit_saves_create_versions() {
        let dir = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| *h.borrow_mut() = Some(dir.path().to_path_buf()));
        initialize().unwrap();
        let (_, u) = setup("Draft Owner", "password", false).unwrap();
        let number = reserve_number().unwrap();
        assert_eq!(number, "CMZY00000001");
        let mut d = Inquiry {
            number,
            received: "2026-12-21T15:20".into(),
            ..Default::default()
        };
        let image = r#"<p><img src="data:image/png;base64,aGVsbG8="></p>"#;
        d.sections.insert(
            "original".into(),
            Block {
                html: image.into(),
                text: String::new(),
            },
        );
        let first = save_mode(&u, d, false).unwrap();
        assert_eq!(first.revision, 0);
        assert!(first.draft_pending);
        assert_eq!(first.sections["original"].html, image);
        assert_eq!(history(&u, first.id).unwrap()["versions"], json!([]));
        let mut changed = first.clone();
        changed.sections.insert(
            "goods".into(),
            Block {
                html: "<p>EXW Shanghai</p>".into(),
                text: "EXW Shanghai\n250 kg".into(),
            },
        );
        changed.number = "CMZY00900123".into();
        changed.workflow = json!({"preRates":[{"supplier":"Estimate Supplier", "price":"16.50"}]});
        let second = save_mode(&u, changed, false).unwrap();
        assert_eq!(second.title, "EXW Shanghai");
        assert_eq!(second.stage, "待商务回复");
        assert!(second.rates.is_empty());
        assert_eq!(list(&u, "Estimate Supplier", "").unwrap().len(), 1);
        assert_eq!(second.revision, 0);
        assert!(save_mode(&u, first, false).is_err());
        let checkpoint = save_mode(&u, second, true).unwrap();
        assert_eq!(checkpoint.revision, 1);
        assert!(!checkpoint.draft_pending);
        let mut edited = checkpoint.clone();
        edited.note = "另有附加费".into();
        let latest = save_mode(&u, edited, false).unwrap();
        assert_eq!(latest.revision, 1);
        assert!(latest.draft_pending);
        assert_eq!(
            history(&u, latest.id).unwrap()["versions"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(version(&u, latest.id, 1).unwrap().note.is_empty());
        assert_eq!(version(&u, latest.id, 1).unwrap().workflow["preRates"][0]["price"], "16.50");
        assert_eq!(list(&u, "CMZY00900123", "").unwrap().len(), 1);
        recovery(&u, latest.id, Some(&json!({"inquiry":latest}))).unwrap();
        assert_eq!(
            recovery(&u, latest.id, None).unwrap()["inquiry"]["note"],
            "另有附加费"
        );
    }
    #[test]
    fn floating_edits_write_to_the_inquiry_without_a_version_or_recovery_file() {
        let dir = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| *h.borrow_mut() = Some(dir.path().to_path_buf()));
        initialize().unwrap();
        let (_, u) = setup("Float Owner", "password", false).unwrap();
        let initial = save(&u, Inquiry {
            title: "Test inquiry".into(), received: "2026-12-21T15:20".into(), ..Default::default()
        }).unwrap();
        let block = |text: &str| Block {html: format!("<p>{text}</p>"), text: text.into()};
        let empty = Block::default();
        let mut main = initial.clone();
        main.customer = "Changed in main".into();
        let main = save_mode(&u, main, false).unwrap();
        let goods = save_section_draft(&u, main.id, "goods", &empty, &block("FOB Qingdao")).unwrap();
        let business = save_section_draft(&u, main.id, "business", &empty, &block("Business quote")).unwrap();
        let truck = save_section_draft(&u, main.id, "truck", &empty, &block("Truck quote")).unwrap();
        assert_eq!(goods.stage, "待商务回复");
        assert_eq!(business.stage, "待卡车回复");
        assert_eq!(truck.stage, "待报价");
        assert_eq!(goods.sections["businessAsk"].text, "FOB Qingdao");
        assert_eq!(business.sections["goods"].text, "FOB Qingdao");
        assert_eq!(truck.sections["business"].text, "Business quote");
        assert_eq!(truck.sections["truck"].text, "Truck quote");
        assert_eq!(truck.customer, "Changed in main");
        assert_eq!(truck.revision, initial.revision);
        let replay = save_section_draft(&u, main.id, "truck", &empty, &block("Truck quote")).unwrap();
        assert_eq!(replay.edit_sequence, truck.edit_sequence);
        assert!(save_section_draft(&u, main.id, "truck", &empty, &block("Stale truck quote")).is_err());
        assert_eq!(get(&u, main.id).unwrap().sections["truck"].text, "Truck quote");
        let second = save(&u, Inquiry { title:"Second inquiry".into(), received:"2026-12-21T15:30".into(), ..Default::default() }).unwrap();
        save_section_draft(&u, second.id, "business", &empty, &block("Second business")).unwrap();
        for (id, expected) in [(second.id,"Second business"),(main.id,"Business quote"),(second.id,"Second business")] {
            let note=float_payload(&u,id,"business","quote-business",true).unwrap();
            assert_eq!(note["inquiry"]["id"],id);
            assert_eq!(note["inquiry"]["sections"]["business"]["text"],expected);
            assert!(!note["inquiry"]["number"].as_str().unwrap().is_empty());
            assert!(!note["inquiry"]["title"].as_str().unwrap().is_empty());
        }
        assert_eq!(history(&u, main.id).unwrap()["versions"].as_array().unwrap().len(), 1);
        assert!(!dir.path().join("quote-recovery").exists());
    }
    #[test]
    fn accounts_revisions_permissions_and_literal_search() {
        let dir = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| *h.borrow_mut() = Some(dir.path().to_path_buf()));
        initialize().unwrap();
        assert!(needs_setup().unwrap());
        let (t, admin) = setup("Desk Admin", "1234", false).unwrap();
        assert!(admin.is_admin && !admin.is_supervisor);
        assert!(setup("second", "pass", false).is_err());
        assert!(actor(&t).is_ok());
        assert!(login("Desk Admin", "bad", false).is_err());
        create_user(&admin, "Staff One", "x").unwrap();
        assert_eq!(
            create_user(&admin, " staff one ", "pw").unwrap_err(),
            "用户名已存在"
        );
        create_user(&admin, "Staff Two", "password").unwrap();
        let (_, staff) = login("staff one", "x", false).unwrap();
        let (other_token, other) = login("Staff Two", "password", false).unwrap();
        let d = save(
            &staff,
            Inquiry {
                title: "青岛 DEL".into(),
                received: "2026-12-05T10:00".into(),
                sections: BTreeMap::from([(
                    "business".into(),
                    Block {
                        html: "<p>朗越 SQ +100 19.5</p>".into(),
                        text: "朗越 SQ +100 19.5".into(),
                    },
                )]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(list(&staff, "+100", "").unwrap().len(), 1);
        assert_eq!(list(&staff, "%", "").unwrap().len(), 0);
        assert!(get(&other, d.id).is_err());
        assert_eq!(list(&other, "", "").unwrap().len(), 0);
        assert!(review(&staff, d.id, 1, "approved", "").is_err());
        assert!(review(&admin, d.id, 1, "approved", "").is_err());
        assert!(get(&admin, d.id).is_err());
        assert!(users(&other).is_err());
        assert!(set_admin(&other, "Staff One", true).is_err());
        assert!(set_supervisor(&other, Some("Staff Two")).is_err());
        set_supervisor(&admin, Some("staff two")).unwrap();
        let supervisor = actor(&other_token).unwrap();
        assert!(supervisor.is_supervisor && !supervisor.is_admin);
        assert!(users(&supervisor).is_err());
        let approved = review(&supervisor, d.id, 1, "approved", "已检查").unwrap();
        assert!(approved.approved);
        let mut edited = approved.clone();
        edited.note = "新价格".into();
        let latest = save(&staff, edited).unwrap();
        assert!(!latest.approved);
        assert_eq!(latest.revision, 2);
        assert!(save(&staff, approved).is_err());
        assert!(review(&supervisor, d.id, 1, "approved", "").is_err());
        assert_eq!(version(&supervisor, d.id, 1).unwrap().revision, 1);
        assert_eq!(
            history(&supervisor, d.id).unwrap()["reviews"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        set_admin(&admin, "Staff Two", true).unwrap();
        assert!(actor(&other_token).unwrap().is_admin);
        set_supervisor(&admin, Some("Staff One")).unwrap();
        assert!(!actor(&other_token).unwrap().is_supervisor);
        assert!(set_admin(&admin, "Desk Admin", false).is_err());
        set_admin(&admin, "Staff Two", false).unwrap();
        assert!(users(&supervisor).is_err());
        change_user(&admin, other.id, Some(false), None, None).unwrap();
        assert!(login("Staff Two", "password", false).is_err());
        logout(&t).unwrap();
        assert!(actor(&t).is_err());
        crate::TEST_HOME.with(|h| *h.borrow_mut() = None);
    }
}
