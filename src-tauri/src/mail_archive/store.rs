use super::pg::{self, Connection, Private, ident, sql_text};
use super::{Archive, Report, set_progress};
use crate::{Result, err};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::Stdio,
};

const PYTHON: &str = include_str!("../../mail_archive/parse_eml.py");
const COLUMNS: &str = "message_id,fingerprint,subject,sender,recipients,cc,date_text,sent_at,body,attachments,received_ip,originating_ip,file_name";
const SCHEMA: &str = "CREATE SCHEMA chimon_mail;
CREATE TABLE chimon_mail.messages (
 id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
 message_id text NOT NULL, fingerprint text NOT NULL, subject text NOT NULL, sender text NOT NULL,
 recipients text NOT NULL, cc text NOT NULL, date_text text NOT NULL, sent_at bigint, body text NOT NULL,
 attachments text NOT NULL, received_ip text NOT NULL, originating_ip text NOT NULL, file_name text NOT NULL
);
CREATE UNIQUE INDEX mail_message_id ON chimon_mail.messages(message_id) WHERE message_id <> '';
CREATE UNIQUE INDEX mail_fingerprint ON chimon_mail.messages(fingerprint) WHERE fingerprint <> '';";
const LEGACY: &str = "CREATE TABLE public.email_list (
 id bigint PRIMARY KEY, msg_id text, dedup_key text, subject text, from_user text, cc text, to_user text,
 content text, sendtime text, files text, received_ip text, originating_ip text, url text
);";

