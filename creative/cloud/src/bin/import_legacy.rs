use anyhow::Result;
use runtime::*;
#[tokio::main]
async fn main() -> Result<()> {
    let a = App::connect("migration").await?;
    let raw = tokio::fs::read(a.data.join("legacy-export.json")).await?;
    let data: serde_json::Value = serde_json::from_slice(&raw)?;
    let mut tx = a.db.begin().await?;
    for t in ["series", "episodes", "assets", "versions"] {
        for d in data[t].as_array().unwrap() {
            let id = d["id"].as_str().unwrap();
            match t {
                "series" => {
                    sqlx::query("INSERT INTO series(id,data) VALUES($1,$2) ON CONFLICT DO NOTHING")
                        .bind(id)
                        .bind(d)
                        .execute(&mut *tx)
                        .await?;
                }
                "episodes" => {
                    sqlx::query("INSERT INTO episodes(id,series_id,revision,data) VALUES($1,$2,$3,$4) ON CONFLICT DO NOTHING").bind(id).bind(d["seriesId"].as_str()).bind(d["revision"].as_i64().unwrap_or(1)).bind(d).execute(&mut *tx).await?;
                }
                "assets" => {
                    sqlx::query("INSERT INTO assets(id,series_id,episode_id,shot_id,kind,data) VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING").bind(id).bind(d["seriesId"].as_str()).bind(d["episodeId"].as_str()).bind(d["shotId"].as_str()).bind(d["kind"].as_str()).bind(d).execute(&mut *tx).await?;
                }
                _ => {
                    sqlx::query("INSERT INTO versions(id,episode_id,data) VALUES($1,$2,$3) ON CONFLICT DO NOTHING").bind(id).bind(d["episodeId"].as_str()).bind(d).execute(&mut *tx).await?;
                }
            }
        }
    }
    for d in data["jobs"].as_array().unwrap() {
        let state = if ["queued", "running"].contains(&d["state"].as_str().unwrap_or("")) {
            "interrupted"
        } else {
            d["state"].as_str().unwrap_or("interrupted")
        };
        let kind = d["type"].as_str().unwrap_or("render");
        let ch = match kind {
            "script" | "storyboard" => "text",
            "image" => "image",
            "video" => "video",
            _ => "media",
        };
        sqlx::query("INSERT INTO jobs(id,episode_id,type,channel,state,input,result,error,progress,message,remote_id) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) ON CONFLICT DO NOTHING").bind(d["id"].as_str()).bind(d["episodeId"].as_str()).bind(kind).bind(ch).bind(state).bind(&d["input"]).bind(&d["result"]).bind(d["error"].as_str()).bind(d["progress"].as_i64().unwrap_or(0) as i32).bind(d["message"].as_str().unwrap_or("")).bind(d["remoteId"].as_str()).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    println!("旧版数据已迁入独立PostgreSQL，SQLite源文件未修改。");
    Ok(())
}
