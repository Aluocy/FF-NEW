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
    tx.commit().map_err(err)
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
    open()?.query_row("SELECT u.id,u.username,u.is_admin,u.role='supervisor',u.active FROM quote_users u JOIN quote_sessions s ON s.user=u.id WHERE s.token=? AND s.expires>? AND u.active=1",params![hash(token),now()],user_row).map_err(|_|"登录已过期，请重新登录".into())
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
fn validate(d: &Inquiry) -> Result<()> {
    if d.title.trim().is_empty() || d.title.len() > 400 {
        return Err("请填写不超过 200 字的询盘标题".into());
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
            .any(|b| b.html.len() > 500_000 || b.text.len() > 500_000)
        || d.rates.len() > 150
        || serde_json::to_vec(d).map_err(err)?.len() > 3_000_000
    {
        return Err("询盘内容过大或包含未知模块".into());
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
    d.id = id;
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
    d.approved = decision.as_deref() == Some("approved");
    Ok(d)
}
pub fn get(u: &User, id: i64) -> Result<Inquiry> {
    get_from(&open()?, u, id)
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
pub fn save(u: &User, mut d: Inquiry) -> Result<Inquiry> {
    validate(&d)?;
    for key in SECTIONS {
        d.sections.entry(key.into()).or_default();
    }
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    if d.id > 0 {
        let prev = get_from(&tx, u, d.id)?;
        if prev.revision != d.revision {
            return Err(
                "记录已在其他窗口修改，请先重新载入再保存。当前编辑内容仍保留在页面。".into(),
            );
        }
        d.owner = prev.owner;
        d.revision += 1;
    } else {
        d.owner = u.id;
        d.revision = 1;
    }
    d.approved = false;
    d.updated = now();
    d.title = d.title.trim().into();
    let raw = serde_json::to_string(&d).map_err(err)?;
    let search = [
        d.title.as_str(),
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
    .collect::<Vec<_>>()
    .join("\n");
    if d.id > 0 {
        tx.execute(
            "UPDATE inquiries SET revision=?,data=?,search=?,received=?,updated=? WHERE id=?",
            params![d.revision, raw, search, d.received, d.updated, d.id],
        )
        .map_err(err)?;
    } else {
        tx.execute("INSERT INTO inquiries(owner,revision,data,search,received,updated) VALUES(?,?,?,?,?,?)",params![d.owner,d.revision,raw,search,d.received,d.updated]).map_err(err)?;
        d.id = tx.last_insert_rowid();
    }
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
    serde_json::from_str(&raw).map_err(err)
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