pub(super) fn create_schema(db: &Connection) -> Result<()> {
    if db
        .query("SELECT to_regclass('chimon_mail.messages') IS NOT NULL;")?
        .trim()
        == "f"
    {
        db.query(&format!("BEGIN; SELECT pg_advisory_xact_lock(383822,617796);
DO $archive_setup$ BEGIN IF to_regclass('chimon_mail.messages') IS NULL THEN {SCHEMA} END IF; END $archive_setup$; COMMIT;"))?;
    }
    db.query(&format!(
        "SELECT id,{COLUMNS} FROM chimon_mail.messages LIMIT 0;"
    ))?;
    Ok(())
}

pub(super) fn db_info(db: &Connection) -> Result<Value> {
    let info = db.query("SELECT json_build_object('database',current_database(),'version',current_setting('server_version'),
      'writable',has_table_privilege('chimon_mail.messages','INSERT'),
      'legacy',to_regclass('public.email_list') IS NOT NULL AND coalesce(has_table_privilege(to_regclass('public.email_list'),'SELECT'),false));")?;
    serde_json::from_str(info.trim()).map_err(err)
}

fn insert(db: &Connection, rows: &[Value]) -> Result<u64> {
    if rows.is_empty() {
        return Ok(0);
    }
    let data = sql_text(&serde_json::to_string(rows).map_err(err)?);
    db.query(&format!(
        "WITH imported AS (INSERT INTO chimon_mail.messages({COLUMNS})
        SELECT {COLUMNS} FROM jsonb_populate_recordset(NULL::chimon_mail.messages, ({data})::jsonb)
        ON CONFLICT DO NOTHING RETURNING 1) SELECT count(*) FROM imported;"
    ))?
    .trim()
    .parse()
    .map_err(err)
}

fn filename(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

fn files(selected: Vec<PathBuf>, report: &mut Report) -> Result<Vec<PathBuf>> {
    if selected.is_empty() || selected.iter().any(|p| !p.is_absolute()) {
        return Err("请选择 EML 文件或文件夹。".into());
    }
    let mut found = BTreeSet::new();
    let mut pending = selected;
    while let Some(path) = pending.pop() {
        match fs::symlink_metadata(&path) {
            Ok(meta) if is_link(&meta) => continue,
            Ok(meta) if meta.is_dir() => match fs::read_dir(&path) {
                Ok(entries) => {
                    for entry in entries {
                        match entry {
                            Ok(entry) => pending.push(entry.path()),
                            Err(_) => report.failure(filename(&path), "有目录项无法读取".into()),
                        }
                    }
                }
                Err(_) => report.failure(filename(&path), "文件夹无法读取".into()),
            },
            Ok(meta)
                if meta.is_file()
                    && path
                        .extension()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case("eml")) =>
            {
                found.insert(path);
            }
            Err(_) => report.failure(filename(&path), "文件不存在或无法访问".into()),
            _ => (),
        }
    }
    Ok(found.into_iter().collect())
}

pub(super) fn import_eml(
    state: &Archive,
    db: &Connection,
    resource: Option<&Path>,
    paths: Vec<PathBuf>,
) -> Result<Report> {
    let mut report = Report::default();
    set_progress(state, &report)?;
    let paths = files(paths, &mut report)?;
    report.processed = report.failed;
    report.total = paths.len() as u64 + report.failed;
    set_progress(state, &report)?;
    if paths.is_empty() {
        return Ok(report);
    }
    let bundled = resource.map(|p| p.join("python-runtime/python.exe"));
    #[cfg(not(debug_assertions))]
    if bundled.as_ref().is_none_or(|path| !path.is_file()) {
        return Err("安装包缺少邮件解析组件，请重新安装完整的工作台。".into());
    }
    let python = crate::jc_local::interpreter(bundled)?;
    let mut child = pg::hidden(python)
        .args(["-I", "-B", "-c", PYTHON])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    let result = (|| {
        let mut input = child.stdin.take().ok_or("无法启动邮件解析。")?;
        let mut output = BufReader::new(child.stdout.take().ok_or("无法读取邮件解析结果。")?);
        let mut line = String::new();
        let mut rows = Vec::new();
        let mut size = 0;
        for (index, path) in paths.iter().enumerate() {
            serde_json::to_writer(&mut input, path).map_err(err)?;
            writeln!(input).map_err(err)?;
            input.flush().map_err(err)?;
            line.clear();
            if output.read_line(&mut line).map_err(err)? == 0 {
                return Err("邮件解析提前结束。可重新导入，已保存的邮件会自动跳过。".into());
            }
            let mail: Value = serde_json::from_str(&line).map_err(err)?;
            if let Some(record) = mail.get("mail") {
                rows.push(record.clone());
                size += line.len();
            } else {
                report.failure(
                    filename(path),
                    mail["error"].as_str().unwrap_or("邮件无法解析").into(),
                );
            }
            if index % 24 == 23 || index + 1 == paths.len() || size >= 2_000_000 {
                let added = insert(db, &rows)?;
                report.added += added;
                report.duplicate += rows.len() as u64 - added;
                report.processed = index as u64 + 1 + (report.total - paths.len() as u64);
                set_progress(state, &report)?;
                rows.clear();
                size = 0;
            }
        }
        drop(input);
        Ok(report)
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    result
}

pub(super) fn query_list(db: &Connection, keyword: &str, offset: u32) -> Result<Value> {
    if keyword.len() > 1024 || keyword.contains('\0') {
        return Err("搜索内容过长或包含无效字符。".into());
    }
    let filter = if keyword.trim().is_empty() {
        "true".into()
    } else {
        format!(
            "strpos(lower(concat_ws(' ',subject,sender,recipients,cc,body,attachments)), lower({}))>0",
            sql_text(keyword.trim())
        )
    };
    let value = db.query(&format!("SELECT json_build_object('total',(SELECT count(*) FROM chimon_mail.messages WHERE {filter}),
        'rows',COALESCE((SELECT json_agg(p) FROM (SELECT id::text,subject,sender,date_text,attachments FROM chimon_mail.messages
        WHERE {filter} ORDER BY sent_at DESC NULLS LAST,id DESC OFFSET {offset} LIMIT 25) p),'[]'::json));"))?;
    serde_json::from_str(value.trim()).map_err(err)
}

pub(super) fn detail(db: &Connection, id: &str) -> Result<Value> {
    let id: i64 = id.parse().map_err(|_| "邮件编号无效。")?;
    let row = db.query(&format!("SELECT to_jsonb(m)||jsonb_build_object('id',id::text) FROM chimon_mail.messages m WHERE id={id};"))?;
    if row.trim().is_empty() {
        return Err("这封邮件不在当前归档中。".into());
    }
    serde_json::from_str(row.trim()).map_err(err)
}

pub(super) fn transfer(
    state: &Archive,
    source: &Connection,
    destination: &Connection,
    legacy: bool,
) -> Result<Report> {
    let table = if legacy {
        "public.email_list"
    } else {
        "chimon_mail.messages"
    };
    let total = source
        .query(&format!("SELECT count(*) FROM {table};"))?
        .trim()
        .parse()
        .map_err(err)?;
    let mut report = Report {
        total,
        ..Report::default()
    };
    set_progress(state, &report)?;
    let mut last = i64::MIN;
    loop {
        let payload = if legacy {
            "jsonb_build_object('message_id',CASE WHEN octet_length(btrim(m->>'msg_id')) <= 1024 THEN btrim(m->>'msg_id') ELSE '' END,'fingerprint','legacy-'||md5((m-'id'-'dedup_key')::text),
            'subject',coalesce(m->>'subject',''),'sender',coalesce(m->>'from_user',''),'recipients',coalesce(m->>'to_user',''),
            'cc',coalesce(m->>'cc',''),'date_text',coalesce(m->>'sendtime',''),'sent_at',NULL,'body',coalesce(m->>'content',''),
            'attachments',coalesce(m->>'files',''),'received_ip',coalesce(m->>'received_ip',''),'originating_ip',coalesce(m->>'originating_ip',''),
            'file_name',regexp_replace(coalesce(m->>'url',''), '^.*[/\\\\]', ''))"
        } else {
            "m-'id'"
        };
        let data = source.query(&format!("SELECT json_build_object('id',s.id,'mail',{payload}) FROM
            (SELECT id,to_jsonb(t) m FROM {table} t WHERE id>{last} ORDER BY id LIMIT 24) s ORDER BY s.id;"))?;
        if data.trim().is_empty() {
            break;
        }
        let mut rows = Vec::new();
        for line in data.lines() {
            let row: Value = serde_json::from_str(line).map_err(err)?;
            rows.push(row.get("mail").ok_or("备份中缺少邮件字段。")?.clone());
            last = row["id"].as_i64().ok_or("备份中的邮件编号无效。")?;
        }
        let added = insert(destination, &rows)?;
        report.added += added;
        report.duplicate += rows.len() as u64 - added;
        report.processed += rows.len() as u64;
        set_progress(state, &report)?;
    }
    Ok(report)
}

pub(super) fn backup(db: &Connection, path: &Path) -> Result<()> {
    if !path.is_absolute() || path.exists() {
        return Err("请选择一个尚不存在的备份文件位置。".into());
    }
    let parent = path.parent().ok_or("备份位置无效。")?;
    let tmp = tempfile::NamedTempFile::new_in(parent)
        .map_err(err)?
        .into_temp_path();
    let output = db
        .cmd("pg_dump.exe")
        .args([
            "-Fc",
            "--no-owner",
            "--no-privileges",
            "--table=chimon_mail.messages",
            "-d",
            &db.profile.database,
            "-f",
        ])
        .arg(&tmp)
        .output()
        .map_err(err)?;
    db.result(output, "无法生成 PostgreSQL 备份")?;
    tmp.persist_noclobber(path).map_err(err)?;
    Ok(())
}

pub(super) fn restore(
    state: &Archive,
    private: &Private,
    target: &Connection,
    path: &Path,
) -> Result<Report> {
    if !path.is_absolute() || !path.is_file() {
        return Err("请选择有效的 PostgreSQL 备份文件。".into());
    }
    let output = private
        .app
        .cmd("pg_restore.exe")
        .arg("--list")
        .arg(path)
        .output()
        .map_err(err)?;
    let toc = private
        .app
        .result(output, "无法读取备份。请选择 pg_dump -Fc 生成的文件")?;
    let legacy = !toc
        .lines()
        .any(|line| line.contains(" TABLE DATA chimon_mail messages "));
    if legacy
        && !toc
            .lines()
            .any(|line| line.contains(" TABLE DATA public email_list "))
    {
        return Err("该备份没有平台邮件表，也没有旧脚本使用的 public.email_list 表。".into());
    }
    let name = format!("chimon_mail_stage_{}", &pg::random()?[..16]);
    private.admin.query(&format!(
        "CREATE DATABASE {} OWNER {} TEMPLATE template0;",
        ident(&name),
        ident(pg::OWNER)
    ))?;
    let staged = private.app.database(&name);
    let result = (|| {
        if legacy {
            staged.query(LEGACY)?;
        } else {
            // Backup identity values are accepted only by the staging database.
            staged.query(&SCHEMA.replace(
                "GENERATED ALWAYS AS IDENTITY",
                "GENERATED BY DEFAULT AS IDENTITY",
            ))?;
        }
        let (schema, table) = if legacy {
            ("public", "email_list")
        } else {
            ("chimon_mail", "messages")
        };
        let output = staged
            .cmd("pg_restore.exe")
            .args([
                "--data-only",
                "--no-owner",
                "--no-privileges",
                "--single-transaction",
                "--schema",
                schema,
                "--table",
                table,
                "--dbname",
                &name,
            ])
            .arg(path)
            .output()
            .map_err(err)?;
        staged.result(output, "备份的邮件数据无法读入临时库")?;
        transfer(state, &staged, target, legacy)
    })();
    let removed = private
        .admin
        .query(&format!("DROP DATABASE {};", ident(&name)));
    result.and_then(|report| removed.map(|_| report))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "starts a fresh loopback PostgreSQL cluster; needs pg_ctl and Python in dev PATH"]
    fn private_postgres_import_search_backup_and_legacy_merge() {
        let fixtures = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let bins = pg::Bins::find(None).unwrap();
        let admin_pw = pg::random().unwrap();
        let app_pw = pg::random().unwrap();
        let fixtures_root = fixtures.path();
        let cluster = fixtures_root.join("private");
        let private = Private::start(bins.clone(), &cluster, &admin_pw, &app_pw).unwrap();
        let archive = Archive::default();
        create_schema(&private.app).unwrap();
        create_schema(&private.app).unwrap();

        let mail_dir = fixtures_root.join("incoming");
        fs::create_dir(&mail_dir).unwrap();
        let first = mail_dir.join("中文.EML");
        let message = concat!(
            "From: hello@example.org\r\nTo: team@example.org\r\n",
            "Subject: =?UTF-8?B?5rWL6K+V?=\r\nDate: Mon, 21 Dec 2026 10:20:00 +0800\r\n",
            "X-Originating-IP: [2001:db8::1]\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=mail123\r\n\r\n",
            "--mail123\r\nContent-Type: text/html; charset=UTF-8\r\n\r\n<p>费用 &amp; route</p><script>do_not_show()</script>\r\n",
            "--mail123\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=quote.pdf\r\n\r\nattachment\r\n--mail123--\r\n"
        );
        fs::write(&first, message).unwrap();
        fs::write(mail_dir.join("错误.eml"), "This is not an email").unwrap();
        let first_report = import_eml(&archive, &private.app, None, vec![mail_dir]).unwrap();
        assert_eq!(
            (
                first_report.added,
                first_report.failed,
                first_report.processed
            ),
            (1, 1, 2)
        );
        let renamed = fixtures_root.join("renamed.eml");
        fs::write(&renamed, message.replace("\r\n", "\n")).unwrap();
        let repeat = import_eml(&archive, &private.app, None, vec![renamed]).unwrap();
        assert_eq!((repeat.added, repeat.duplicate), (0, 1));
        let list = query_list(&private.app, "费用 & route", 0).unwrap();
        assert_eq!(list["total"], 1);
        assert_eq!(
            query_list(&private.app, "';DROP TABLE test;--", 0).unwrap()["total"],
            0
        );
        let info = detail(&private.app, list["rows"][0]["id"].as_str().unwrap()).unwrap();
        assert_eq!(info["subject"], "测试");
        assert_eq!(info["originating_ip"], "2001:db8::1");
        assert_eq!(info["attachments"], "quote.pdf");
        assert_eq!(info["body"], "费用 & route");

        private
            .admin
            .query("CREATE DATABASE legacy_test OWNER chimon_mail;")
            .unwrap();
        let legacy = private.app.database("legacy_test");
        // Older schema versions had no Message-ID or dedup key columns.
        legacy.query("CREATE TABLE public.email_list(id serial PRIMARY KEY, subject text, content text, url text);").unwrap();
        legacy.query(&format!("INSERT INTO public.email_list(subject, content, url) VALUES ('Old mail','legacy text',{});", sql_text(r"C:\Old\Legacy.eml"))).unwrap();
        let old_file = fixtures_root.join("old.backup");
        let output = legacy
            .cmd("pg_dump.exe")
            .args(["-Fc", "-d", "legacy_test", "-f"])
            .arg(&old_file)
            .output()
            .unwrap();
        legacy.result(output, "dump legacy").unwrap();
        assert_eq!(
            restore(&archive, &private, &private.app, &old_file)
                .unwrap()
                .added,
            1
        );
        assert_eq!(
            restore(&archive, &private, &private.app, &old_file)
                .unwrap()
                .duplicate,
            1
        );
        let legacy_list = query_list(&private.app, "legacy text", 0).unwrap();
        let legacy_mail =
            detail(&private.app, legacy_list["rows"][0]["id"].as_str().unwrap()).unwrap();
        assert_eq!(legacy_mail["file_name"], "Legacy.eml");

        let current = fixtures_root.join("current.backup");
        backup(&private.app, &current).unwrap();
        private
            .admin
            .query("CREATE DATABASE another_test OWNER chimon_mail;")
            .unwrap();
        let another = private.app.database("another_test");
        create_schema(&another).unwrap();
        assert_eq!(
            restore(&archive, &private, &another, &current)
                .unwrap()
                .added,
            2
        );
        assert_eq!(query_list(&another, "", 0).unwrap()["total"], 2);
        assert_eq!(query_list(&legacy, "", 0).is_err(), true);

        drop(private);
        let next = Private::start(bins, &cluster, &admin_pw, &app_pw).unwrap();
        assert_eq!(query_list(&next.app, "", 0).unwrap()["total"], 2);
    }
}
