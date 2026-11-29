use crate::{Result, err, home, workbook};
pub mod rounds;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

fn open() -> Result<Connection> {
    let h = home()?;
    std::fs::create_dir_all(&h).map_err(err)?;
    let c = Connection::open(h.join("jobs.sqlite3")).map_err(err)?;
    c.busy_timeout(Duration::from_secs(5)).map_err(err)?;
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
        .map_err(err)?;
    Ok(c)
}
pub fn initialize() -> Result<()> {
    let mut c = open()?;
    c.execute_batch(r#"
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS jobs(id INTEGER PRIMARY KEY, name TEXT NOT NULL,sheet TEXT NOT NULL,fingerprint TEXT NOT NULL UNIQUE, snapshot TEXT NOT NULL, original TEXT NOT NULL,template TEXT NOT NULL,routes TEXT NOT NULL,status TEXT NOT NULL DEFAULT 'ready',remaining INTEGER NOT NULL DEFAULT 0,trial_total INTEGER NOT NULL DEFAULT 0,created INTEGER NOT NULL DEFAULT(unixepoch()));
CREATE TABLE IF NOT EXISTS companies(id INTEGER PRIMARY KEY,job INTEGER NOT NULL REFERENCES jobs(id), company_key TEXT NOT NULL,name TEXT NOT NULL,first_row INTEGER NOT NULL,row_count INTEGER NOT NULL,sources TEXT NOT NULL,member_ids TEXT NOT NULL,websites TEXT NOT NULL,stage INTEGER NOT NULL DEFAULT 0,status TEXT NOT NULL DEFAULT 'pending',lease INTEGER NOT NULL DEFAULT 0, revision INTEGER NOT NULL DEFAULT 0, profile TEXT,body TEXT NOT NULL DEFAULT '',subject TEXT NOT NULL DEFAULT '',note TEXT NOT NULL DEFAULT '',UNIQUE(job,company_key));
CREATE TABLE IF NOT EXISTS rows(job INTEGER NOT NULL REFERENCES jobs(id),row_no INTEGER NOT NULL,company INTEGER NOT NULL REFERENCES companies(id),PRIMARY KEY(job,row_no));
CREATE INDEX IF NOT EXISTS company_queue ON companies(job,status,first_row);
CREATE TABLE IF NOT EXISTS run_items(job INTEGER NOT NULL REFERENCES jobs(id), company INTEGER NOT NULL REFERENCES companies(id), position INTEGER NOT NULL, prepared INTEGER NOT NULL, finished INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(job,company));
CREATE INDEX IF NOT EXISTS run_head ON run_items(job,finished,position);
CREATE TABLE IF NOT EXISTS bridge(id INTEGER PRIMARY KEY CHECK(id=1),seen INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS browser_clients(version TEXT PRIMARY KEY,seen INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS lookup_health(job INTEGER NOT NULL REFERENCES jobs(id),source TEXT NOT NULL,streak INTEGER NOT NULL, PRIMARY KEY(job,source));
CREATE TABLE IF NOT EXISTS queue_settings(id INTEGER PRIMARY KEY CHECK(id=1), concurrency INTEGER NOT NULL CHECK(concurrency BETWEEN 1 AND 5));
INSERT OR IGNORE INTO queue_settings VALUES(1,1);
CREATE TABLE IF NOT EXISTS lookup_protection(id INTEGER PRIMARY KEY CHECK(id=1),enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),threshold INTEGER NOT NULL CHECK(threshold BETWEEN 1 AND 999));
INSERT OR IGNORE INTO lookup_protection VALUES(1,1,3);
CREATE TABLE IF NOT EXISTS regeneration_queue(seq INTEGER PRIMARY KEY, job INTEGER NOT NULL REFERENCES jobs(id), company INTEGER NOT NULL REFERENCES companies(id), UNIQUE(job,company));
"#).map_err(err)?;
    for (name, definition) in [
        ("trial_total", "INTEGER NOT NULL DEFAULT 0"),
        ("run_note", "TEXT NOT NULL DEFAULT ''"),
        ("column_map", "TEXT NOT NULL DEFAULT ''"),
        ("first_data_row", "INTEGER NOT NULL DEFAULT 0"),
        ("start_row", "INTEGER NOT NULL DEFAULT 0"),
        ("run_mode", "TEXT NOT NULL DEFAULT ''"),
        ("run_total", "INTEGER NOT NULL DEFAULT 0"),
        ("run_failures", "INTEGER NOT NULL DEFAULT 0"),
    ] {
        let tx = c
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('jobs') WHERE name=?)",
                [name],
                |row| row.get(0),
            )
            .map_err(err)?;
        if !exists {
            tx.execute_batch(&format!("ALTER TABLE jobs ADD COLUMN {name} {definition};"))
                .map_err(err)?;
        }
        tx.commit().map_err(err)?;
    }
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let has_order: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('run_items') WHERE name='queue_order')",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !has_order {
        tx.execute_batch(
            "ALTER TABLE run_items ADD COLUMN queue_order INTEGER NOT NULL DEFAULT 0;",
        )
        .map_err(err)?;
    }
    let has_work_order: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('companies') WHERE name='work_order')",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !has_work_order {
        tx.execute_batch("ALTER TABLE companies ADD COLUMN work_order INTEGER NOT NULL DEFAULT 0;")
            .map_err(err)?;
    }
    let has_skipped: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('companies') WHERE name='skipped')",
            [],
            |row| row.get(0),
        )
        .map_err(err)?;
    if !has_skipped {
        tx.execute_batch("ALTER TABLE companies ADD COLUMN skipped INTEGER NOT NULL DEFAULT 0;")
            .map_err(err)?;
    }
    rounds::initialize(&tx)?;
    tx.commit().map_err(err)?;
    Ok(())
}
#[derive(Serialize)]
pub struct LookupProtection {
    pub enabled: bool,
    pub threshold: u32,
}
fn read_lookup_protection(c: &Connection) -> Result<LookupProtection> {
    c.query_row(
        "SELECT enabled,threshold FROM lookup_protection WHERE id=1",
        [],
        |r| {
            Ok(LookupProtection {
                enabled: r.get(0)?,
                threshold: r.get(1)?,
            })
        },
    )
    .map_err(err)
}
pub fn lookup_protection() -> Result<LookupProtection> {
    read_lookup_protection(&open()?)
}
pub fn set_lookup_protection(enabled: bool, threshold: u32) -> Result<()> {
    if !(1..=999).contains(&threshold) {
        return Err("连续异常家数须为 1 至 999 的整数。".into());
    }
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let changed = tx.execute(
        "UPDATE lookup_protection SET enabled=?1,threshold=?2 WHERE id=1 AND (enabled<>?1 OR threshold<>?2)",
        params![enabled, threshold],
    ).map_err(err)?;
    if changed > 0 {
        tx.execute("DELETE FROM lookup_health", []).map_err(err)?;
    }
    tx.commit().map_err(err)
}

