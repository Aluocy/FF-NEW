use crate::{Result, err, home};
use rusqlite::{Connection, Row, params};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};

const TEXT_LIMIT: usize = 2_000;
const OLDER_LIMIT: u32 = 100;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Lane {
    Company,
    Home,
}

impl Lane {
    fn name(self) -> &'static str {
        match self {
            Self::Company => "company",
            Self::Home => "home",
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct Note {
    id: i64,
    day: String,
    lane: String,
    text: String,
    done: bool,
    pinned: bool,
    updated_at: i64,
}

#[derive(Debug, Serialize)]
struct DaySummary {
    day: String,
    total: u32,
    pending: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Board {
    notes: Vec<Note>,
    recent: Vec<DaySummary>,
    earlier: Vec<Note>,
    earlier_total: u32,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Change {
    Add {
        day: String,
        lane: Lane,
        text: String,
    },
    Edit {
        id: i64,
        text: String,
    },
    SetDone {
        id: i64,
        done: bool,
    },
    SetPinned {
        id: i64,
        pinned: bool,
    },
    MoveForward {
        id: i64,
        day: String,
    },
    Delete {
        id: i64,
    },
    Reorder { id:i64, target:i64, after:bool },
    Batch { ids: Vec<i64>, operation: Batch },
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
pub(crate) enum Batch { Delete, Complete }

fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path).map_err(err)?;
    conn.busy_timeout(Duration::from_secs(5)).map_err(err)?;
    conn.execute_batch(
        "PRAGMA trusted_schema=OFF;
         CREATE TABLE IF NOT EXISTS daily_notes (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             day TEXT NOT NULL,
             lane TEXT NOT NULL CHECK(lane IN ('company','home')),
             text TEXT NOT NULL,
             done INTEGER NOT NULL DEFAULT 0 CHECK(done IN (0,1)),
             pinned INTEGER NOT NULL DEFAULT 0 CHECK(pinned IN (0,1))
         );
         CREATE INDEX IF NOT EXISTS daily_by_day ON daily_notes(day);
         CREATE INDEX IF NOT EXISTS daily_open_by_day ON daily_notes(day) WHERE done=0;",
    )
    .map_err(err)?;
    let migrated:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('daily_notes') WHERE name='updated_at')",[],|r|r.get(0)).map_err(err)?;
    if !migrated {conn.execute_batch("ALTER TABLE daily_notes ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0;").map_err(err)?;}
    let ordered:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('daily_notes') WHERE name='position')",[],|r|r.get(0)).map_err(err)?;
    if !ordered {conn.execute_batch("ALTER TABLE daily_notes ADD COLUMN position INTEGER;").map_err(err)?;}
    conn.execute_batch("CREATE TRIGGER IF NOT EXISTS daily_insert_stamp AFTER INSERT ON daily_notes BEGIN UPDATE daily_notes SET updated_at=unixepoch() WHERE id=new.id; END;
        CREATE TRIGGER IF NOT EXISTS daily_update_stamp AFTER UPDATE OF day,lane,text,done,pinned ON daily_notes BEGIN UPDATE daily_notes SET updated_at=unixepoch() WHERE id=new.id; END;").map_err(err)?;
    Ok(conn)
}

fn checked_day(day: &str) -> Result<&str> {
    let invalid = || "请选择有效日期。".to_string();
    let bytes = day.as_bytes();
    if bytes.len() != 10
        || !bytes.iter().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return Err(invalid());
    }
    let year: u16 = day[..4].parse().map_err(err)?;
    let month: u8 = day[5..7].parse().map_err(err)?;
    let date: u8 = day[8..].parse().map_err(err)?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return Err(invalid()),
    };
    if year == 0 || date == 0 || date > last {
        return Err(invalid());
    }
    Ok(day)
}

fn checked_text(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.is_empty() || text.encode_utf16().count() > TEXT_LIMIT {
        return Err(format!("便笺须填写内容，最多 {TEXT_LIMIT} 个字符。"));
    }
    Ok(text)
}

