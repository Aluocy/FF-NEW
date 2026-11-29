use super::*;
use crate::writing::{self, Rules, Template};

pub(super) fn initialize(c: &Connection) -> Result<()> {
    c.execute_batch(r#"
CREATE TABLE IF NOT EXISTS writing_settings(job INTEGER PRIMARY KEY REFERENCES jobs(id), template_name TEXT NOT NULL, template TEXT NOT NULL, rules TEXT NOT NULL, current_round INTEGER NOT NULL DEFAULT 1);
CREATE TABLE IF NOT EXISTS draft_rounds(job INTEGER NOT NULL REFERENCES jobs(id), number INTEGER NOT NULL, title TEXT NOT NULL, template_name TEXT NOT NULL, template TEXT NOT NULL, rules TEXT NOT NULL, requirement TEXT NOT NULL DEFAULT '', locked INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL DEFAULT(unixepoch()), PRIMARY KEY(job,number));
CREATE TABLE IF NOT EXISTS company_drafts(job INTEGER NOT NULL, round INTEGER NOT NULL, company INTEGER NOT NULL REFERENCES companies(id), status TEXT NOT NULL, body TEXT NOT NULL, subject TEXT NOT NULL, note TEXT NOT NULL, updated INTEGER NOT NULL DEFAULT(unixepoch()), PRIMARY KEY(job,round,company), FOREIGN KEY(job,round) REFERENCES draft_rounds(job,number) ON DELETE CASCADE);
CREATE INDEX IF NOT EXISTS company_drafts_history ON company_drafts(job,company,round DESC);
"#).map_err(err)?;
    let default = writing::builtin_text()?;
    let rules = serde_json::to_string(&Rules::default()).map_err(err)?;
    c.execute("INSERT INTO writing_settings(job,template_name,template,rules) SELECT id,CASE WHEN template=?1 THEN ?2 ELSE '已导入的模板' END,template,?3 FROM jobs WHERE true ON CONFLICT(job) DO NOTHING",params![default,writing::DEFAULT_TEMPLATE,rules]).map_err(err)?;
    c.execute_batch("INSERT INTO draft_rounds(job,number,title,template_name,template,rules,locked,created)
      SELECT j.id,1,CASE WHEN j.run_mode<>'' OR EXISTS(SELECT 1 FROM companies c WHERE c.job=j.id AND (c.body<>'' OR c.status IN ('missing','review'))) THEN '已有稿件' ELSE '初次开发' END,
      w.template_name,w.template,w.rules, j.run_mode<>'' OR EXISTS(SELECT 1 FROM companies c WHERE c.job=j.id AND (c.body<>'' OR c.status IN ('missing','review'))),j.created
      FROM jobs j JOIN writing_settings w ON w.job=j.id WHERE w.current_round=1 AND NOT EXISTS(SELECT 1 FROM draft_rounds r WHERE r.job=j.id AND r.number=1);
      INSERT INTO company_drafts(job,round,company,status,body,subject,note)
      SELECT c.job,1,c.id,CASE WHEN c.status IN ('review','missing') OR c.note LIKE '已保留原稿。%' OR c.note LIKE '重新生成未完成，已保留原稿。%' THEN 'failed' ELSE 'done' END,
      c.body,c.subject,c.note FROM companies c JOIN writing_settings w ON w.job=c.job WHERE w.current_round=1 AND ((c.body<>'' AND c.subject<>'') OR c.status IN ('missing','review')) ON CONFLICT DO NOTHING;").map_err(err)?;
    Ok(())
}
pub(super) fn insert_imported(
    c: &Connection,
    id: i64,
    name: &str,
    template: &str,
    current: i64,
    numbers: &std::collections::BTreeSet<i64>,
) -> Result<()> {
    let rules = serde_json::to_string(&Rules::default()).map_err(err)?;
    c.execute(
        "INSERT INTO writing_settings(job,template_name,template,rules,current_round) VALUES(?,?,?,?,?)",
        params![id, name, template, rules, current],
    ).map_err(err)?;
    for &number in numbers {
        let title = if number == 1 {
            "初次开发"
        } else {
            "导入轮次"
        };
        c.execute(
            "INSERT INTO draft_rounds(job,number,title,template_name,template,rules,locked) VALUES(?,?,?,?,?,?,?)",
            params![id, number, title, name, template, rules, number != current],
        ).map_err(err)?;
    }
    Ok(())
}
pub(super) fn record(c: &Connection, job: i64, company: i64, failure: bool) -> Result<()> {
    c.execute("INSERT INTO company_drafts(job,round,company,status,body,subject,note) SELECT c.job,w.current_round,c.id,CASE WHEN ?3 THEN 'failed' ELSE 'done' END,c.body,c.subject,c.note FROM companies c JOIN writing_settings w ON w.job=c.job WHERE c.job=?1 AND c.id=?2 ON CONFLICT(job,round,company) DO UPDATE SET status=excluded.status,body=excluded.body,subject=excluded.subject,note=excluded.note,updated=unixepoch()",params![job,company,failure]).map_err(err)?;
    Ok(())
}
pub(super) fn freeze(c: &Connection, id: i64) -> Result<()> {
    c.execute("UPDATE draft_rounds SET locked=1 WHERE job=?1 AND number=(SELECT current_round FROM writing_settings WHERE job=?1) AND NOT locked",[id]).map_err(err)?;
    Ok(())
}
pub(super) fn current(c: &Connection, id: i64) -> Result<i64> {
    c.query_row(
        "SELECT current_round FROM writing_settings WHERE job=?",
        [id],
        |r| r.get(0),
    )
    .map_err(err)
}
pub(super) fn check_round(c: &Connection, id: i64, round: i64) -> Result<()> {
    if c.query_row(
        "SELECT EXISTS(SELECT 1 FROM draft_rounds WHERE job=? AND number=?)",
        params![id, round],
        |r| r.get(0),
    )
    .map_err(err)?
    {
        Ok(())
    } else {
        Err("该轮次已删除或不存在。".into())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Round {
    pub number: i64,
    pub title: String,
    pub template_name: String,
    pub created: i64,
    pub locked: bool,
    pub generated: i64,
    pub failed: i64,
    pub attempted: i64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub current_round: i64,
    pub template_name: String,
    pub rounds: Vec<Round>,
}
#[cfg(test)]
pub fn overview(id: i64) -> Result<Overview> {
    overview_in(&open()?, id)
}
pub(super) fn overview_in(c: &Connection, id: i64) -> Result<Overview> {
    let (current_round, template_name) = c
        .query_row(
            "SELECT current_round,template_name FROM writing_settings WHERE job=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    let mut q=c.prepare("SELECT r.number,r.title,r.template_name,r.created,r.locked,COALESCE(sum(NOT c.skipped AND d.body<>'' AND d.subject<>''),0),COALESCE(sum(NOT c.skipped AND d.status='failed'),0),count(CASE WHEN NOT c.skipped THEN d.company END) FROM draft_rounds r LEFT JOIN company_drafts d ON d.job=r.job AND d.round=r.number LEFT JOIN companies c ON c.id=d.company WHERE r.job=? GROUP BY r.number ORDER BY r.number DESC").map_err(err)?;
    let rounds = q
        .query_map([id], |r| {
            Ok(Round {
                number: r.get(0)?,
                title: r.get(1)?,
                template_name: r.get(2)?,
                created: r.get(3)?,
                locked: r.get(4)?,
                generated: r.get(5)?,
                failed: r.get(6)?,
                attempted: r.get(7)?,
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;
    Ok(Overview {
        current_round,
        template_name,
        rounds,
    })
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub template: Template,
    pub rules: Rules,
    pub requirement: String,
}
pub fn setup(id: i64, round: Option<i64>) -> Result<Setup> {
    let c = open()?;
    let (name,text,rules,requirement):(String,String,String,String)=if let Some(number)=round {
        check_round(&c,id,number)?;
        c.query_row("SELECT template_name,template,rules,requirement FROM draft_rounds WHERE job=? AND number=?",params![id,number],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))
    } else {
        c.query_row("SELECT template_name,template,rules,'' FROM writing_settings WHERE job=?",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))
    }.map_err(err)?;
    Ok(Setup {
        template: Template { name, text },
        rules: serde_json::from_str(&rules).map_err(err)?,
        requirement,
    })
}
pub fn set_template(id: i64, template: Template) -> Result<()> {
    let mut c = open()?;
    let t = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    t.execute(
        "UPDATE writing_settings SET template_name=?2,template=?3 WHERE job=?1",
        params![id, template.name, template.text],
    )
    .map_err(err)?;
    t.execute("UPDATE draft_rounds SET template_name=?2,template=?3 WHERE job=?1 AND number=(SELECT current_round FROM writing_settings WHERE job=?1) AND NOT locked",params![id,template.name,template.text]).map_err(err)?;
    t.commit().map_err(err)
}
pub fn set_rules(id: i64, rules: Rules) -> Result<()> {
    let rules = serde_json::to_string(&rules.checked()?).map_err(err)?;
    let mut c = open()?;
    let t = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    t.execute(
        "UPDATE writing_settings SET rules=?2 WHERE job=?1",
        params![id, rules],
    )
    .map_err(err)?;
    t.execute("UPDATE draft_rounds SET rules=?2 WHERE job=?1 AND number=(SELECT current_round FROM writing_settings WHERE job=?1) AND NOT locked",params![id,rules]).map_err(err)?;
    t.commit().map_err(err)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub number: i64,
    pub status: String,
    pub body: String,
    pub subject: String,
    pub note: String,
    pub updated: i64,
}
pub fn history(id: i64, company: i64) -> Result<Vec<Version>> {
    let c = open()?;
    let mut q=c.prepare("SELECT round,status,body,subject,note,updated FROM company_drafts WHERE job=? AND company=? ORDER BY round DESC").map_err(err)?;
    q.query_map(params![id, company], |r| {
        Ok(Version {
            number: r.get(0)?,
            status: r.get(1)?,
            body: r.get(2)?,
            subject: r.get(3)?,
            note: r.get(4)?,
            updated: r.get(5)?,
        })
    })
    .map_err(err)?
    .collect::<rusqlite::Result<Vec<_>>>()
    .map_err(err)
}
pub fn delete_history(id: i64, round: Option<i64>, company: Option<i64>) -> Result<usize> {
    let mut c = open()?;
    let t = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let newest = current(&t, id)?;
    if round.is_some_and(|n| n >= newest) {
        return Err("当前生成轮不能删除。".into());
    }
    let n=if let Some(company)=company {
        t.execute("DELETE FROM company_drafts WHERE job=?1 AND company=?2 AND round<?3 AND (?4 IS NULL OR round=?4)",params![id,company,newest,round])
    } else {
        t.execute("DELETE FROM draft_rounds WHERE job=?1 AND number<?2 AND (?3 IS NULL OR number=?3)",params![id,newest,round])
    }.map_err(err)?;
    t.commit().map_err(err)?;
    Ok(n)
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Next {
    pub title: String,
    pub requirement: String,
}
pub(super) fn start_next(c: &Connection, id: i64, next: Next) -> Result<()> {
    let number = current(c, id)? + 1;
    if number > workbook::MAX_DRAFT_ROUND {
        return Err("已达到可用轮次上限。".into());
    }
    let title = next.title.trim();
    let requirement = next.requirement.trim();
    if title.chars().count() > 60
        || requirement.chars().count() > 2000
        || title.chars().any(char::is_control)
    {
        return Err("轮次名称最多 60 字，补充要求最多 2,000 字。".into());
    }
    let title = if title.is_empty() {
        "再次开发"
    } else {
        title
    };
    c.execute("INSERT INTO draft_rounds(job,number,title,template_name,template,rules,requirement,locked) SELECT job,?2,?3,template_name,template,rules,?4,1 FROM writing_settings WHERE job=?1",params![id,number,title,requirement]).map_err(err)?;
    c.execute(
        "UPDATE writing_settings SET current_round=?2 WHERE job=?1",
        params![id, number],
    )
    .map_err(err)?;
    c.execute("UPDATE companies SET status=CASE WHEN profile IS NULL THEN 'pending' ELSE 'ready' END,body='',subject='',note='',stage=0,lease=0,revision=revision+1 WHERE job=?",[id]).map_err(err)?;
    Ok(())
}