pub const MAX_CONCURRENCY: usize = 5;
pub fn concurrency() -> Result<usize> {
    open()?
        .query_row(
            "SELECT concurrency FROM queue_settings WHERE id=1",
            [],
            |r| r.get(0),
        )
        .map_err(err)
}
pub fn set_concurrency(value: usize) -> Result<()> {
    if !(1..=MAX_CONCURRENCY).contains(&value) {
        return Err("并发数只支持 1–5。".into());
    }
    open()?
        .execute(
            "UPDATE queue_settings SET concurrency=? WHERE id=1",
            [value],
        )
        .map_err(err)?;
    Ok(())
}
pub fn recover() -> Result<()> {
    suspend("程序已重启；已保存的结果保留，点击继续处理可恢复。")
}
pub fn suspend(note: &str) -> Result<()> {
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    tx.execute("UPDATE jobs SET status='paused',run_note=? WHERE status IN ('running','scoped_running','queued_running','guarded_running','rounds_running')",[note]).map_err(err)?;
    tx.execute("UPDATE companies SET status=CASE WHEN profile IS NULL THEN 'pending' ELSE 'ready' END,lease=0,revision=revision+1 WHERE status IN ('searching','generating')",[]).map_err(err)?;
    tx.commit().map_err(err)
}
fn db_path(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
#[derive(Default)]
struct Group {
    name: String,
    flags: u8,
    members: BTreeSet<String>,
    websites: BTreeSet<String>,
    rows: Vec<usize>,
    drafts: BTreeMap<i64, BTreeSet<(String, String)>>,
}
fn compact(a: BTreeSet<String>) -> String {
    serde_json::to_string(&a).unwrap_or_else(|_| "[]".into())
}
#[cfg(test)]
pub fn import(
    path: &Path,
    sheet: &str,
    template: &str,
    routes: &str,
    mapping: workbook::Columns,
) -> Result<i64> {
    import_named(path, sheet, template, "示例模板", routes, mapping, None)
}
pub fn import_named(
    path: &Path,
    sheet: &str,
    template: &str,
    template_name: &str,
    routes: &str,
    mapping: workbook::Columns,
    unversioned_round: Option<i64>,
) -> Result<i64> {
    if unversioned_round.is_some_and(|n| !(1..=workbook::MAX_DRAFT_ROUND).contains(&n)) {
        return Err("请选择有效的稿件轮次。".into());
    }
    workbook::check_size(path)?;
    let column_map = serde_json::to_string(&mapping).map_err(err)?;
    let bytes = std::fs::read(path).map_err(err)?;
    let file_id = format!("{:x}", Sha256::digest(&bytes));
    let mut hash = Sha256::new();
    for s in [&file_id, sheet, template, routes] {
        hash.update((s.len() as u64).to_le_bytes());
        hash.update(s.as_bytes());
    }
    // Keep the original identity of existing imports with the Africa preset.
    if mapping != workbook::Columns::default() {
        hash.update(column_map.as_bytes());
    }
    let snapshots = home()?.join("workbooks");
    std::fs::create_dir_all(&snapshots).map_err(err)?;
    let snapshot_name = format!("{file_id}.xlsx");
    let snapshot = snapshots.join(&snapshot_name);
    if !snapshot.exists() {
        let mut temp = tempfile::NamedTempFile::new_in(&snapshots).map_err(err)?;
        temp.write_all(&bytes).map_err(err)?;
        temp.as_file().sync_all().map_err(err)?;
        match temp.persist_noclobber(&snapshot) {
            Ok(_) => (),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(err(e.error)),
        };
    }
    let book = workbook::read(&snapshot, sheet, mapping)?;
    let first_data_row = book.header + 1;
    let filename_round = workbook::filename_round(path);
    let fallback_round = unversioned_round.or(filename_round).unwrap_or(1);
    let mut imported_rounds = BTreeSet::new();
    let mut used_fallback = false;
    let mut groups = HashMap::<String, Group>::new();
    for row in book.rows {
        let g = groups.entry(workbook::normalize(&row.name)).or_default();
        if g.name.is_empty() {
            g.name = row.name;
        }
        g.flags |= row.flags;
        g.rows.push(row.num);
        if !row.member.is_empty() {
            g.members.insert(row.member);
        }
        if !row.website.is_empty() {
            g.websites.insert(row.website);
        }
        if !row.body.is_empty() && !row.subject.is_empty() {
            used_fallback |= row.draft_round.is_none();
            let round = row.draft_round.unwrap_or(fallback_round);
            imported_rounds.insert(round);
            g.drafts
                .entry(round)
                .or_default()
                .insert((row.body, row.subject));
        }
    }
    let current_round = imported_rounds
        .last()
        .copied()
        .or(filename_round)
        .unwrap_or(1);
    if used_fallback && fallback_round != 1 {
        hash.update(b"import-round");
        hash.update(fallback_round.to_le_bytes());
    } else if imported_rounds.is_empty() && current_round != 1 {
        hash.update(b"empty-export-round");
        hash.update(current_round.to_le_bytes());
    }
    let fingerprint = format!("{:x}", hash.finalize());
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    if let Some(id) = tx
        .query_row(
            "SELECT id FROM jobs WHERE fingerprint=?",
            [&fingerprint],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?
    {
        return Ok(id);
    }
    let name = path.file_name().ok_or("文件名无效")?.to_string_lossy();
    tx.execute("INSERT INTO jobs(name,sheet,fingerprint,snapshot,original,template,routes,column_map,first_data_row) VALUES(?,?,?,?,?,?,?,?,?)",params![name,sheet,fingerprint,snapshot_name,db_path(path),template,routes,column_map,first_data_row]).map_err(err)?;
    let id = tx.last_insert_rowid();
    imported_rounds.insert(current_round);
    rounds::insert_imported(
        &tx,
        id,
        template_name,
        template,
        current_round,
        &imported_rounds,
    )?;
    let mut groups = groups.into_iter().collect::<Vec<_>>();
    groups.sort_by_key(|(_, g)| g.rows[0]);
    for (key, g) in groups {
        let (status, note, body, subject) = g
            .drafts
            .get(&current_round)
            .map(imported_draft)
            .unwrap_or(("pending", "", "", ""));
        tx.execute("INSERT INTO companies(job,company_key,name,first_row,row_count,sources,member_ids,websites,status,body,subject,note) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",params![id,key,g.name,g.rows[0],g.rows.len(),workbook::sources(g.flags),compact(g.members),compact(g.websites),status,body,subject,note]).map_err(err)?;
        let company = tx.last_insert_rowid();
        for (round, drafts) in &g.drafts {
            let (status, note, body, subject) = imported_draft(drafts);
            let status = if status == "done" { "done" } else { "failed" };
            tx.execute(
                "INSERT INTO company_drafts(job,round,company,status,body,subject,note) VALUES(?,?,?,?,?,?,?)",
                params![id, round, company, status, body, subject, note],
            ).map_err(err)?;
        }
        for row in g.rows {
            tx.execute("INSERT INTO rows VALUES(?,?,?)", params![id, row, company])
                .map_err(err)?;
        }
    }
    refresh(&tx, id)?;
    tx.commit().map_err(err)?;
    Ok(id)
}
fn imported_draft(drafts: &BTreeSet<(String, String)>) -> (&'static str, &'static str, &str, &str) {
    if drafts.len() == 1 {
        let (body, subject) = drafts.first().unwrap();
        ("done", "沿用导入表的完整开发信", body, subject)
    } else {
        (
            "review",
            "同公司已有多组不同的开发信，请复核后重新生成",
            "",
            "",
        )
    }
}

const JOBS: &str = "SELECT j.id,j.name,j.sheet,CASE j.status WHEN 'rounds_running' THEN 'running' ELSE j.status END,COUNT(c.id),COALESCE(SUM(c.row_count),0),
    SUM(NOT c.skipped AND c.body<>'' AND c.subject<>''),SUM(NOT c.skipped AND c.status='missing'),SUM(NOT c.skipped AND c.status='review'),SUM(c.status IN ('searching','generating') AND c.lease>unixepoch()),
    j.created,CASE WHEN j.remaining>0 AND j.run_mode<>'' THEN COALESCE((SELECT i.position FROM run_items i WHERE i.job=j.id AND NOT i.finished ORDER BY CASE WHEN i.queue_order>0 THEN i.queue_order ELSE i.position END LIMIT 1),0)
    ELSE COALESCE((SELECT x.first_row FROM companies x WHERE x.job=j.id AND NOT x.skipped AND x.status IN ('pending','searching','ready','generating') ORDER BY x.first_row LIMIT 1),0) END,
    j.trial_total,CASE WHEN j.trial_total>0 THEN max(j.trial_total-j.remaining,0) ELSE 0 END,j.run_note,
    j.start_row,j.run_mode,j.run_total,max(j.run_total-j.remaining,0),j.run_failures,
    CASE WHEN j.first_data_row>0 THEN j.first_data_row ELSE MIN(c.first_row) END,
    COALESCE((SELECT max(row_no) FROM rows WHERE job=j.id),0),
    COALESCE((SELECT (NOT i.prepared AND x.profile IS NULL) OR (i.prepared AND x.status IN ('pending','searching')) FROM run_items i JOIN companies x ON x.id=i.company WHERE i.job=j.id AND NOT i.finished ORDER BY CASE WHEN i.queue_order>0 THEN i.queue_order ELSE i.position END LIMIT 1),0),
    (SELECT count(*) FROM regeneration_queue q WHERE q.job=j.id),
    SUM(c.status='searching' AND c.lease>unixepoch()),SUM(c.status='generating' AND c.lease>unixepoch()),SUM(c.skipped)
    FROM jobs j JOIN companies c ON c.job=j.id";
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    id: i64,
    name: String,
    sheet: String,
    status: String,
    total: i64,
    rows: i64,
    done: i64,
    missing: i64,
    review: i64,
    working: i64,
    created: i64,
    next_row: i64,
    trial_total: i64,
    trial_done: i64,
    run_note: String,
    start_row: i64,
    run_mode: String,
    run_total: i64,
    run_done: i64,
    run_failures: i64,
    first_data_row: i64,
    last_data_row: i64,
    needs_browser: bool,
    regen_queued: usize,
    searching: usize,
    generating: usize,
    skipped: usize,
}
fn job(r: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        id: r.get(0)?,
        name: r.get(1)?,
        sheet: r.get(2)?,
        status: r.get(3)?,
        total: r.get(4)?,
        rows: r.get(5)?,
        done: r.get(6)?,
        missing: r.get(7)?,
        review: r.get(8)?,
        working: r.get(9)?,
        created: r.get(10)?,
        next_row: r.get(11)?,
        trial_total: r.get(12)?,
        trial_done: r.get(13)?,
        run_note: r.get(14)?,
        start_row: r.get(15)?,
        run_mode: r.get(16)?,
        run_total: r.get(17)?,
        run_done: r.get(18)?,
        run_failures: r.get(19)?,
        first_data_row: r.get(20)?,
        last_data_row: r.get(21)?,
        needs_browser: r.get(22)?,
        regen_queued: r.get(23)?,
        searching: r.get(24)?,
        generating: r.get(25)?,
        skipped: r.get(26)?,
    })
}
pub fn jobs() -> Result<Vec<Job>> {
    let c = open()?;
    let mut s = c
        .prepare(&format!("{JOBS} GROUP BY j.id ORDER BY j.id DESC"))
        .map_err(err)?;
    s.query_map([], job)
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub source: String,
    pub url: String,
    pub name: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub services: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notice: String,
}
impl Profile {
    fn validate(mut self, platform: &str) -> Result<Self> {
        let u = reqwest::Url::parse(&self.url).map_err(|_| "请填写公司资料页网址")?;
        let host = u.host_str().unwrap_or("");
        let providers: &[&str] = match platform {
            "JC" => &["jctrans.com"],
            "WCA" => &["wcaworld.com", "elitegln.com"],
            _ => return Err("来源须为 JC 或 WCA".into()),
        };
        if self.source != platform
            || u.scheme() != "https"
            || !providers
                .iter()
                .any(|p| host == *p || host.ends_with(&format!(".{p}")))
            || !u.username().is_empty()
            || u.password().is_some()
        {
            return Err("资料网址与所选平台不一致".into());
        }
        fn tidy(s: &str, n: usize) -> String {
            s.trim().chars().take(n).collect()
        }
        self.name = tidy(&self.name, 260);
        self.country = tidy(&self.country, 120);
        self.description = tidy(&self.description, 4500);
        self.services = tidy(&self.services, 2500);
        self.notice = if platform == "JC" {
            tidy(&self.notice, 200)
        } else {
            String::new()
        };
        if self.name.is_empty()
            || (self.description.is_empty() && self.services.is_empty() && self.country.is_empty())
        {
            return Err("未读到公司简介、服务范围或所在地".into());
        }
        Ok(self)
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Company {
    id: i64,
    name: String,
    first_row: i64,
    row_count: i64,
    sources: String,
    status: String,
    body: String,
    subject: String,
    note: String,
    profile: Option<Profile>,
    queued: bool,
    round_failed: bool,
    prior_round: Option<i64>,
    skipped: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    job: Job,
    companies: Vec<Company>,
    matched: i64,
    offset: usize,
    round_overview: rounds::Overview,
}
#[cfg(test)]
pub fn detail(
    id: i64,
    offset: usize,
    filter: &str,
    search: &str,
    page_size: usize,
) -> Result<Detail> {
    detail_round(id, offset, filter, search, page_size, None)
}
pub fn detail_round(
    id: i64,
    offset: usize,
    filter: &str,
    search: &str,
    page_size: usize,
    number: Option<i64>,
) -> Result<Detail> {
    let c = open()?;
    let tx = c.unchecked_transaction().map_err(err)?;
    let c = &tx;
    let current = rounds::current(c, id)?;
    let historical = number.filter(|n| *n != current);
    if let Some(number) = historical {
        rounds::check_round(c, id, number)?;
    }
    let projection = if historical.is_some() {
        "WITH companies AS (SELECT c.id,c.job,c.name,c.company_key,c.first_row,c.row_count,c.sources,CASE WHEN d.status='failed' THEN 'review' WHEN d.status='done' THEN 'done' ELSE 'pending' END AS status,COALESCE(d.body,'') AS body,COALESCE(d.subject,'') AS subject,COALESCE(d.note,'') AS note,c.profile,c.skipped FROM main.companies c LEFT JOIN company_drafts d ON d.job=c.job AND d.company=c.id AND d.round=?6)"
    } else {
        ""
    };
    let job = c
        .query_row(&format!("{JOBS} WHERE j.id=? GROUP BY j.id"), [id], job)
        .map_err(err)?;
    let condition = " FROM companies WHERE job=?1 AND (?2='' OR (?2='skipped' AND skipped) OR (NOT skipped AND (status=?2 OR (?2='open' AND status IN ('pending','searching','ready','generating'))))) AND instr(company_key,?3)>0";
    let needle = workbook::normalize(search);
    let f = if matches!(filter, "done" | "missing" | "review" | "open" | "skipped") {
        filter
    } else {
        ""
    };
    let matched: i64 = c
        .query_row(
            &format!("{projection} SELECT COUNT(*){condition} AND (?6 IS NULL OR ?6>0)"),
            params![id, f, needle, 0, 0, historical],
            |r| r.get(0),
        )
        .map_err(err)?;
    let size = company_page_size(page_size);
    let last = (matched.saturating_sub(1).max(0) as usize / size) * size;
    let offset = (offset / size * size).min(last);
    let mut s = c
        .prepare(&format!(
            "{projection} SELECT {COMPANY_FIELDS}{condition} AND (?6 IS NULL OR ?6>0) ORDER BY first_row,id LIMIT ?5 OFFSET ?4"
        ))
        .map_err(err)?;
    let companies = s
        .query_map(params![id, f, needle, offset, size, historical], |r| {
            company_row(r)
        })
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;
    Ok(Detail {
        job,
        companies,
        matched,
        offset,
        round_overview: rounds::overview_in(c, id)?,
    })
}
fn company_page_size(requested: usize) -> usize {
    if [10, 25, 50, 100].contains(&requested) {
        requested
    } else {
        25
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessingLocation {
    company_id: i64,
    offset: usize,
}

pub fn processing_location(id: i64, page_size: usize) -> Result<Option<ProcessingLocation>> {
    let size = company_page_size(page_size);
    open()?
        .query_row(
            "WITH latest AS (
                SELECT id,first_row FROM companies
                WHERE job=?1 AND NOT skipped AND status IN ('searching','generating') AND lease>unixepoch()
                ORDER BY work_order DESC,id DESC LIMIT 1
             )
             SELECT id, (SELECT count(*) FROM companies
                         WHERE job=?1 AND (first_row,id)<(latest.first_row,latest.id))
             FROM latest",
            [id],
            |row| {
                let index = row.get::<_, usize>(1)?;
                Ok(ProcessingLocation {
                    company_id: row.get(0)?,
                    offset: index / size * size,
                })
            },
        )
        .optional()
        .map_err(err)
}

const COMPANY_FIELDS: &str = "id,name,first_row,row_count,sources,status,body,subject,note,profile,
    (EXISTS(SELECT 1 FROM regeneration_queue q WHERE q.job=companies.job AND q.company=companies.id) OR EXISTS(SELECT 1 FROM run_items i JOIN jobs j ON j.id=i.job WHERE i.job=companies.job AND i.company=companies.id AND NOT i.finished AND j.run_mode IN ('selected','single'))),
    EXISTS(SELECT 1 FROM company_drafts d JOIN writing_settings w ON w.job=d.job WHERE d.job=companies.job AND d.company=companies.id AND d.round=w.current_round AND d.status='failed'),
    (SELECT max(d.round) FROM company_drafts d JOIN writing_settings w ON w.job=d.job WHERE d.job=companies.job AND d.company=companies.id AND d.round<w.current_round AND d.body<>'' AND d.subject<>''),skipped";
fn company_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Company> {
    Ok(Company {
        id: r.get(0)?,
        name: r.get(1)?,
        first_row: r.get(2)?,
        row_count: r.get(3)?,
        sources: r.get(4)?,
        status: r.get(5)?,
        body: r.get(6)?,
        subject: r.get(7)?,
        note: r.get(8)?,
        profile: r
            .get::<_, Option<String>>(9)?
            .and_then(|s| serde_json::from_str(&s).ok()),
        queued: r.get(10)?,
        round_failed: r.get(11)?,
        prior_round: r.get(12)?,
        skipped: r.get(13)?,
    })
}
pub fn company_detail(job: i64, company: i64) -> Result<Company> {
    open()?
        .query_row(
            &format!("SELECT {COMPANY_FIELDS} FROM companies WHERE job=? AND id=?"),
            params![job, company],
            company_row,
        )
        .map_err(err)
}
fn refresh(c: &Connection, id: i64) -> Result<()> {
    // A trial is a hard stop, even if the user queued regeneration during the trial.
    if c.query_row("SELECT status='rounds_running' AND remaining=0 AND run_mode NOT IN ('','trial','failed') FROM jobs WHERE id=?",[id],|r|r.get::<_,bool>(0)).map_err(err)? && start_regeneration_queue(c,id)? {
        return Ok(());
    }
    c.execute("UPDATE jobs SET status=CASE WHEN EXISTS(SELECT 1 FROM companies WHERE job=?1 AND NOT skipped AND status='review') THEN 'review' ELSE 'done' END WHERE id=?1 AND NOT (run_mode<>'' AND remaining>0) AND NOT EXISTS(SELECT 1 FROM companies WHERE job=?1 AND NOT skipped AND status IN ('pending','searching','ready','generating'))",[id]).map_err(err)?;
    c.execute("UPDATE jobs SET status=CASE WHEN status='rounds_running' THEN 'paused' ELSE status END, run_note=CASE run_mode
       WHEN 'trial' THEN CASE WHEN status='rounds_running' THEN '本轮试跑已完成；点击继续处理可处理剩余公司。' ELSE '本轮试跑已完成。' END
       WHEN 'all' THEN '整表重新生成已完成。'
       WHEN 'scoped_regen' THEN '指定范围内的重新生成已完成。'
       WHEN 'failed' THEN '本轮失败项已重跑。'
       WHEN 'single' THEN '单家公司重新生成已完成。'
       WHEN 'selected' THEN '选中公司的重新生成已完成。'
       WHEN 'review_continue' THEN '待复核重跑及后续处理已完成。仍未生成的公司请查看原因。'
       ELSE CASE WHEN status='rounds_running' THEN '本轮范围已处理；可调整起始行，处理其他公司。' ELSE '本轮处理已完成。' END END
       WHERE id=? AND run_mode<>'' AND run_total>0 AND remaining=0 AND (status='rounds_running' OR run_note='')",[id]).map_err(err)?;
    Ok(())
}
fn complete(c: &Connection, job: i64, company: i64, failure: bool) -> Result<()> {
    let changed = c
        .execute(
            "UPDATE run_items SET finished=1 WHERE job=? AND company=? AND NOT finished",
            params![job, company],
        )
        .map_err(err)?;
    if changed > 0 {
        rounds::record(c, job, company, failure)?;
        c.execute(
            "UPDATE jobs SET remaining=max(remaining-1,0),run_failures=run_failures+? WHERE id=?",
            params![failure, job],
        )
        .map_err(err)?;
    }
    Ok(())
}
pub fn pause(id: i64) -> Result<()> {
    open()?
        .execute(
            "UPDATE jobs SET status='paused',run_note='已手动暂停。已开始的公司可以完成并保存，再继续可恢复。' WHERE id=? AND status='rounds_running'",
            [id],
        )
        .map_err(err)?;
    Ok(())
}
pub fn stop(id: i64) -> Result<()> {
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    tx.execute(
        "UPDATE jobs SET status='stopped',run_note='已结束运行。已生成的正文和标题保留，点击继续处理可处理剩余公司。' WHERE id=? AND status IN ('rounds_running','paused')",
        [id],
    )
    .map_err(err)?;
    tx.execute("UPDATE companies SET status=CASE WHEN profile IS NULL THEN 'pending' ELSE 'ready' END,lease=0,revision=revision+1 WHERE job=? AND status IN ('searching','generating') AND EXISTS(SELECT 1 FROM jobs j WHERE j.id=companies.job AND j.status='stopped')",[id]).map_err(err)?;
    tx.commit().map_err(err)
}
pub fn retry_lookups(id: i64) -> Result<usize> {
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let running: String = tx
        .query_row("SELECT status FROM jobs WHERE id=?", [id], |r| r.get(0))
        .map_err(err)?;
    if matches!(
        running.as_str(),
        "running" | "scoped_running" | "queued_running" | "rounds_running"
    ) {
        return Err("请先暂停或结束运行".into());
    }
    let count=tx.execute("UPDATE companies SET status='pending',stage=0,note='',lease=0,revision=revision+1 WHERE job=? AND NOT skipped AND profile IS NULL AND (status='missing' OR (status='review' AND note NOT LIKE '同公司已有多组不同的开发信%'))",[id]).map_err(err)?;
    if count > 0 {
        can_replace(&tx, id)?;
        clear_run(&tx, id)?;
        tx.execute("UPDATE jobs SET status='paused' WHERE id=?", [id])
            .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    Ok(count)
}
// Replacing a paused selection releases its unfinished claim. A previous complete draft
// remains available; a company without one remains available for ordinary processing.
fn clear_run(c: &Connection, id: i64) -> Result<()> {
    c.execute("UPDATE companies SET status='done',lease=0,revision=revision+1 WHERE job=?1 AND body<>'' AND subject<>'' AND id IN (SELECT company FROM run_items WHERE job=?1 AND prepared AND NOT finished)",[id]).map_err(err)?;
    c.execute("DELETE FROM run_items WHERE job=?", [id])
        .map_err(err)?;
    c.execute("UPDATE jobs SET run_mode='',remaining=0,run_total=0,run_failures=0,trial_total=0,run_note='' WHERE id=?",[id]).map_err(err)?;
    Ok(())
}
// Older native hosts do not save per-round history. A Chrome port that
// has not reconnected must not claim items from this queue.
fn activate(c: &Connection, id: i64) -> Result<()> {
    rounds::freeze(c, id)?;
    c.execute("UPDATE jobs SET status='paused',run_note='已切换到另一个任务。' WHERE status IN ('running','scoped_running','queued_running','rounds_running') AND id<>?", [id]).map_err(err)?;
    c.execute("DELETE FROM lookup_health WHERE job=?", [id])
        .map_err(err)?;
    c.execute(
        "UPDATE jobs SET status='rounds_running',run_note='' WHERE id=?",
        [id],
    )
    .map_err(err)?;
    Ok(())
}
fn can_replace(c: &Connection, id: i64) -> Result<()> {
    let active: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM companies WHERE job=? AND status IN ('searching','generating') AND lease>unixepoch())",[id],|r|r.get(0)).map_err(err)?;
    if active {
        return Err("当前公司尚未处理完，请稍等或先结束运行。".into());
    }
    c.execute("UPDATE companies SET status=CASE WHEN profile IS NULL THEN 'pending' ELSE 'ready' END,lease=0,revision=revision+1 WHERE job=? AND status IN ('searching','generating')",[id]).map_err(err)?;
    Ok(())
}
#[cfg(test)]
pub fn run(id: i64, limit: usize, start_row: Option<usize>) -> Result<()> {
    run_scope(id, limit, start_row, None)
}

pub fn run_scope(
    id: i64,
    limit: usize,
    start_row: Option<usize>,
    regenerate_existing: Option<bool>,
) -> Result<()> {
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let (status, mode, remaining, saved, first, last): (String,String,i64,usize,usize,usize) = tx.query_row(
        "SELECT status,run_mode,remaining,start_row, CASE WHEN first_data_row>0 THEN first_data_row ELSE (SELECT min(row_no) FROM rows WHERE job=?1) END, (SELECT max(row_no) FROM rows WHERE job=?1) FROM jobs WHERE id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).map_err(err)?;
    if matches!(
        status.as_str(),
        "running" | "scoped_running" | "queued_running" | "rounds_running"
    ) {
        return Err("任务正在运行，无需重复点击。".into());
    }
    let was_regenerating = mode == "scoped_regen";
    let resume = regenerate_existing.is_none_or(|enabled| enabled == was_regenerating);
    if !mode.is_empty() && remaining > 0 && start_row.is_none() && limit == 0 && resume {
        activate(&tx, id)?;
        return tx.commit().map_err(err);
    }
    let regenerate = regenerate_existing.unwrap_or(false);
    if regenerate && limit != 0 {
        return Err("要重新生成已有稿件，请选择完整处理范围。".into());
    }
    let scope = start_row.unwrap_or(saved);
    if scope != 0 && !(first..=last).contains(&scope) {
        return Err(format!(
            "请输入 Excel 数据行号（第 {first} 至 {last} 行），或留空处理全部范围。"
        ));
    }
    can_replace(&tx, id)?;
    clear_run(&tx, id)?;
    let total = tx
        .execute(
            "INSERT INTO run_items(job,company,position,prepared)
      SELECT c.job,c.id,min(r.row_no),NOT (?4 OR c.status='review')
      FROM rows r JOIN companies c ON c.id=r.company
      WHERE r.job=?1 AND r.row_no>=?2 AND NOT c.skipped
      AND (?4 OR ((c.body='' OR c.subject='') AND
          (c.status IN ('pending','ready') OR (c.status='review' AND c.profile IS NOT NULL))))
      GROUP BY c.id ORDER BY min(r.row_no) LIMIT ?3",
            params![
                id,
                scope,
                if limit == 0 {
                    -1_i64
                } else {
                    limit.min(100_000) as i64
                },
                regenerate
            ],
        )
        .map_err(err)?;
    let mode = if regenerate {
        "scoped_regen"
    } else if limit > 0 {
        "trial"
    } else {
        "normal"
    };
    tx.execute(
        "UPDATE jobs SET start_row=?,run_mode=?,remaining=?,run_total=?,trial_total=? WHERE id=?",
        params![
            scope,
            mode,
            total,
            total,
            if limit > 0 { total } else { 0 },
            id
        ],
    )
    .map_err(err)?;
    if total > 0 {
        activate(&tx, id)?;
    } else {
        tx.execute("UPDATE jobs SET status=CASE WHEN status='ready' THEN 'paused' ELSE status END,run_note='当前范围没有待生成的公司。可调整起始行，或在公司队列中重新查询失败项。' WHERE id=?",[id]).map_err(err)?;
        refresh(&tx, id)?;
    }
    tx.commit().map_err(err)
}
pub fn retry_review_and_continue(id: i64) -> Result<usize> {
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let (status, mode, remaining, scope): (String, String, usize, usize) = tx
        .query_row(
            "SELECT status,run_mode,remaining,start_row FROM jobs WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(err)?;
    if matches!(
        status.as_str(),
        "running" | "scoped_running" | "queued_running" | "rounds_running"
    ) {
        return Err("请先暂停或结束当前运行。".into());
    }
    if remaining > 0 && !matches!(mode.as_str(), "" | "normal") {
        return Err("请先完成当前试跑或重生成批次，再重跑待复核。".into());
    }
    can_replace(&tx, id)?;
    clear_run(&tx, id)?;
    let total = tx
        .execute(
            "INSERT INTO run_items(job,company,position,prepared,queue_order)
        SELECT c.job,c.id,c.first_row,0,c.first_row FROM companies c
        WHERE c.job=? AND NOT c.skipped AND c.status='review' AND (c.body='' OR c.subject='')
        AND c.note NOT LIKE '同公司已有多组不同的开发信%'",
            [id],
        )
        .map_err(err)?;
    let following=tx.execute("INSERT INTO run_items(job,company,position,prepared,queue_order)
        SELECT c.job,c.id,min(r.row_no),1,1048576+min(r.row_no) FROM rows r JOIN companies c ON c.id=r.company
        WHERE r.job=?1 AND r.row_no>=?2 AND NOT c.skipped AND (c.body='' OR c.subject='') AND c.status IN ('pending','ready') GROUP BY c.id",params![id,scope]).map_err(err)?;
    if total == 0 {
        return Err(
            "没有可自动重跑的待复核公司。导入时有不同稿件的公司可在详情中单独重新生成。".into(),
        );
    }
    tx.execute(
        "UPDATE jobs SET run_mode='review_continue',remaining=?1,run_total=?1 WHERE id=?2",
        params![total + following, id],
    )
    .map_err(err)?;
    activate(&tx, id)?;
    tx.commit().map_err(err)?;
    Ok(total)
}
#[cfg(test)]
pub fn regenerate_all(id: i64) -> Result<()> {
    run_round(id, "all", None).map(|_| ())
}
pub fn run_round(id: i64, mode: &str, next: Option<rounds::Next>) -> Result<usize> {
    if !matches!(mode, "all" | "failed" | "next") || (mode == "next") != next.is_some() {
        return Err("生成方式无效。".into());
    }
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let status: String = tx
        .query_row("SELECT status FROM jobs WHERE id=?", [id], |r| r.get(0))
        .map_err(err)?;
    if matches!(
        status.as_str(),
        "running" | "scoped_running" | "queued_running" | "rounds_running"
    ) {
        return Err("请先暂停或结束当前运行。".into());
    }
    can_replace(&tx, id)?;
    clear_run(&tx, id)?;
    if let Some(next) = next {
        rounds::start_next(&tx, id, next)?;
    }
    let total=tx.execute("INSERT INTO run_items(job,company,position,prepared) SELECT c.job,c.id,c.first_row,0 FROM companies c JOIN writing_settings w ON w.job=c.job WHERE c.job=?1 AND NOT c.skipped AND (NOT ?2 OR EXISTS(SELECT 1 FROM company_drafts d WHERE d.job=c.job AND d.company=c.id AND d.round=w.current_round AND d.status='failed'))",params![id,mode=="failed"]).map_err(err)?;
    if total == 0 {
        return Err(if mode == "failed" {
            "本轮没有失败公司。"
        } else {
            "没有可以重新生成的公司。"
        }
        .into());
    }
    // A new batch owns the selected companies. Keep other queued items for
    // explicit execution after a failed-only run.
    tx.execute("DELETE FROM regeneration_queue WHERE job=?1 AND company IN (SELECT company FROM run_items WHERE job=?1)",[id]).map_err(err)?;
    tx.execute(
        "UPDATE jobs SET run_mode=?1,remaining=?2,run_total=?2 WHERE id=?3",
        params![if mode == "failed" { "failed" } else { "all" }, total, id],
    )
    .map_err(err)?;
    activate(&tx, id)?;
    tx.commit().map_err(err)?;
    Ok(total)
}
fn start_regeneration_queue(c: &Connection, id: i64) -> Result<bool> {
    let waiting: bool = c
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM regeneration_queue WHERE job=?)",
            [id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !waiting {
        return Ok(false);
    }
    clear_run(c, id)?;
    let total=c.execute("INSERT INTO run_items(job,company,position,prepared,queue_order) SELECT q.job,q.company,c.first_row,0,q.seq FROM regeneration_queue q JOIN companies c ON c.id=q.company WHERE q.job=? AND NOT c.skipped",[id]).map_err(err)?;
    c.execute("DELETE FROM regeneration_queue WHERE job=?", [id])
        .map_err(err)?;
    c.execute(
        "UPDATE jobs SET run_mode='selected',remaining=?1,run_total=?1 WHERE id=?2",
        params![total, id],
    )
    .map_err(err)?;
    activate(c, id)?;
    Ok(true)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Enqueued {
    added: usize,
    started: bool,
}
pub fn enqueue_regeneration(id: i64, companies: &[i64]) -> Result<Enqueued> {
    if companies.is_empty() || companies.len() > 1_048_576 {
        return Err("请勾选需要重新生成的公司。".into());
    }
    let selection = serde_json::to_string(companies).map_err(err)?;
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let (status, mode, remaining): (String, String, usize) = tx
        .query_row(
            "SELECT status,run_mode,remaining FROM jobs WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err)?;
    let invalid: bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM json_each(?2) x WHERE NOT EXISTS(SELECT 1 FROM companies WHERE id=x.value AND job=?1))",params![id,selection],|r|r.get(0)).map_err(err)?;
    if invalid {
        return Err("选中了不属于当前工作簿的公司，请刷新后重试。".into());
    }
    let added=tx.execute("INSERT OR IGNORE INTO regeneration_queue(job,company)
      SELECT ?1,c.id FROM companies c JOIN (SELECT DISTINCT value FROM json_each(?2)) x ON x.value=c.id
      WHERE c.job=?1 AND NOT c.skipped AND NOT EXISTS(SELECT 1 FROM run_items i JOIN jobs j ON j.id=i.job WHERE i.job=?1 AND i.company=c.id AND NOT i.finished AND j.run_mode IN ('all','single','selected','scoped_regen'))
      ORDER BY c.first_row",params![id,selection]).map_err(err)?;
    let active = matches!(
        status.as_str(),
        "running" | "scoped_running" | "queued_running" | "rounds_running"
    );
    let started = if !active && (remaining == 0 || mode.is_empty()) && added > 0 {
        can_replace(&tx, id)?;
        start_regeneration_queue(&tx, id)?
    } else {
        false
    };
    tx.commit().map_err(err)?;
    Ok(Enqueued { added, started })
}
pub fn run_queued(id: i64) -> Result<()> {
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let (status, mode, remaining): (String, String, usize) = tx
        .query_row(
            "SELECT status,run_mode,remaining FROM jobs WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err)?;
    if matches!(
        status.as_str(),
        "running" | "scoped_running" | "queued_running" | "rounds_running"
    ) || (!matches!(mode.as_str(), "" | "normal") && remaining > 0)
    {
        return Err("请先完成当前批次，再启动排队的重新生成。".into());
    }
    can_replace(&tx, id)?;
    if !start_regeneration_queue(&tx, id)? {
        return Err("没有待重新生成的公司。".into());
    }
    tx.commit().map_err(err)
}
pub fn set_companies_skipped(id: i64, companies: &[i64], skipped: bool) -> Result<usize> {
    if companies.is_empty() || companies.len() > 1_048_576 {
        return Err("请勾选要修改的公司。".into());
    }
    let selection = serde_json::to_string(companies).map_err(err)?;
    let mut connection = open()?;
    let tx = connection
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let changed = tx
        .execute(
            "UPDATE companies SET skipped=?3,
         status=CASE WHEN status NOT IN ('searching','generating') THEN status
                     WHEN body<>'' AND subject<>'' THEN 'done'
                     WHEN profile IS NOT NULL THEN 'ready' ELSE 'pending' END,
         stage=CASE WHEN status='searching' THEN 0 ELSE stage END,
         revision=revision+1, lease=0
         WHERE job=?1 AND id IN (SELECT value FROM json_each(?2)) AND skipped<>?3",
            params![id, selection, skipped],
        )
        .map_err(err)?;
    if changed > 0 && skipped {
        tx.execute(
            "DELETE FROM regeneration_queue WHERE job=?1 AND company IN (SELECT value FROM json_each(?2))",
            params![id, selection],
        ).map_err(err)?;
        let removed = tx.execute(
            "DELETE FROM run_items WHERE job=?1 AND NOT finished AND company IN (SELECT value FROM json_each(?2))",
            params![id, selection],
        ).map_err(err)?;
        if removed > 0 {
            tx.execute(
                "UPDATE jobs SET remaining=max(remaining-?2,0),run_total=max(run_total-?2,0),
                 trial_total=max(trial_total-?2,0) WHERE id=?1",
                params![id, removed],
            )
            .map_err(err)?;
            tx.execute(
                "UPDATE jobs SET status='paused',run_note='本轮剩余的公司已跳过。'
                 WHERE id=?1 AND status='rounds_running' AND run_total=0",
                [id],
            )
            .map_err(err)?;
        }
        refresh(&tx, id)?;
    } else if changed > 0 {
        tx.execute(
            "UPDATE jobs SET status='paused' WHERE id=?1 AND status IN ('done','review')",
            [id],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    Ok(changed)
}

pub fn retry(id: i64, company: i64) -> Result<()> {
    let c = open()?;
    let n=c.execute("UPDATE companies SET status=CASE WHEN profile IS NULL THEN 'pending' ELSE 'ready' END,stage=CASE WHEN profile IS NULL THEN 0 ELSE stage END,note='',lease=0,revision=revision+1 WHERE job=? AND id=? AND NOT skipped AND status IN ('review','missing') AND EXISTS(SELECT 1 FROM jobs WHERE jobs.id=companies.job AND status<>'rounds_running')",params![id,company]).map_err(err)?;
    if n == 0 {
        return Err("请先暂停或结束运行，再重新排队。".into());
    }
    c.execute(
        "UPDATE jobs SET status='paused' WHERE id=? AND status IN ('done','review')",
        [id],
    )
    .map_err(err)?;
    Ok(())
}
pub fn manual(id: i64, company: i64, p: Profile) -> Result<()> {
    let source = p.source.clone();
    let data = serde_json::to_string(&p.validate(&source)?).map_err(err)?;
    let c = open()?;
    let n=c.execute("UPDATE companies SET profile=?,status='ready',lease=0,revision=revision+1,note='' WHERE job=? AND id=? AND NOT skipped AND status IN ('pending','review','missing','ready') AND instr(sources,?)>0 AND EXISTS(SELECT 1 FROM jobs WHERE jobs.id=companies.job AND status<>'rounds_running')",params![data,id,company,source]).map_err(err)?;
    if n == 0 {
        return Err("当前公司状态或所选来源不允许录入".into());
    }
    c.execute(
        "UPDATE jobs SET status='paused' WHERE id=? AND status IN ('done','review')",
        [id],
    )
    .map_err(err)?;
    Ok(())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Search {
    id: i64,
    revision: i64,
    source: String,
    name: String,
    member_ids: Vec<String>,
    websites: Vec<String>,
    contacts: workbook::Contacts,
}

// A native host handles many searches. Open the immutable Excel snapshot once
// per selected sheet and mapping; never hold a SQLite write lock while reading it.
type ContactCache = ((PathBuf, String, String), workbook::ContactsByCompany);
static CONTACT_CACHE: Mutex<Option<ContactCache>> = Mutex::new(None);
fn search_contacts(
    snapshot: &str,
    sheet: String,
    columns: String,
    company: &str,
) -> workbook::Contacts {
    let Ok(path) = snapshot_path(snapshot) else {
        return workbook::Contacts::default();
    };
    let key = (path, sheet, columns);
    let Ok(mut cache) = CONTACT_CACHE.lock() else {
        return workbook::Contacts::default();
    };
    if !cache.as_ref().is_some_and(|(old, _)| old == &key) {
        let mapping = if key.2.is_empty() {
            workbook::Columns::default()
        } else {
            let Ok(mapping) = serde_json::from_str(&key.2) else {
                return workbook::Contacts::default();
            };
            mapping
        };
        let Ok(rows) = workbook::lookup_contacts(&key.0, &key.1, mapping) else {
            return workbook::Contacts::default();
        };
        *cache = Some((key, rows));
    }
    cache
        .as_ref()
        .and_then(|(_, rows)| rows.get(company))
        .cloned()
        .unwrap_or_default()
}

pub fn browser_status(expected: &str) -> Result<&'static str> {
    let c = open()?;
    let (current, old): (bool, bool) = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM browser_clients WHERE version=?1 AND seen>=unixepoch()-8), EXISTS(SELECT 1 FROM browser_clients WHERE version<>?1 AND seen>=unixepoch()-8) OR EXISTS(SELECT 1 FROM bridge WHERE seen>=unixepoch()-8)",
        [expected], |r| Ok((r.get(0)?,r.get(1)?)),
    ).map_err(err)?;
    Ok(if current {
        "connected"
    } else if old {
        "reload"
    } else {
        "disconnected"
    })
}
pub fn browser_heartbeat(version: &str, connected: bool) -> Result<()> {
    open()?.execute("INSERT INTO browser_clients VALUES(?1,CASE WHEN ?2 THEN unixepoch() ELSE 0 END) ON CONFLICT(version) DO UPDATE SET seen=excluded.seen",params![version,connected]).map_err(err)?;
    Ok(())
}
// At most N unfinished companies are eligible. Keep just one live web lookup:
// the same Chrome tabs and login session are shared by the whole installation.
const WINDOW: &str = "WITH slots AS (SELECT concurrency FROM queue_settings WHERE id=1),
    windowed AS (SELECT i.company,i.prepared,i.position,CASE WHEN i.queue_order>0 THEN i.queue_order ELSE i.position END AS ord
    FROM jobs j JOIN run_items i ON j.id=i.job WHERE j.status='rounds_running' AND j.remaining>0 AND NOT i.finished
    AND EXISTS(SELECT 1 FROM companies c WHERE c.id=i.company AND NOT c.skipped)
    AND (j.run_mode<>'review_continue' OR i.queue_order<=1048576 OR NOT EXISTS(SELECT 1 FROM run_items prior WHERE prior.job=j.id AND NOT prior.finished AND prior.queue_order<=1048576))
    ORDER BY ord LIMIT (SELECT concurrency FROM slots)),
    busy AS (SELECT count(*) AS occupied,COALESCE(SUM(status='searching'),0) AS browsing FROM companies c
    WHERE c.status IN ('searching','generating') AND c.lease>unixepoch()) ";
// Both claim paths already hold an immediate transaction. This sequence orders
// live attempts even when two claims fall in the same clock tick or leases renew.
const NEXT_WORK_ORDER: &str = "(SELECT COALESCE(MAX(active.work_order),0)+1 FROM companies active
    WHERE active.job=companies.job AND active.status IN ('searching','generating')
    AND active.lease>unixepoch())";

pub fn search() -> Result<Option<Search>> {
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let row=tx.query_row(&format!("{WINDOW} SELECT c.id,c.revision,c.name,c.sources,CASE WHEN h.prepared THEN c.stage ELSE 0 END,c.member_ids,c.websites,c.company_key,j.snapshot,j.sheet,j.column_map FROM windowed h JOIN companies c ON c.id=h.company JOIN jobs j ON j.id=c.job CROSS JOIN busy WHERE occupied<(SELECT concurrency FROM slots) AND browsing=0 AND ((h.prepared AND (c.status='pending' OR (c.status='searching' AND c.lease<=unixepoch()))) OR (NOT h.prepared AND c.profile IS NULL)) ORDER BY h.ord LIMIT 1"),[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,usize>(4)?,r.get::<_,String>(5)?,r.get::<_,String>(6)?,r.get::<_,String>(7)?,r.get::<_,String>(8)?,r.get::<_,String>(9)?,r.get::<_,String>(10)?))).optional().map_err(err)?;
    let Some((id, rev, name, sources, stage, m, w, company_key, snapshot, sheet, columns)) = row
    else {
        return Ok(None);
    };
    let source = sources
        .split(',')
        .nth(stage)
        .ok_or("来源序号无效")?
        .to_owned();
    tx.execute(
        &format!("UPDATE companies SET revision=revision+1,status='searching',lease=unixepoch()+90,
                  work_order={NEXT_WORK_ORDER},stage=?2,note=CASE WHEN EXISTS(SELECT 1 FROM run_items i
                  WHERE i.job=companies.job AND i.company=?1 AND NOT i.prepared) THEN '' ELSE note END WHERE id=?1"),
        params![id, stage],
    ).map_err(err)?;
    tx.execute("UPDATE run_items SET prepared=1 WHERE company=?", [id])
        .map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(Some(Search {
        id,
        revision: rev + 1,
        name,
        source,
        member_ids: serde_json::from_str(&m).map_err(err)?,
        websites: serde_json::from_str(&w).map_err(err)?,
        contacts: search_contacts(&snapshot, sheet, columns, &company_key),
    }))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    id: i64,
    revision: i64,
    status: String,
    #[serde(default)]
    note: String,
    profile: Option<Profile>,
}
pub fn renew_search(id: i64, revision: i64) -> Result<bool> {
    open()?.execute("UPDATE companies SET lease=unixepoch()+90 WHERE id=? AND revision=? AND status='searching'",params![id,revision]).map(|n|n>0).map_err(err)
}
pub fn release_search(id: i64, revision: i64) -> Result<()> {
    open()?.execute("UPDATE companies SET status='pending',lease=0,revision=revision+1 WHERE id=? AND revision=? AND status='searching'",params![id,revision]).map_err(err)?;
    Ok(())
}
pub fn renew_generation(id: i64, revision: i64) -> Result<bool> {
    open()?.execute("UPDATE companies SET lease=unixepoch()+240 WHERE id=? AND revision=? AND status='generating'",params![id,revision]).map(|n|n>0).map_err(err)
}
pub fn pause_running(note: &str) -> Result<()> {
    open()?
        .execute(
            "UPDATE jobs SET status='paused',run_note=? WHERE status='rounds_running'",
            [note],
        )
        .map_err(err)?;
    Ok(())
}
pub fn attempt_active(id: i64, revision: i64, status: &str) -> Result<bool> {
    open()?
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM companies WHERE id=? AND revision=? AND status=?)",
            params![id, revision, status],
            |r| r.get(0),
        )
        .map_err(err)
}
pub fn found(result: SearchResult) -> Result<()> {
    let mut c = open()?;
    let t = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let Some((job,sources,stage,previous))=t.query_row("SELECT job,sources,stage,note FROM companies WHERE id=? AND revision=? AND status='searching'",params![result.id,result.revision],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,usize>(2)?,r.get::<_,String>(3)?))).optional().map_err(err)? else{return Ok(());};
    let source = sources.split(',').nth(stage).ok_or("来源序号无效")?;
    const NEEDS_REVIEW: &str = "需复核：";
    let unresolved = stage > 0 && previous.starts_with(NEEDS_REVIEW);
    let note: String = result.note.chars().take(700).collect();
    let fallback = sources.split(',').nth(stage + 1);
    let mut kind = result.status.as_str();
    let mut site_pause = None;
    if kind == "technical" {
        kind = "review";
        let protection = read_lookup_protection(&t)?;
        if protection.enabled {
            let streak: u32=t.query_row("INSERT INTO lookup_health VALUES(?1,?2,1) ON CONFLICT(job,source) DO UPDATE SET streak=streak+1 RETURNING streak",params![job,source],|r|r.get(0)).map_err(err)?;
            if streak >= protection.threshold {
                kind = "pause";
                site_pause = Some(streak);
            }
        }
    } else if kind != "pause" {
        t.execute(
            "DELETE FROM lookup_health WHERE job=? AND source=?",
            params![job, source],
        )
        .map_err(err)?;
    }
    let note = if let Some(streak) = site_pause {
        format!(
            "{source} 连续 {streak} 家网页查询异常。请在 Chrome 手动确认可正常搜索后，再继续处理。最近一次：{note}"
        )
    } else {
        note
    };
    let with_previous = |value: &str| -> String {
        if stage > 0
            && !previous.is_empty()
            && !previous.ends_with(value)
            && !value.starts_with(NEEDS_REVIEW)
        {
            format!("{previous}；{value}").chars().take(520).collect()
        } else {
            value.to_owned()
        }
    };
    let (status, stage, profile, note, pause, terminal) = match kind {
        "found" => match result
            .profile
            .ok_or("未返回公司资料".to_owned())
            .and_then(|p| p.validate(source))
        {
            Ok(p) => (
                "ready",
                stage,
                Some(serde_json::to_string(&p).map_err(err)?),
                String::new(),
                false,
                false,
            ),
            Err(e) => ("review", stage, None, e, false, false),
        },
        "missing" if fallback.is_some() => (
            "pending",
            stage + 1,
            None,
            if note.is_empty() {
                format!("{source} 未匹配到公司")
            } else {
                note
            },
            false,
            false,
        ),
        "missing" => (
            if unresolved { "review" } else { "missing" },
            stage,
            None,
            with_previous(&if note.is_empty() {
                format!("{source} 未匹配到公司")
            } else {
                note
            }),
            false,
            true,
        ),
        "restricted" if fallback.is_some() => (
            "pending",
            stage + 1,
            None,
            format!("{NEEDS_REVIEW}公司风险提示：{note}"),
            false,
            false,
        ),
        "restricted" => (
            "review",
            stage,
            None,
            format!("公司风险提示：{note}"),
            false,
            true,
        ),
        "pause" => (
            "pending",
            stage,
            None,
            with_previous(&format!("{source}：{note}")),
            true,
            false,
        ),
        "review" if fallback.is_some() => (
            "pending",
            stage + 1,
            None,
            format!("{NEEDS_REVIEW}{note}"),
            false,
            false,
        ),
        _ => ("review", stage, None, with_previous(&note), false, false),
    };
    let terminal = terminal || status == "review";
    t.execute(
        "UPDATE companies SET status=CASE WHEN ?7 AND body<>'' AND subject<>'' THEN 'done' ELSE ?1 END,stage=?2,profile=?3,note=CASE WHEN ?7 AND body<>'' AND subject<>'' THEN '重新生成未完成，已保留原稿。'||?4 ELSE ?4 END,lease=0 WHERE id=?5 AND revision=?6",
        params![status,stage,profile,&note,result.id,result.revision,terminal],
    ).map_err(err)?;
    if pause {
        t.execute(
            "UPDATE jobs SET status='paused',run_note=? WHERE id=?",
            params![format!("网页查询暂停：{note}"), job],
        )
        .map_err(err)?;
    }
    if terminal {
        complete(&t, job, result.id, true)?;
    }
    refresh(&t, job)?;
    t.commit().map_err(err)
}
pub struct Generation {
    pub id: i64,
    pub job: i64,
    pub rev: i64,
    pub name: String,
    pub profile: Profile,
    pub template: String,
    pub routes: String,
    pub rules: crate::writing::Rules,
    pub requirement: String,
    pub prior_drafts: Vec<(String, String)>,
}
pub fn take_generation() -> Result<Option<Generation>> {
    let mut c = open()?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let row=tx.query_row(&format!("{WINDOW} SELECT c.id,c.revision,c.name,c.profile,j.id,r.template,j.routes,r.rules,r.requirement,c.body,c.subject,r.number FROM windowed h JOIN companies c ON c.id=h.company JOIN jobs j ON j.id=c.job JOIN writing_settings w ON w.job=j.id JOIN draft_rounds r ON r.job=j.id AND r.number=w.current_round CROSS JOIN busy WHERE occupied<(SELECT concurrency FROM slots) AND ((h.prepared AND (c.status='ready' OR (c.status='generating' AND c.lease<=unixepoch()))) OR (NOT h.prepared AND c.profile IS NOT NULL)) ORDER BY h.ord LIMIT 1"),[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get(2)?,r.get::<_,String>(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get::<_,String>(7)?,r.get(8)?,r.get::<_,String>(9)?,r.get::<_,String>(10)?,r.get::<_,i64>(11)?))).optional().map_err(err)?;
    let Some((
        id,
        rev,
        name,
        p,
        job,
        template,
        routes,
        rules,
        requirement,
        old_body,
        old_subject,
        round,
    )) = row
    else {
        return Ok(None);
    };
    let profile = serde_json::from_str(&p).map_err(err)?;
    let rules = serde_json::from_str(&rules).map_err(err)?;
    let prior: Option<(String,String)>=tx.query_row("SELECT body,subject FROM company_drafts WHERE job=? AND company=? AND round<? AND body<>'' AND subject<>'' ORDER BY round DESC LIMIT 1",params![job,id,round],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(err)?;
    let mut prior_drafts = Vec::with_capacity(2);
    if !old_body.is_empty() && !old_subject.is_empty() {
        prior_drafts.push((old_body, old_subject));
    }
    prior_drafts.extend(prior);
    tx.execute(
        &format!(
            "UPDATE companies SET status='generating',revision=revision+1,lease=unixepoch()+240,
                  work_order={NEXT_WORK_ORDER},note='' WHERE id=?"
        ),
        [id],
    )
    .map_err(err)?;
    tx.execute("UPDATE run_items SET prepared=1 WHERE company=?", [id])
        .map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(Some(Generation {
        id,
        job,
        rev: rev + 1,
        name,
        profile,
        template,
        routes,
        rules,
        requirement,
        prior_drafts,
    }))
}
pub fn finish_generation(
    g: &Generation,
    result: std::result::Result<crate::model::Draft, crate::model::ModelError>,
) -> Result<()> {
    let mut c = open()?;
    let t = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    match result {
        Ok(d) => {
            let n=t.execute("UPDATE companies SET status='done',body=?,subject=?,note='',lease=0 WHERE id=? AND revision=? AND status='generating'",params![d.body,d.subject,g.id,g.rev]).map_err(err)?;
            if n > 0 {
                complete(&t, g.job, g.id, false)?;
                refresh(&t, g.job)?;
            }
        }
        Err(e) => {
            let n=t.execute("UPDATE companies SET status=CASE WHEN ?1 THEN 'ready' WHEN body<>'' AND subject<>'' THEN 'done' ELSE 'review' END,note=CASE WHEN body<>'' AND subject<>'' THEN '已保留原稿。'||?2 ELSE ?2 END,lease=0 WHERE id=?3 AND revision=?4 AND status='generating'",params![e.pause,e.text,g.id,g.rev]).map_err(err)?;
            if n > 0 {
                if e.pause {
                    t.execute(
                        "UPDATE jobs SET status='paused',run_note=? WHERE id=?",
                        params![format!("邮件生成暂停：{}", e.text), g.job],
                    )
                    .map_err(err)?;
                } else {
                    complete(&t, g.job, g.id, true)?;
                }
                refresh(&t, g.job)?;
            }
        }
    }
    t.commit().map_err(err)
}
fn snapshot_path(saved: &str) -> Result<PathBuf> {
    // v0.1.0 stored an absolute path. Only the content-addressed filename is portable.
    let name = saved.rsplit(['/', '\\']).next().unwrap_or_default();
    let hash = name.strip_suffix(".xlsx").ok_or("工作簿快照名称无效")?;
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("工作簿快照名称无效".into());
    }
    Ok(home()?.join("workbooks").join(name))
}
#[cfg(test)]
pub fn export(id: i64, path: &Path) -> Result<()> {
    export_round(id, path, None)
}
pub fn export_round(id: i64, path: &Path, round: Option<i64>) -> Result<()> {
    let c = open()?;
    if let Some(number) = round {
        rounds::check_round(&c, id, number)?;
    }
    let (src, original, sheet, mapping): (String, String, String, String) = c
        .query_row(
            "SELECT snapshot,original,sheet,column_map FROM jobs WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(err)?;
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_none_or(|s| !s.eq_ignore_ascii_case("xlsx"))
    {
        return Err("导出文件必须为 .xlsx".into());
    }
    let resolved = std::fs::canonicalize(path).ok();
    let src = snapshot_path(&src)?;
    if [&src, Path::new(&original)].iter().any(|p| {
        p.to_string_lossy()
            .eq_ignore_ascii_case(&path.to_string_lossy())
            || (resolved.is_some() && std::fs::canonicalize(p).ok() == resolved)
    }) {
        return Err("请选择新的输出文件，源工作簿会保留".into());
    }
    if !src.is_file() {
        return Err("找不到导入时的工作簿快照，请检查备份中的 workbooks 文件夹".into());
    }
    let mapping = if mapping.is_empty() {
        workbook::Columns::default()
    } else {
        serde_json::from_str(&mapping).map_err(err)?
    };
    let b = workbook::read(&src, &sheet, mapping)?;
    let mut q=c.prepare("SELECT r.row_no,COALESCE(d.body,''),COALESCE(d.subject,''),d.round FROM rows r JOIN companies c ON c.id=r.company LEFT JOIN company_drafts d ON NOT c.skipped AND d.job=r.job AND d.company=r.company AND d.round=COALESCE(?2,(SELECT max(h.round) FROM company_drafts h WHERE h.job=r.job AND h.company=r.company AND h.body<>'' AND h.subject<>'')) AND d.body<>'' AND d.subject<>'' WHERE r.job=?1").map_err(err)?;
    let values = q
        .query_map(params![id, round], |r| {
            Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?)))
        })
        .map_err(err)?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()
        .map_err(err)?;
    workbook::export(&src, path, &sheet, &b, &values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    #[test]
    fn client_workbook_round_trip_and_restart() {
        let Some(sample) = std::env::var_os("CHIMON_TEST_XLSX") else {
            return;
        };
        let d = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| h.replace(Some(d.path().into())));
        let source = Path::new(&sample);
        let original = std::fs::read(source).unwrap();
        let sheet = workbook::sheets(source).unwrap().remove(0);
        initialize().unwrap();
        let id = import(
            source,
            &sheet,
            "Example draft template",
            "China to Africa",
            workbook::Columns::default(),
        )
        .unwrap();
        assert_eq!(
            import(
                source,
                &sheet,
                "Example draft template",
                "China to Africa",
                workbook::Columns::default()
            )
            .unwrap(),
            id
        );
        let initial = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (initial.rows, initial.total, initial.next_row),
            (1552, 753, 2)
        );
        run(id, 2, None).unwrap();
        let expected = crate::bridge::expected_version();
        let desktop = crate::open_desktop_lock(d.path()).unwrap();
        desktop.try_lock().unwrap();
        let rejected = crate::bridge::message(serde_json::json!({"kind":"poll"})).unwrap();
        assert!(rejected["error"].as_str().unwrap().contains("未报告版本"));
        assert!(rejected["task"].is_null());
        assert_eq!(browser_status(expected).unwrap(), "reload");
        let accepted =
            crate::bridge::message(serde_json::json!({"kind":"poll","extensionVersion":expected}))
                .unwrap();
        assert_eq!(accepted["extensionVersion"], expected);
        let first_id = accepted["task"]["id"].as_i64().unwrap();
        assert_eq!(browser_status(expected).unwrap(), "connected");
        assert!(search().unwrap().is_none());
        recover().unwrap();
        assert!(search().unwrap().is_none());
        run(id, 2, None).unwrap();
        let first = search().unwrap().unwrap();
        assert_eq!(first_id, first.id);
        let url = if first.source == "JC" {
            "https://www.jctrans.com/cn/company/demo/"
        } else {
            "https://www.wcaworld.com/directory/members/123/"
        };
        let res = SearchResult {
            id: first.id,
            revision: first.revision,
            status: "found".into(),
            note: String::new(),
            profile: Some(Profile {
                source: first.source,
                url: url.into(),
                name: first.name.clone(),
                country: "Kenya".into(),
                description: "Air freight forwarder".into(),
                services: "".into(),
                notice: String::new(),
            }),
        };
        found(res).unwrap();
        let ready = take_generation().unwrap().unwrap();
        assert_eq!(ready.id, first_id);
        recover().unwrap();
        run(id, 2, None).unwrap();
        let ready = take_generation().unwrap().unwrap();
        assert_eq!(ready.id, first_id);
        finish_generation(
            &ready,
            Ok(crate::model::Draft {
                body: "=A1\nRésumé & <test>".into(),
                subject: "FF: Chimon test".into(),
            }),
        )
        .unwrap();
        let second = search().unwrap().unwrap();
        assert_ne!(first_id, second.id);
        found(SearchResult {
            id: second.id,
            revision: second.revision,
            status: "missing".into(),
            note: "".into(),
            profile: None,
        })
        .unwrap();
        if let Some(fallback) = search().unwrap() {
            assert_eq!(fallback.id, second.id);
            assert_ne!(fallback.source, second.source);
            found(SearchResult {
                id: fallback.id,
                revision: fallback.revision,
                status: "missing".into(),
                note: "".into(),
                profile: None,
            })
            .unwrap();
        }
        let after = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (after.done, after.missing, after.status.as_str()),
            (1, 1, "paused")
        );
        assert_eq!((after.trial_done, after.trial_total), (2, 2));
        let snapshot_name = format!("{:x}.xlsx", Sha256::digest(&original));
        let db = open().unwrap();
        let saved: String = db
            .query_row("SELECT snapshot FROM jobs WHERE id=?", [id], |r| r.get(0))
            .unwrap();
        assert_eq!(saved, snapshot_name);
        let target = d.path().join("export.xlsx");
        export(id, &target).unwrap();
        // Simulate a database restored from a different user's v0.1.0 installation.
        let old_path =
            format!(r"X:\Users\OldUser\AppData\Local\ChimonOutreach\workbooks\{snapshot_name}");
        db.execute(
            "UPDATE jobs SET snapshot=? WHERE id=?",
            params![old_path, id],
        )
        .unwrap();
        drop(db);
        let target = d.path().join("export-restored.xlsx");
        export(id, &target).unwrap();
        assert!(export(id, &d.path().join("workbooks").join(snapshot_name)).is_err());
        let after = workbook::read(&target, &sheet, workbook::Columns::default()).unwrap();
        assert_eq!((after.body_col, after.subject_col), (14, 15));
        for row in &after.rows {
            if workbook::normalize(&row.name) == workbook::normalize(&first.name) {
                assert_eq!(row.body, "=A1\nRésumé & <test>");
                assert_eq!(row.subject, "FF: Chimon test");
            } else {
                assert!(row.body.is_empty() && row.subject.is_empty());
            }
        }
        let mut a = zip::ZipArchive::new(std::fs::File::open(&target).unwrap()).unwrap();
        let mut t = String::new();
        a.by_name("xl/tables/table1.xml")
            .unwrap()
            .read_to_string(&mut t)
            .unwrap();
        assert!(
            t.contains("A1:Q1553")
                && t.contains("开发信内容")
                && t.contains("开发信版本")
                && t.contains("count=\"17\"")
        );
        assert_eq!(original, std::fs::read(source).unwrap());
        let imported = import(
            &target,
            &sheet,
            "Example draft template",
            "China to Africa",
            workbook::Columns::default(),
        )
        .unwrap();
        assert_eq!(detail(imported, 0, "", "", 25).unwrap().job.done, 1);
        assert!(export(id, source).is_err());

        assert_eq!(retry_lookups(id).unwrap(), 1);
        run(id, 2, None).unwrap();
        let in_flight = search().unwrap().unwrap();
        let mut c = open().unwrap();
        stop(id).unwrap();
        assert!(!attempt_active(in_flight.id, in_flight.revision, "searching").unwrap());
        found(SearchResult {
            id: in_flight.id,
            revision: in_flight.revision,
            status: "missing".into(),
            note: String::new(),
            profile: None,
        })
        .unwrap();
        let stopped = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (stopped.status.as_str(), stopped.done, stopped.missing),
            ("stopped", 1, 0)
        );
        assert!(search().unwrap().is_none());
        let t = c.transaction().unwrap();
        t.execute(
            "UPDATE companies SET sources='JC,WCA' WHERE id=?",
            [in_flight.id],
        )
        .unwrap();
        t.commit().unwrap();
        run(id, 2, None).unwrap();
        let jc = search().unwrap().unwrap();
        assert_eq!((jc.id, jc.source.as_str()), (in_flight.id, "JC"));
        found(SearchResult {
            id: jc.id,
            revision: jc.revision,
            status: "review".into(),
            note: "JC returned ambiguous results".into(),
            profile: None,
        })
        .unwrap();
        let wca = search().unwrap().unwrap();
        assert_eq!((wca.id, wca.source.as_str()), (jc.id, "WCA"));
        found(SearchResult {
            id: wca.id,
            revision: wca.revision,
            status: "found".into(),
            note: String::new(),
            profile: Some(Profile {
                source: "WCA".into(),
                url: "https://www.wcaworld.com/directory/members/123/".into(),
                name: wca.name,
                country: String::new(),
                description: "Air freight".into(),
                services: String::new(),
                notice: String::new(),
            }),
        })
        .unwrap();
        let generating = take_generation().unwrap().unwrap();
        stop(id).unwrap();
        assert!(!attempt_active(generating.id, generating.rev, "generating").unwrap());
        finish_generation(
            &generating,
            Ok(crate::model::Draft {
                body: "Late".into(),
                subject: "Late".into(),
            }),
        )
        .unwrap();
        assert_eq!(detail(id, 0, "", "", 25).unwrap().job.done, 1);
        run(id, 2, None).unwrap();
        assert_eq!(take_generation().unwrap().unwrap().id, generating.id);
        stop(id).unwrap();
        let db = open().unwrap();
        db.execute(
            "UPDATE companies SET status='pending',profile=NULL,sources='JC',stage=0 WHERE id=?",
            [jc.id],
        )
        .unwrap();
        drop(db);
        run(id, 3, None).unwrap();
        let failing = search().unwrap().unwrap();
        assert_eq!(failing.id, jc.id);
        let before = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!((before.trial_done, before.trial_total), (0, 3));
        found(SearchResult {
            id: failing.id,
            revision: failing.revision,
            status: "review".into(),
            note: "Directory still loading".into(),
            profile: None,
        })
        .unwrap();
        let after_review = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (
                after_review.done,
                after_review.review,
                after_review.trial_done,
                after_review.trial_total
            ),
            (1, 1, 1, 3)
        );
        assert!(after_review.next_row > before.next_row);
        stop(id).unwrap();
        let after_stop = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!((after_stop.trial_done, after_stop.trial_total), (1, 3));
        assert_eq!(retry_lookups(id).unwrap(), 1);
        assert_eq!(
            detail(id, 0, "", "", 25).unwrap().job.next_row,
            before.next_row
        );
        run(id, 3, None).unwrap();
        let risky = search().unwrap().unwrap();
        let db = open().unwrap();
        db.execute(
            "UPDATE companies SET lease=unixepoch()-1 WHERE id=?",
            [risky.id],
        )
        .unwrap();
        assert!(renew_search(risky.id, risky.revision).unwrap());
        assert!(search().unwrap().is_none());
        found(SearchResult {
            id: risky.id,
            revision: risky.revision,
            status: "restricted".into(),
            note: "JC company risk".into(),
            profile: None,
        })
        .unwrap();
        let active = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (active.status.as_str(), active.trial_done, active.review),
            ("running", 1, 1)
        );
        assert!(active.run_note.is_empty());
        let next = search().unwrap().unwrap();
        assert_ne!(next.id, risky.id);
        found(SearchResult {
            id: next.id,
            revision: next.revision,
            status: "pause".into(),
            note: "请登录 Chrome".into(),
            profile: None,
        })
        .unwrap();
        let paused = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!((paused.status.as_str(), paused.trial_done), ("paused", 1));
        assert!(paused.run_note.contains("请登录 Chrome"));
        assert!(search().unwrap().is_none());
        run(id, 0, None).unwrap();
        let resumed = search().unwrap().unwrap();
        assert_eq!(resumed.id, next.id);
        assert!(detail(id, 0, "", "", 25).unwrap().job.run_note.is_empty());
        release_search(resumed.id, resumed.revision).unwrap();
        assert!(!attempt_active(resumed.id, resumed.revision, "searching").unwrap());
        assert_eq!(search().unwrap().unwrap().id, resumed.id);
    }

    fn example(path: &Path) {
        let file = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(file);
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
        <row r="3"><c r="A3" t="inlineStr"><is><t>Origin custom</t></is></c><c r="D3" t="inlineStr"><is><t>Business</t></is></c><c r="E3" t="inlineStr"><is><t>E-mail</t></is></c><c r="F3" t="inlineStr"><is><t>Phone</t></is></c></row>
        <row r="4"><c r="A4" t="inlineStr"><is><t>JC</t></is></c><c r="D4" t="inlineStr"><is><t>Repeat Forwarding</t></is></c><c r="E4" t="inlineStr"><is><t>sales@example.test</t></is></c></row>
        <row r="7"><c r="A7" t="inlineStr"><is><t>WCA</t></is></c><c r="D7" t="inlineStr"><is><t>Lower Forwarding</t></is></c></row>
        <row r="9"><c r="A9" t="inlineStr"><is><t>JC</t></is></c><c r="D9" t="inlineStr"><is><t>Repeat Forwarding</t></is></c><c r="F9" t="inlineStr"><is><t>+20 101 234 5678</t></is></c></row>
        <row r="11"><c r="A11" t="inlineStr"><is><t>WCA</t></is></c><c r="D11" t="inlineStr"><is><t>Last Forwarding</t></is></c></row>
        <row r="12"><c r="A12" t="inlineStr"><is><t>JC</t></is></c><c r="D12" t="inlineStr"><is><t>Final Forwarding</t></is></c></row>
        </sheetData></worksheet>"#;
        for (name, contents) in [
            (
                "[Content_Types].xml",
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
            ),
            (
                "xl/workbook.xml",
                r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Clients" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            ("xl/worksheets/sheet1.xml", sheet),
        ] {
            z.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(contents.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn imported_rounds_resume_from_excel_row_and_can_explicitly_replace_drafts() {
        let dir = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| h.replace(Some(dir.path().into())));
        initialize().unwrap();
        let source = dir.path().join("source.xlsx");
        example(&source);
        let mapping = workbook::Columns {
            company: 4,
            source: 1,
            member: None,
            website: None,
            header_row: Some(3),
        };
        let book = workbook::read(&source, "Clients", mapping).unwrap();
        let legacy = dir.path().join("source-开发信-V3-跟进.xlsx");
        workbook::export(
            &source,
            &legacy,
            "Clients",
            &book,
            &BTreeMap::from([
                (4, ("Existing first".into(), "First subject".into(), None)),
                (12, ("Existing later".into(), "Later subject".into(), None)),
            ]),
        )
        .unwrap();
        let id = import(&legacy, "Clients", "template", "routes", mapping).unwrap();
        let detail_before_run = detail(id, 0, "", "", 10).unwrap();
        assert_eq!(
            (
                detail_before_run.round_overview.current_round,
                detail_before_run.job.done
            ),
            (3, 2)
        );
        let first = detail_before_run.companies[0].id;
        let later = detail_before_run.companies[3].id;
        assert_eq!(rounds::history(id, later).unwrap()[0].number, 3);
        run_scope(id, 0, Some(7), Some(false)).unwrap();
        let conn = open().unwrap();
        let positions = || {
            conn.prepare("SELECT position FROM run_items WHERE job=? ORDER BY position")
                .unwrap()
                .query_map([id], |row| row.get::<_, i64>(0))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
        };
        assert_eq!(positions(), [7, 11]);
        let next = search().unwrap().unwrap();
        assert_eq!(next.name, "Lower Forwarding");
        found(SearchResult {
            id: next.id,
            revision: next.revision,
            status: "found".into(),
            note: String::new(),
            profile: Some(Profile {
                source: "WCA".into(),
                url: "https://www.wcaworld.com/directory/members/12345/".into(),
                name: next.name,
                country: String::new(),
                description: "Air freight".into(),
                services: String::new(),
                notice: String::new(),
            }),
        })
        .unwrap();
        let item = take_generation().unwrap().unwrap();
        finish_generation(
            &item,
            Ok(crate::model::Draft {
                body: "Filled gap".into(),
                subject: "New subject".into(),
            }),
        )
        .unwrap();
        assert_eq!(rounds::history(id, next.id).unwrap()[0].number, 3);
        stop(id).unwrap();

        // The repeat company appears before and after row 7. Regeneration includes it once.
        run_scope(id, 0, None, Some(true)).unwrap();
        assert_eq!(positions(), [7, 9, 11, 12]);
        pause(id).unwrap();
        run_scope(id, 0, None, Some(true)).unwrap();
        assert_eq!(positions(), [7, 9, 11, 12]);
        assert_eq!(company_detail(id, first).unwrap().body, "Existing first");
        assert_eq!(company_detail(id, later).unwrap().body, "Existing later");
        stop(id).unwrap();

        let mixed = dir.path().join("renamed.xlsx");
        workbook::export(
            &source,
            &mixed,
            "Clients",
            &book,
            &BTreeMap::from([
                (4, ("Older draft".into(), "Older subject".into(), Some(2))),
                (
                    9,
                    ("Current draft".into(), "Current subject".into(), Some(3)),
                ),
                (
                    12,
                    (
                        "Other older draft".into(),
                        "Other older subject".into(),
                        Some(2),
                    ),
                ),
            ]),
        )
        .unwrap();
        let copy = import(&mixed, "Clients", "template", "routes", mapping).unwrap();
        let imported = detail(copy, 0, "", "", 10).unwrap();
        assert_eq!(
            (imported.round_overview.current_round, imported.job.done),
            (3, 1)
        );
        let repeated = imported.companies[0].id;
        let history = rounds::history(copy, repeated).unwrap();
        assert_eq!(
            (history[0].number, history[0].body.as_str()),
            (3, "Current draft")
        );
        assert_eq!(
            (history[1].number, history[1].body.as_str()),
            (2, "Older draft")
        );
        let output = dir.path().join("round-tripped.xlsx");
        export(copy, &output).unwrap();
        let output = workbook::read(&output, "Clients", mapping).unwrap();
        assert_eq!(
            output.rows.iter().find(|r| r.num == 4).unwrap().draft_round,
            Some(3)
        );
        assert_eq!(
            output
                .rows
                .iter()
                .find(|r| r.num == 12)
                .unwrap()
                .draft_round,
            Some(2)
        );
        assert_eq!(
            output.rows.iter().find(|r| r.num == 7).unwrap().draft_round,
            None
        );
    }

    #[test]
    fn skipping_cancels_a_claim_and_blanks_all_rows_without_deleting_drafts() {
        let dir = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| h.replace(Some(dir.path().into())));
        initialize().unwrap();
        let file = dir.path().join("skip.xlsx");
        example(&file);
        let mapping = workbook::Columns {
            company: 4,
            source: 1,
            member: None,
            website: None,
            header_row: Some(3),
        };
        let id = import(&file, "Clients", "Template", "Routes", mapping).unwrap();
        run(id, 0, None).unwrap();
        let first = search().unwrap().unwrap();
        assert_eq!(first.name, "Repeat Forwarding");
        assert_eq!(set_companies_skipped(id, &[first.id], true).unwrap(), 1);
        assert!(!attempt_active(first.id, first.revision, "searching").unwrap());
        let second = search().unwrap().unwrap();
        assert_ne!(first.id, second.id);
        stop(id).unwrap();
        let connection = open().unwrap();
        connection.execute("UPDATE companies SET status='review',body='Saved body',subject='Saved subject' WHERE id=?", [first.id]).unwrap();
        rounds::record(&connection, id, first.id, true).unwrap();
        let page = detail(id, 0, "skipped", "", 10).unwrap();
        assert_eq!(page.job.skipped, 1);
        assert_eq!(page.companies[0].id, first.id);
        assert_eq!(enqueue_regeneration(id, &[first.id]).unwrap().added, 0);
        assert!(run_round(id, "failed", None).is_err());
        for (name, round) in [("all.xlsx", None), ("round.xlsx", Some(1))] {
            let output = dir.path().join(name);
            export_round(id, &output, round).unwrap();
            let book = workbook::read(&output, "Clients", mapping).unwrap();
            let rows: Vec<_> = book
                .rows
                .iter()
                .filter(|r| [4, 9].contains(&r.num))
                .collect();
            assert_eq!(rows.len(), 2);
            assert!(
                rows.iter()
                    .all(|row| row.body.is_empty() && row.subject.is_empty())
            );
        }
        assert_eq!(set_companies_skipped(id, &[first.id], false).unwrap(), 1);
        assert_eq!(company_detail(id, first.id).unwrap().body, "Saved body");
        assert_eq!(run_round(id, "failed", None).unwrap(), 1);
        assert_eq!(search().unwrap().unwrap().id, first.id);
    }

    #[test]
    fn processing_location_uses_claim_order_and_actual_list_page() {
        let dir = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| h.replace(Some(dir.path().into())));
        initialize().unwrap();
        let connection = open().unwrap();
        connection.execute("INSERT INTO jobs(id,name,sheet,fingerprint,snapshot,original,template,routes) VALUES (1,'Example','Clients','example','','','','')", []).unwrap();
        for id in 1..=22 {
            connection.execute(
                "INSERT INTO companies(id,job,company_key,name,first_row,row_count,sources,member_ids,websites) VALUES (?1,1,?2,?2,?3,1,'WCA','[]','[]')",
                params![id, format!("Company {id}"), id * 11],
            ).unwrap();
        }
        connection.execute("UPDATE companies SET status='generating',lease=unixepoch()+240,work_order=1 WHERE id=22", []).unwrap();
        connection.execute("UPDATE companies SET status='searching',lease=unixepoch()+90,work_order=2 WHERE id=12", []).unwrap();
        assert!(renew_generation(22, 0).unwrap());
        assert_eq!(
            processing_location(1, 10).unwrap(),
            Some(ProcessingLocation {
                company_id: 12,
                offset: 10
            })
        );
        connection
            .execute("UPDATE companies SET lease=0 WHERE id=12", [])
            .unwrap();
        assert_eq!(
            processing_location(1, 10).unwrap(),
            Some(ProcessingLocation {
                company_id: 22,
                offset: 20
            })
        );
        assert_eq!(processing_location(2, 10).unwrap(), None);
    }

    #[test]
    fn existing_snapshot_supplies_contacts_and_verified_risk_profile_keeps_notice() {
        let temp = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| h.replace(Some(temp.path().into())));
        initialize().unwrap();
        let source = temp.path().join("contacts.xlsx");
        example(&source);
        let map = workbook::Columns {
            company: 4,
            source: 1,
            member: None,
            website: None,
            header_row: Some(3),
        };
        let job = import(&source, "Clients", "Template", "Routes", map).unwrap();
        std::fs::remove_file(&source).unwrap();
        run(job, 1, None).unwrap();
        let task = search().unwrap().unwrap();
        assert_eq!(task.name, "Repeat Forwarding");
        assert_eq!(task.contacts.emails, ["sales@example.test"]);
        assert_eq!(task.contacts.phones, ["+20 101 234 5678"]);
        found(SearchResult {
            id: task.id,
            revision: task.revision,
            status: "found".into(),
            note: String::new(),
            profile: Some(Profile {
                source: "JC".into(),
                url: "https://www.jctrans.com/en/company/example1/".into(),
                name: task.name,
                country: String::new(),
                description: "Air freight".into(),
                services: String::new(),
                notice: "JC risk warning".into(),
            }),
        })
        .unwrap();
        let pending = take_generation().unwrap().unwrap();
        assert_eq!(pending.profile.notice, "JC risk warning");
        finish_generation(
            &pending,
            Ok(crate::model::Draft {
                body: "Draft body".into(),
                subject: "Draft subject".into(),
            }),
        )
        .unwrap();
        let company = company_detail(job, task.id).unwrap();
        assert_eq!(company.status, "done");
        assert_eq!(company.profile.unwrap().notice, "JC risk warning");
    }

    #[test]
    fn closing_desktop_stops_browser_and_preserves_resume_queue() {
        let dir = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| h.replace(Some(dir.path().into())));
        initialize().unwrap();
        let file = dir.path().join("queue.xlsx");
        example(&file);
        let mapping = workbook::Columns {
            company: 4,
            source: 1,
            member: None,
            website: None,
            header_row: Some(3),
        };
        let id = import(&file, "Clients", "template", "routes", mapping).unwrap();
        run(id, 2, None).unwrap();
        let version = crate::bridge::expected_version();
        let poll = || {
            crate::bridge::message(serde_json::json!({"kind":"poll","extensionVersion":version}))
                .unwrap()
        };
        let started = open()
            .unwrap()
            .query_row("SELECT remaining FROM jobs WHERE id=?", [id], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap();
        assert_eq!(poll()["desktopClosed"], true);
        assert_eq!(poll()["task"], serde_json::Value::Null);
        let desktop = crate::open_desktop_lock(dir.path()).unwrap();
        desktop.try_lock().unwrap();
        let lease = poll()["task"].clone();
        let company = lease["id"].as_i64().unwrap();
        let rev = lease["revision"].as_i64().unwrap();
        drop(desktop); // abrupt exit, without touching the job's status
        let pulse = crate::bridge::message(serde_json::json!({"kind":"pulse","id":company,"revision":rev,"extensionVersion":version})).unwrap();
        assert_eq!(pulse["cancel"]["id"], company);
        assert!(!attempt_active(company, rev, "searching").unwrap());
        assert_eq!(poll()["desktopClosed"], true);
        let desktop = crate::open_desktop_lock(dir.path()).unwrap();
        desktop.try_lock().unwrap();
        recover().unwrap();
        assert!(poll()["task"].is_null());
        run(id, 0, None).unwrap();
        let next = poll()["task"].clone();
        assert_eq!(next["id"], company);
        suspend("工作台已关闭").unwrap();
        assert!(poll()["task"].is_null());
        let job = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!(job.status, "paused");
        assert_eq!(job.run_note, "工作台已关闭");
        let remaining = open()
            .unwrap()
            .query_row("SELECT remaining FROM jobs WHERE id=?", [id], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap();
        assert_eq!(remaining, started);
    }

    #[test]
    fn round_history_isolated_retries_and_deletion_keep_latest_exports_correct() {
        let dir = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| h.replace(Some(dir.path().into())));
        initialize().unwrap();
        let file = dir.path().join("versions.xlsx");
        example(&file);
        let map = workbook::Columns {
            company: 4,
            source: 1,
            member: None,
            website: None,
            header_row: Some(3),
        };
        let id = import(&file, "Clients", "initial reference", "routes", map).unwrap();
        let profile = Profile {
            source: "JC".into(),
            url: "https://www.jctrans.com/en/company/example1/".into(),
            name: "Example".into(),
            country: "Egypt".into(),
            description: "Air freight".into(),
            services: String::new(),
            notice: String::new(),
        };
        let c = open().unwrap();
        c.execute(
            "UPDATE companies SET profile=?2,status='ready' WHERE job=?1",
            params![id, serde_json::to_string(&profile).unwrap()],
        )
        .unwrap();
        rounds::set_template(
            id,
            crate::writing::Template {
                name: "First.docx".into(),
                text: "first reference".into(),
            },
        )
        .unwrap();
        run(id, 1, None).unwrap();
        let first = take_generation().unwrap().unwrap();
        assert_eq!(first.template, "first reference");
        let company = first.id;
        let draft = |tag: &str| crate::model::Draft {
            body: format!("{tag} body"),
            subject: format!("{tag} subject"),
        };
        finish_generation(&first, Ok(draft("V1 original"))).unwrap();
        rounds::set_template(
            id,
            crate::writing::Template {
                name: "Next.docx".into(),
                text: "next reference".into(),
            },
        )
        .unwrap();
        let custom = crate::writing::Rules {
            sender: "Ada".into(),
            company: "Custom Logistics".into(),
            clients_required: false,
            website_required: false,
            ..Default::default()
        };
        rounds::set_rules(id, custom.clone()).unwrap();
        assert_eq!(
            rounds::setup(id, Some(1)).unwrap().template.text,
            "first reference"
        );
        assert_eq!(rounds::setup(id, None).unwrap().rules.sender, "Ada");
        let all = run_round(id, "all", None).unwrap();
        let first = take_generation().unwrap().unwrap();
        assert_eq!(first.id, company);
        assert_eq!(first.rules.sender, "Zeya");
        finish_generation(&first, Err(crate::model::issue("retry failed", false))).unwrap();
        while let Some(g) = take_generation().unwrap() {
            finish_generation(&g, Ok(draft(&format!("V1 {}", g.id)))).unwrap();
        }
        assert!(company_detail(id, company).unwrap().round_failed);
        assert_eq!(
            company_detail(id, company).unwrap().body,
            "V1 original body"
        );
        assert_eq!(rounds::overview(id).unwrap().rounds[0].failed, 1);
        assert_eq!(run_round(id, "failed", None).unwrap(), 1);
        let retried = take_generation().unwrap().unwrap();
        assert_eq!(retried.id, company);
        finish_generation(&retried, Ok(draft("V1 replacement"))).unwrap();
        assert!(take_generation().unwrap().is_none());
        assert_eq!(rounds::history(id, company).unwrap().len(), 1);
        assert!(run_round(id, "failed", None).is_err());
        assert_eq!(
            run_round(
                id,
                "next",
                Some(rounds::Next {
                    title: "圣诞跟进".into(),
                    requirement: "加一句节日问候".into()
                })
            )
            .unwrap(),
            all
        );
        assert_eq!(rounds::overview(id).unwrap().current_round, 2);
        assert!(company_detail(id, company).unwrap().body.is_empty());
        assert_eq!(company_detail(id, company).unwrap().prior_round, Some(1));
        assert_eq!(
            detail_round(id, 0, "done", "", 25, Some(1))
                .unwrap()
                .matched,
            all as i64
        );
        let first = take_generation().unwrap().unwrap();
        assert_eq!(first.rules, custom);
        assert_eq!(first.template, "next reference");
        assert_eq!(first.requirement, "加一句节日问候");
        assert_eq!(first.prior_drafts[0].0, "V1 replacement body");
        finish_generation(&first, Ok(draft("V2 generated"))).unwrap();
        let failed = take_generation().unwrap().unwrap();
        finish_generation(&failed, Err(crate::model::issue("V2 failed", false))).unwrap();
        stop(id).unwrap();
        // A late callback cannot replace current-round history or its cache.
        finish_generation(&first, Ok(draft("late callback"))).unwrap();
        assert_eq!(
            rounds::history(id, company).unwrap()[0].body,
            "V2 generated body"
        );
        let exact = dir.path().join("round2.xlsx");
        export_round(id, &exact, Some(2)).unwrap();
        let book = workbook::read(&exact, "Clients", map).unwrap();
        assert_eq!(
            book.rows
                .iter()
                .find(|r| r.name == "Repeat Forwarding")
                .unwrap()
                .body,
            "V2 generated body"
        );
        assert!(
            book.rows
                .iter()
                .filter(|r| r.name != "Repeat Forwarding")
                .all(|r| r.body.is_empty() && r.subject.is_empty())
        );
        let latest = dir.path().join("latest.xlsx");
        export_round(id, &latest, None).unwrap();
        assert!(
            workbook::read(&latest, "Clients", map)
                .unwrap()
                .rows
                .iter()
                .all(|r| !r.body.is_empty())
        );
        assert!(rounds::delete_history(id, Some(2), None).is_err());
        assert_eq!(
            rounds::delete_history(id, Some(1), Some(company)).unwrap(),
            1
        );
        initialize().unwrap();
        assert_eq!(rounds::history(id, company).unwrap().len(), 1);
        assert_eq!(rounds::delete_history(id, None, None).unwrap(), 1);
        assert!(detail_round(id, 0, "", "", 25, Some(1)).is_err());
        assert!(export_round(id, &latest, Some(1)).is_err());
        assert_eq!(
            run_round(
                id,
                "next",
                Some(rounds::Next {
                    title: "新主题".into(),
                    requirement: String::new()
                })
            )
            .unwrap(),
            all
        );
        assert_eq!(rounds::overview(id).unwrap().current_round, 3);
        assert_eq!(rounds::history(id, company).unwrap().len(), 1);
        // Upgrading an old database builds V1 exactly once without altering drafts.
        stop(id).unwrap();
        c.execute("UPDATE companies SET body='Legacy body',subject='Legacy subject',status='done' WHERE id=?",[company]).unwrap();
        c.execute_batch(
            "DROP TABLE company_drafts; DROP TABLE draft_rounds; DROP TABLE writing_settings;",
        )
        .unwrap();
        initialize().unwrap();
        assert_eq!(rounds::overview(id).unwrap().current_round, 1);
        assert_eq!(rounds::history(id, company).unwrap()[0].body, "Legacy body");
        assert_eq!(company_detail(id, company).unwrap().body, "Legacy body");
        assert!(serde_json::to_value(detail(id,0,"","",25).unwrap()).unwrap()["roundOverview"]["rounds"].is_array());
        initialize().unwrap();
        assert_eq!(rounds::overview(id).unwrap().rounds.len(), 1);
    }

    #[test]
    fn custom_sheet_scopes_and_regeneration_keep_complete_drafts() {
        let d = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| h.replace(Some(d.path().into())));
        let file = d.path().join("custom.xlsx");
        example(&file);
        let mapping = workbook::Columns {
            company: 4,
            source: 1,
            member: None,
            website: None,
            header_row: Some(3),
        };
        let preview =
            serde_json::to_value(workbook::preview(&file, "Clients", mapping).unwrap()).unwrap();
        assert_eq!(
            (
                preview["headerRow"].as_u64(),
                preview["rows"][1]["number"].as_u64()
            ),
            (Some(3), Some(7))
        );
        assert_eq!(preview["rows"][1]["source"], "WCA");
        assert_eq!(preview["warning"], "");
        assert!(
            !workbook::read(
                &file,
                "Clients",
                workbook::Columns {
                    source: 4,
                    ..mapping
                }
            )
            .is_ok()
        );
        initialize().unwrap();
        let id = import(&file, "Clients", "template", "routes", mapping).unwrap();
        let other = import(
            &file,
            "Clients",
            "template",
            "routes",
            workbook::Columns {
                member: Some(2),
                ..mapping
            },
        )
        .unwrap();
        assert_ne!(id, other);
        assert_eq!(detail(id, 0, "", "", 25).unwrap().job.first_data_row, 4);
        assert!(run(id, 0, Some(3)).is_err());
        run(id, 0, Some(8)).unwrap();
        let legacy_can_claim: bool = open()
            .unwrap()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM jobs WHERE status='running')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!legacy_can_claim);
        let start = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (start.run_total, start.next_row, start.start_row),
            (3, 9, 8)
        );
        let repeat = search().unwrap().unwrap();
        assert_eq!(
            (repeat.name.as_str(), repeat.source.as_str()),
            ("Repeat Forwarding", "JC")
        );
        found(SearchResult {
            id: repeat.id,
            revision: repeat.revision,
            status: "found".into(),
            note: String::new(),
            profile: Some(Profile {
                source: "JC".into(),
                url: "https://www.jctrans.com/en/company/demo/".into(),
                name: repeat.name,
                country: "Kenya".into(),
                description: "Air Freight".into(),
                services: String::new(),
                notice: String::new(),
            }),
        })
        .unwrap();
        let old = take_generation().unwrap().unwrap();
        let draft = |body: &str| crate::model::Draft {
            body: body.into(),
            subject: format!("{body} title"),
        };
        finish_generation(&old, Ok(draft("Old draft"))).unwrap();
        let second = search().unwrap().unwrap();
        assert_eq!(second.name, "Last Forwarding");
        recover().unwrap();
        run(id, 0, None).unwrap();
        let after = search().unwrap().unwrap();
        assert_eq!(after.id, second.id);
        assert_eq!(detail(id, 0, "", "", 25).unwrap().job.run_done, 1);
        found(SearchResult {
            id: after.id,
            revision: after.revision,
            status: "missing".into(),
            note: "WCA no match".into(),
            profile: None,
        })
        .unwrap();
        let last = search().unwrap().unwrap();
        assert_eq!(last.name, "Final Forwarding");
        found(SearchResult {
            id: last.id,
            revision: last.revision,
            status: "missing".into(),
            note: "JC no match".into(),
            profile: None,
        })
        .unwrap();
        let complete = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (
                complete.run_done,
                complete.run_failures,
                complete.status.as_str()
            ),
            (3, 2, "paused")
        );
        assert!(search().unwrap().is_none());
        enqueue_regeneration(id, &[repeat.id]).unwrap();
        assert!(search().unwrap().is_none());
        let change = take_generation().unwrap().unwrap();
        let target = d.path().join("with-old.xlsx");
        export(id, &target).unwrap();
        let exported = workbook::read(&target, "Clients", mapping).unwrap();
        assert_eq!(
            exported
                .rows
                .iter()
                .filter(|r| r.body == "Old draft")
                .map(|r| r.num)
                .collect::<Vec<_>>(),
            vec![4, 9]
        );
        finish_generation(
            &change,
            Err(crate::model::issue("failed validation", false)),
        )
        .unwrap();
        assert_eq!(company_detail(id, repeat.id).unwrap().body, "Old draft");
        assert!(
            company_detail(id, repeat.id)
                .unwrap()
                .note
                .contains("保留原稿")
        );
        assert_eq!(detail(id, 0, "", "", 25).unwrap().job.run_failures, 1);
        assert!(search().unwrap().is_none() && take_generation().unwrap().is_none());
        regenerate_all(id).unwrap();
        let all = detail(id, 0, "", "", 25).unwrap().job;
        assert_eq!((all.run_total, all.next_row), (4, 4));
        let change = take_generation().unwrap().unwrap();
        finish_generation(&change, Ok(draft("New draft"))).unwrap();
        assert_eq!(
            company_detail(id, repeat.id).unwrap().subject,
            "New draft title"
        );
        let lower = search().unwrap().unwrap();
        assert_eq!(lower.name, "Lower Forwarding");
        stop(id).unwrap();
        run(id, 0, Some(0)).unwrap();
        let normal = search().unwrap().unwrap();
        assert_eq!(normal.id, lower.id);
        assert_eq!(company_detail(id, repeat.id).unwrap().body, "New draft");
    }

    #[test]
    fn trial_stops_at_twenty_with_concurrent_work_and_waiting_regeneration() {
        let d = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| h.replace(Some(d.path().into())));
        let file = d.path().join("trial.xlsx");
        example(&file);
        let mapping = workbook::Columns {
            company: 4,
            source: 1,
            member: None,
            website: None,
            header_row: Some(3),
        };
        initialize().unwrap();
        assert_eq!(concurrency().unwrap(), 1);
        assert!(set_concurrency(0).is_err() && set_concurrency(MAX_CONCURRENCY + 1).is_err());
        set_concurrency(3).unwrap();
        let job = import(&file, "Clients", "template", "routes", mapping).unwrap();
        let other = import(&file, "Clients", "different template", "routes", mapping).unwrap();
        let other_id = detail(other, 0, "", "", 10).unwrap().companies[0].id;
        let mut db = open().unwrap();
        let tx = db.transaction().unwrap();
        tx.execute("DELETE FROM rows WHERE job=?", [job]).unwrap();
        tx.execute("DELETE FROM companies WHERE job=?", [job])
            .unwrap();
        let mut ids = Vec::new();
        for i in 0..24 {
            let name = format!("Company {i:02}");
            let profile = (i > 0).then(|| {
                serde_json::to_string(&Profile {
                    source: "JC".into(),
                    url: "https://www.jctrans.com/en/company/demo/".into(),
                    name: name.clone(),
                    country: "Kenya".into(),
                    description: "Air Freight".into(),
                    services: String::new(),
                    notice: String::new(),
                })
                .unwrap()
            });
            tx.execute("INSERT INTO companies(job,company_key,name,first_row,row_count,sources,member_ids,websites,status,profile) VALUES(?1,?2,?2,?3,1,'JC,WCA','[]','[]',?4,?5)",params![job,name,i+10,if profile.is_some(){"ready"}else{"pending"},profile]).unwrap();
            let id = tx.last_insert_rowid();
            ids.push(id);
            tx.execute("INSERT INTO rows VALUES(?,?,?)", params![job, i + 10, id])
                .unwrap();
        }
        tx.commit().unwrap();
        drop(db);
        let page = detail(job, 100000, "", "", 10).unwrap();
        assert_eq!(
            (page.matched, page.offset, page.companies.len()),
            (24, 20, 4)
        );
        assert_eq!(page.companies[0].id, ids[20]);
        run(job, 20, None).unwrap();
        let initial = detail(job, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (
                initial.run_total,
                initial.run_done,
                initial.run_mode.as_str()
            ),
            (20, 0, "trial")
        );
        assert!(enqueue_regeneration(job, &[ids[23], other_id]).is_err());
        let staged = enqueue_regeneration(job, &[ids[22], ids[20], ids[22]]).unwrap();
        assert_eq!((staged.added, staged.started), (2, false));
        assert_eq!(
            enqueue_regeneration(job, &[ids[20], ids[21]])
                .unwrap()
                .added,
            1
        );
        assert!(company_detail(job, ids[21]).unwrap().queued);
        let jc = search().unwrap().unwrap();
        assert_eq!((jc.id, jc.source.as_str()), (ids[0], "JC"));
        let first = take_generation().unwrap().unwrap();
        let second = take_generation().unwrap().unwrap();
        assert_eq!((first.id, second.id), (ids[1], ids[2]));
        assert!(search().unwrap().is_none() && take_generation().unwrap().is_none());
        set_concurrency(2).unwrap();
        let draft = || crate::model::Draft {
            body: "A complete draft".into(),
            subject: "A complete title".into(),
        };
        finish_generation(&second, Ok(draft())).unwrap();
        assert!(take_generation().unwrap().is_none());
        finish_generation(&first, Err(crate::model::issue("draft format", false))).unwrap();
        let report = |task: Search| {
            found(SearchResult {
                id: task.id,
                revision: task.revision,
                status: "missing".into(),
                note: String::new(),
                profile: None,
            })
            .unwrap()
        };
        report(jc);
        assert_eq!(detail(job, 0, "", "", 25).unwrap().job.run_done, 2);
        let wca = search().unwrap().unwrap();
        assert_eq!((wca.id, wca.source.as_str()), (ids[0], "WCA"));
        report(wca);
        let claimed = take_generation().unwrap().unwrap();
        assert_eq!(claimed.id, ids[3]);
        pause(job).unwrap();
        assert!(take_generation().unwrap().is_none());
        recover().unwrap();
        run(job, 0, None).unwrap();
        let active = detail(job, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (active.run_total, active.run_done, active.regen_queued),
            (20, 3, 3)
        );
        let resumed = take_generation().unwrap().unwrap();
        assert_eq!(resumed.id, claimed.id);
        finish_generation(&claimed, Ok(draft())).unwrap();
        assert_eq!(detail(job, 0, "", "", 25).unwrap().job.run_done, 3);
        finish_generation(&resumed, Ok(draft())).unwrap();
        for &expected in &ids[4..20] {
            let item = take_generation().unwrap().unwrap();
            assert_eq!(item.id, expected);
            finish_generation(&item, Ok(draft())).unwrap();
        }
        let stopped = detail(job, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (
                stopped.status.as_str(),
                stopped.run_done,
                stopped.run_total,
                stopped.run_failures,
                stopped.regen_queued
            ),
            ("paused", 20, 20, 2, 3)
        );
        assert!(stopped.run_note.contains("试跑已完成"));
        assert!(search().unwrap().is_none() && take_generation().unwrap().is_none());
        assert_eq!(company_detail(job, ids[20]).unwrap().status, "ready");
        run_queued(job).unwrap();
        for index in [20, 22, 21] {
            let item = take_generation().unwrap().unwrap();
            assert_eq!(item.id, ids[index]);
            finish_generation(&item, Ok(draft())).unwrap();
        }
        assert!(take_generation().unwrap().is_none());
        run(job, 0, Some(33)).unwrap();
        assert_eq!(enqueue_regeneration(job, &[ids[2]]).unwrap().added, 1);
        let final_new = take_generation().unwrap().unwrap();
        assert_eq!(final_new.id, ids[23]);
        finish_generation(&final_new, Ok(draft())).unwrap();
        let promoted = take_generation().unwrap().unwrap();
        assert_eq!(promoted.id, ids[2]);
        finish_generation(&promoted, Ok(draft())).unwrap();
        assert!(take_generation().unwrap().is_none());
        run(job, 0, Some(0)).unwrap();
        pause(job).unwrap();
        assert!(!enqueue_regeneration(job, &[ids[3]]).unwrap().started);
        run_queued(job).unwrap();
        let priority = take_generation().unwrap().unwrap();
        assert_eq!(priority.id, ids[3]);
        finish_generation(&priority, Ok(draft())).unwrap();
        run(job, 0, None).unwrap();
        assert_eq!(take_generation().unwrap().unwrap().id, ids[1]);
    }

    #[test]
    fn lookup_pause_protection_is_configurable_during_a_run() {
        let d = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| h.replace(Some(d.path().into())));
        let file = d.path().join("lookups.xlsx");
        example(&file);
        initialize().unwrap();
        let defaults = lookup_protection().unwrap();
        assert!(defaults.enabled);
        assert_eq!(defaults.threshold, 3);
        assert!(set_lookup_protection(true, 0).is_err());
        assert!(set_lookup_protection(true, 1000).is_err());
        set_lookup_protection(true, 2).unwrap();
        initialize().unwrap();
        assert_eq!(lookup_protection().unwrap().threshold, 2);
        let job = import(
            &file,
            "Clients",
            "template",
            "routes",
            workbook::Columns {
                company: 4,
                source: 1,
                member: None,
                website: None,
                header_row: Some(3),
            },
        )
        .unwrap();
        open()
            .unwrap()
            .execute("UPDATE companies SET sources='WCA' WHERE job=?", [job])
            .unwrap();
        let respond = |status: &str, note: &str| {
            let attempt = search().unwrap().unwrap();
            found(SearchResult {
                id: attempt.id,
                revision: attempt.revision,
                status: status.into(),
                note: note.into(),
                profile: None,
            })
            .unwrap();
        };
        let state = || detail(job, 0, "", "", 25).unwrap().job;

        run(job, 0, None).unwrap();
        respond("technical", "Could not read the WCA form");
        assert_eq!(state().status, "running");
        set_lookup_protection(false, 2).unwrap();
        assert!(!lookup_protection().unwrap().enabled);
        for _ in 0..2 {
            respond("technical", "Could not read the WCA form");
        }
        assert_eq!((state().status.as_str(), state().review), ("running", 3));
        let streaks: usize = open()
            .unwrap()
            .query_row("SELECT count(*) FROM lookup_health", [], |r| r.get(0))
            .unwrap();
        assert_eq!(streaks, 0);
        respond("pause", "Sign in required");
        assert_eq!(state().status, "paused");
        assert!(state().run_note.contains("Sign in required"));

        set_lookup_protection(true, 2).unwrap();
        assert_eq!(retry_review_and_continue(job).unwrap(), 3);
        respond("technical", "Could not read the WCA form");
        assert_eq!(state().status, "running");
        // Saving the same settings must not discard the first failure.
        set_lookup_protection(true, 2).unwrap();
        respond("technical", "Could not read the WCA form");
        let paused = state();
        assert_eq!((paused.status.as_str(), paused.run_done), ("paused", 1));
        assert!(paused.run_note.contains("WCA 连续 2 家"));
        assert!(search().unwrap().is_none());
    }

    #[test]
    fn review_retry_precedes_new_work_and_three_site_failures_pause() {
        let d = tempfile::tempdir().unwrap();
        crate::TEST_HOME.with(|h| h.replace(Some(d.path().into())));
        let file = d.path().join("review.xlsx");
        example(&file);
        let cols = workbook::Columns {
            company: 4,
            source: 1,
            member: None,
            website: None,
            header_row: Some(3),
        };
        initialize().unwrap();
        set_concurrency(5).unwrap();
        let job = import(&file, "Clients", "template", "routes", cols).unwrap();
        let ids = detail(job, 0, "", "", 25)
            .unwrap()
            .companies
            .into_iter()
            .map(|c| c.id)
            .collect::<Vec<_>>();
        let conn = open().unwrap();
        // Leave the first row untouched, but give it usable data: it must not
        // consume a free generation slot until all three reviews are attempted.
        let p = Profile {
            source: "WCA".into(),
            url: "https://www.wcaworld.com/directory/members/123/".into(),
            name: "Repeat Forwarding".into(),
            country: "Kenya".into(),
            description: "Air freight".into(),
            services: String::new(),
            notice: String::new(),
        };
        conn.execute(
            "UPDATE companies SET status='ready',profile=? WHERE id=?",
            params![serde_json::to_string(&p).unwrap(), ids[0]],
        )
        .unwrap();
        conn.execute("UPDATE companies SET status='review', sources='WCA',note='WCA old error' WHERE job=? AND id<>?",params![job,ids[0]]).unwrap();
        assert_eq!(retry_review_and_continue(job).unwrap(), 3);
        assert_eq!(detail(job, 0, "", "", 25).unwrap().job.run_total, 4);
        assert!(take_generation().unwrap().is_none());
        for &id in &ids[1..] {
            let attempt = search().unwrap().unwrap();
            assert_eq!((attempt.id, attempt.source.as_str()), (id, "WCA"));
            found(SearchResult {
                id,
                revision: attempt.revision,
                status: "technical".into(),
                note: "Could not read the WCA form".into(),
                profile: None,
            })
            .unwrap();
        }
        let paused = detail(job, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (paused.status.as_str(), paused.run_done, paused.review),
            ("paused", 2, 2)
        );
        assert!(paused.run_note.contains("连续 3 家"));
        assert_eq!(company_detail(job, ids[3]).unwrap().status, "pending");
        assert!(take_generation().unwrap().is_none() && search().unwrap().is_none());
        recover().unwrap();
        run(job, 0, None).unwrap();
        let third = search().unwrap().unwrap();
        assert_eq!(third.id, ids[3]);
        found(SearchResult {
            id: third.id,
            revision: third.revision,
            status: "missing".into(),
            note: "WCA explicit no result".into(),
            profile: None,
        })
        .unwrap();
        let new_work = take_generation().unwrap().unwrap();
        assert_eq!(new_work.id, ids[0]);
        finish_generation(
            &new_work,
            Ok(crate::model::Draft {
                body: "Original queue continued".into(),
                subject: "Test subject".into(),
            }),
        )
        .unwrap();
        let done = detail(job, 0, "", "", 25).unwrap().job;
        assert_eq!(
            (done.run_done, done.run_failures, done.status.as_str()),
            (4, 3, "review")
        );
        assert!(take_generation().unwrap().is_none() && search().unwrap().is_none());
    }
}