fn note(row: &Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        day: row.get(1)?,
        lane: row.get(2)?,
        text: row.get(3)?,
        done: row.get(4)?,
        pinned: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

fn read(conn: &Connection, day: &str) -> Result<Board> {
    let day = checked_day(day)?;
    let mut notes = conn.prepare(
        "SELECT id,day,lane,text,done,pinned,updated_at FROM daily_notes WHERE day=?1 ORDER BY done,pinned DESC,coalesce(position,-id),id DESC",
    ).map_err(err)?;
    let notes = notes
        .query_map([day], note)
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;
    let mut recent = conn.prepare(
        "SELECT day,count(*),sum(done=0) FROM daily_notes GROUP BY day ORDER BY day DESC LIMIT 14",
    ).map_err(err)?;
    let recent = recent
        .query_map([], |r| {
            Ok(DaySummary {
                day: r.get(0)?,
                total: r.get(1)?,
                pending: r.get(2)?,
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;
    let earlier_total = conn
        .query_row(
            "SELECT count(*) FROM daily_notes WHERE done=0 AND day<?1",
            [day],
            |r| r.get(0),
        )
        .map_err(err)?;
    let mut earlier = conn.prepare(
        "SELECT id,day,lane,text,done,pinned,updated_at FROM daily_notes WHERE done=0 AND day<?1 ORDER BY day DESC,pinned DESC,id DESC LIMIT ?2",
    ).map_err(err)?;
    let earlier = earlier
        .query_map(params![day, OLDER_LIMIT], note)
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;
    Ok(Board {
        notes,
        recent,
        earlier,
        earlier_total,
    })
}

fn change(conn: &Connection, change: Change) -> Result<()> {
    let changed = match change {
        Change::Add { day, lane, text } => conn.execute(
            "INSERT INTO daily_notes(day,lane,text) VALUES (?1,?2,?3)",
            params![checked_day(&day)?, lane.name(), checked_text(&text)?],
        ),
        Change::Edit { id, text } => conn.execute(
            "UPDATE daily_notes SET text=?1 WHERE id=?2",
            params![checked_text(&text)?, id],
        ),
        Change::SetDone { id, done } => conn.execute(
            "UPDATE daily_notes SET done=?1 WHERE id=?2",
            params![done, id],
        ),
        Change::SetPinned { id, pinned } => conn.execute(
            "UPDATE daily_notes SET pinned=?1 WHERE id=?2",
            params![pinned, id],
        ),
        Change::MoveForward { id, day } => conn.execute(
            "UPDATE daily_notes SET day=?1 WHERE id=?2 AND done=0 AND day<?1",
            params![checked_day(&day)?, id],
        ),
        Change::Delete { id } => conn.execute("DELETE FROM daily_notes WHERE id=?1", [id]),
        Change::Reorder {id,target,after} => {
            if id==target{return Ok(())}
            let tx=rusqlite::Transaction::new_unchecked(conn,rusqlite::TransactionBehavior::Immediate).map_err(err)?;
            let mut ids={
                let mut q=tx.prepare("SELECT n.id FROM daily_notes n JOIN daily_notes source ON source.id=? AND n.day=source.day AND n.lane=source.lane AND n.done=source.done AND n.pinned=source.pinned ORDER BY coalesce(n.position,-n.id),n.id DESC").map_err(err)?;
                q.query_map([id],|r|r.get::<_,i64>(0)).map_err(err)?.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?
            };
            ids.retain(|item|*item!=id);
            let index=ids.iter().position(|item|*item==target).ok_or("请在同一分组内调整便签顺序")?;
            ids.insert(index+usize::from(after),id);
            let mut stmt=tx.prepare("UPDATE daily_notes SET position=? WHERE id=?").map_err(err)?;
            for (position,id) in ids.into_iter().enumerate(){stmt.execute(params![position,id]).map_err(err)?;}
            drop(stmt);
            return tx.commit().map_err(err);
        }
        Change::Batch {ids,operation}=>{
            if ids.is_empty()||ids.len()>500{return Err("请选择 1–500 张便笺".into());}
            let tx=conn.unchecked_transaction().map_err(err)?;
            let sql=match operation {Batch::Delete=>"DELETE FROM daily_notes WHERE id=?",Batch::Complete=>"UPDATE daily_notes SET done=1 WHERE id=? AND done=0"};
            for id in ids {tx.execute(sql,[id]).map_err(err)?;}
            return tx.commit().map_err(err);
        }
    }
    .map_err(err)?;
    if changed == 0 {
        return Err("这张便笺已不存在，或不能移到所选日期。".into());
    }
    Ok(())
}

fn check_main(window: &tauri::WebviewWindow) -> Result<()> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("请在主工作台使用每日工作。".into())
    }
}

#[tauri::command]
pub(crate) async fn daily_board(window: tauri::WebviewWindow, day: String) -> Result<Board> {
    check_main(&window)?;
    crate::blocking(move || read(&open(&home()?.join("daily-notes.sqlite3"))?, &day)).await
}

#[tauri::command]
pub(crate) async fn daily_change(window: tauri::WebviewWindow, action: Change) -> Result<()> {
    check_main(&window)?;
    crate::blocking(move || change(&open(&home()?.join("daily-notes.sqlite3"))?, action)).await
}

#[cfg(debug_assertions)]
pub(crate) fn mobile_board(day: &str) -> Result<serde_json::Value> {
    serde_json::to_value(read(&open(&home()?.join("daily-notes.sqlite3"))?, day)?).map_err(err)
}

#[cfg(debug_assertions)]
pub(crate) fn mobile_change(action: serde_json::Value) -> Result<serde_json::Value> {
    change(
        &open(&home()?.join("daily-notes.sqlite3"))?,
        serde_json::from_value(action).map_err(err)?,
    )?;
    Ok(serde_json::Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn batch_changes_and_save_times_are_persisted(){
        let dir=tempfile::tempdir().unwrap();
        let path=dir.path().join("daily.sqlite3");
        let conn=open(&path).unwrap();
        let day="2026-12-21";
        add(&conn,day,Lane::Company,"one");
        add(&conn,day,Lane::Home,"two");
        let notes=read(&conn,day).unwrap().notes;
        assert!(notes.iter().all(|n|n.updated_at>0));
        let ids=notes.iter().map(|n|n.id).collect::<Vec<_>>();
        change(&conn,Change::Batch{ids:ids.clone(),operation:Batch::Complete}).unwrap();
        assert_eq!(read(&conn,day).unwrap().notes.iter().filter(|n|n.done).count(),2);
        change(&conn,Change::Batch{ids,operation:Batch::Delete}).unwrap();
        assert!(read(&conn,day).unwrap().notes.is_empty());
    }

    fn add(conn: &Connection, day: &str, lane: Lane, text: &str) {
        change(
            conn,
            Change::Add {
                day: day.into(),
                lane,
                text: text.into(),
            },
        )
        .unwrap();
    }

    #[test]
    fn persists_notes_and_moves_unfinished_work_once() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("daily-notes.sqlite3");
        let conn = open(&path).unwrap();
        add(&conn, "2026-12-18", Lane::Home, "  整理文件\n晚上处理  ");
        let id = read(&conn, "2026-12-18").unwrap().notes[0].id;
        add(&conn, "2026-12-18", Lane::Company, "给客户回信");
        let finished = read(&conn, "2026-12-18").unwrap().notes[0].id;
        change(
            &conn,
            Change::SetDone {
                id: finished,
                done: true,
            },
        )
        .unwrap();
        change(&conn, Change::SetPinned { id, pinned: true }).unwrap();
        let board = read(&conn, "2026-12-19").unwrap();
        assert_eq!(board.earlier_total, 1);
        assert_eq!(board.earlier[0].text, "整理文件\n晚上处理");
        assert!(board.notes.is_empty());
        let move_note = || Change::MoveForward {
            id,
            day: "2026-12-19".into(),
        };
        change(&conn, move_note()).unwrap();
        assert!(change(&conn, move_note()).is_err());
        assert!(
            change(
                &conn,
                Change::MoveForward {
                    id: finished,
                    day: "2026-12-19".into()
                }
            )
            .is_err()
        );
        drop(conn);
        let conn = open(&path).unwrap();
        let board = read(&conn, "2026-12-19").unwrap();
        assert_eq!(board.earlier_total, 0);
        assert_eq!(
            board
                .recent
                .iter()
                .map(|d| (d.total, d.pending))
                .collect::<Vec<_>>(),
            vec![(1, 1), (1, 0)]
        );
        assert_eq!(board.notes[0].id, id);
        assert_eq!(board.notes[0].lane, "home");
        assert!(board.notes[0].pinned);
        change(
            &conn,
            Change::Edit {
                id,
                text: "更新后的便笺".into(),
            },
        )
        .unwrap();
        assert_eq!(
            read(&conn, "2026-12-19").unwrap().notes[0].text,
            "更新后的便笺"
        );
        change(&conn, Change::Delete { id }).unwrap();
        assert!(read(&conn, "2026-12-19").unwrap().notes.is_empty());
    }

    #[test]
    fn validates_dates_and_note_length() {
        for date in [
            "1900-02-29",
            "2026-04-31",
            "2026-12-00",
            "0000-01-01",
            "2026-1-01",
            "年12-12-19",
        ] {
            assert!(checked_day(date).is_err(), "{date}");
        }
        assert!(checked_day("2000-02-29").is_ok());
        assert!(checked_text("  \n  ").is_err());
        assert!(checked_text(&"🎯".repeat(1_001)).is_err());
    }
}
