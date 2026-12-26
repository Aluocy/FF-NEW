use crate::domain::string;
use crate::*;
use anyhow::{Result, anyhow, bail};
use sqlx::Row;
use std::time::Duration;
pub async fn enqueue(a: &App, eid: &str, kind: &str, options: Value) -> Result<Value> {
    if ![
        "script",
        "storyboard",
        "image",
        "video",
        "narrate",
        "render",
        "demo",
    ]
    .contains(&kind)
    {
        bail!("任务类型不支持")
    };
    let ep = a.get("episodes", eid).await?;
    let series = a.get("series", ep["seriesId"].as_str().unwrap()).await?;
    if kind == "storyboard" && string(&ep, "script").trim().is_empty() {
        bail!("请先保存剧本")
    };
    if ["image", "video"].contains(&kind)
        && !ep["shots"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == options["shotId"])
    {
        bail!("镜头不存在")
    };
    if ["render", "narrate"].contains(&kind) && ep["shots"].as_array().unwrap().is_empty() {
        bail!("请先保存分镜")
    };
    let mut refs = ep["bible"]["referenceIds"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if kind == "image" {
        refs.clear();
    }
    for shot in ep["shots"].as_array().unwrap() {
        if kind == "image" && shot["id"] != options["shotId"] { continue }
        if let Some(ids) = shot["referenceIds"].as_array() {
            refs.extend(ids.iter().cloned());
        }
    }
    let references = reference_cards::references(a, series["id"].as_str().unwrap(), &refs, kind == "storyboard").await?;
    let mut input = json!({"series":series,"episode":ep,"references":references,"shotId":options["shotId"].as_str().unwrap_or(""),"quality":options["quality"].as_str().unwrap_or("hd"),"allowSilent":options["allowSilent"].as_bool().unwrap_or(false)});
    let snapshot = a.settings().await?;
    input["providers"] = snapshot;
    let mut conn = a.db.acquire().await?;
    let job = insert(&mut conn, eid, kind, input).await?;
    drop(conn);
    a.event(Some(eid), "job.queued", json!({"id":job["id"],"type":kind})).await?;
    Ok(job)
}
pub(crate) async fn insert(conn: &mut sqlx::PgConnection, eid: &str, kind: &str, input: Value) -> Result<Value> {
    let id = uid();
    let channel = match kind {
        "script" | "storyboard" | "preview_storyboard" | "card_plan" => "text",
        "image" | "preview_image" | "card_image" | "studio_image" => "image",
        "video" | "preview_video" => "video",
        _ => "media",
    };
    sqlx::query("INSERT INTO jobs(id,episode_id,type,channel,input) VALUES($1,$2,$3,$4,$5)")
        .bind(&id)
        .bind(eid)
        .bind(kind)
        .bind(channel)
        .bind(input)
        .execute(conn)
        .await
        .map_err(|e| {
            if e.as_database_error().and_then(|e| e.code()).as_deref() == Some("23505") {
                anyhow!("同类任务已排队或运行，请等待完成")
            } else {
                e.into()
            }
        })?;
    Ok(json!({"id":id,"state":"queued","type":kind}))
}
pub async fn claim(a: &App) -> Result<Option<Value>> {
    let settings = a.settings().await?;
    let mut tx = a.db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(734815)")
        .execute(&mut *tx)
        .await?;
    if std::env::var_os("CHIMON_CREATIVE_LOCAL").is_some() && a.data.join("worker-hold").is_file() {
        return Ok(None);
    }
    sqlx::query("UPDATE jobs SET state=CASE WHEN remote_id IS NOT NULL THEN 'waiting_remote' WHEN submission_started_at IS NOT NULL THEN 'submission_unknown' ELSE 'interrupted' END,owner=NULL,lease_until=NULL,message='执行进程租约过期，已保存结果供恢复',updated_at=now() WHERE state='running' AND lease_until<now()").execute(&mut *tx).await?;
    sqlx::query("UPDATE jobs j SET state='failed',error='基准图未完成。处理失败任务后可重新生成缺少的视图。',updated_at=now() WHERE j.state='queued' AND j.type='card_image' AND EXISTS(SELECT 1 FROM job_dependencies d JOIN jobs p ON p.id=d.depends_on WHERE d.job_id=j.id AND p.state IN ('failed','cancelled','interrupted','submission_unknown'))").execute(&mut *tx).await?;
    let rows=sqlx::query("SELECT id,channel,remote_id FROM jobs j WHERE state IN ('queued','waiting_remote') AND next_poll_at<=now() AND NOT EXISTS(SELECT 1 FROM job_dependencies d JOIN jobs p ON p.id=d.depends_on WHERE d.job_id=j.id AND p.state<>'succeeded') ORDER BY created_at FOR UPDATE SKIP LOCKED LIMIT 100").fetch_all(&mut *tx).await?;
    for row in rows {
        let id: String = row.get("id");
        let channel: String = row.get("channel");
        let remote: Option<String> = row.get("remote_id");
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM jobs WHERE channel=$1 AND state='running'")
                .bind(&channel)
                .fetch_one(&mut *tx)
                .await?;
        let limit = settings["limits"][&channel].as_i64().unwrap_or(1);
        if count >= limit {
            continue;
        };
        if channel == "video" && remote.is_none() {
            let inflight:i64=sqlx::query_scalar("SELECT count(*) FROM jobs WHERE channel='video' AND (state IN ('running','waiting_remote','submission_unknown') OR (remote_id IS NOT NULL AND state='failed'))").fetch_one(&mut *tx).await?;
            if inflight >= settings["rate"]["videoInFlight"].as_i64().unwrap_or(2) {
                continue;
            }
        }
        let job:Value=sqlx::query_scalar("UPDATE jobs SET state='running',owner=$2,attempt=attempt+1,lease_until=now()+interval '60 seconds',updated_at=now(),message='执行中' WHERE id=$1 RETURNING jsonb_build_object('id',id,'episodeId',episode_id,'type',type,'channel',channel,'input',input,'attempt',attempt,'remoteId',remote_id)").bind(&id).bind(a.owner.as_str()).fetch_one(&mut *tx).await?;
        sqlx::query(
            "INSERT INTO job_attempts(job_id,attempt,owner,state) VALUES($1,$2,$3,'running')",
        )
        .bind(&id)
        .bind(job["attempt"].as_i64().unwrap())
        .bind(a.owner.as_str())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(Some(job));
    }
    tx.commit().await?;
    Ok(None)
}
async fn rate(a: &App, job: &Value) -> Result<bool> {
    if !["image", "video"].contains(&string(job, "channel").as_str()) {
        return Ok(true);
    };
    let settings = a.settings().await?;
    let channel = string(job, "channel");
    let p = &job["input"]["providers"][&channel];
    use sha2::Digest;
    let digest = format!(
        "{:x}",
        sha2::Sha256::digest(format!(
            "{}:{}:{}",
            string(p, "baseUrl"),
            string(p, "apiKey"),
            string(p, "model")
        ))
    );
    let limit = settings["rate"]["rpm"].as_i64().unwrap_or(30);
    let Some(redis) = &a.redis else {
        let count: i64 = sqlx::query_scalar("INSERT INTO desktop_media_rate(key, started, count) VALUES($1, now(), 1) ON CONFLICT(key) DO UPDATE SET started=CASE WHEN desktop_media_rate.started<=now()-interval '60 seconds' THEN now() ELSE desktop_media_rate.started END,count=CASE WHEN desktop_media_rate.started<=now()-interval '60 seconds' THEN 1 ELSE desktop_media_rate.count+1 END RETURNING count")
            .bind(&digest).fetch_one(&a.db).await?;
        return Ok(count <= limit);
    };
    let mut c = redis
        .get_multiplexed_async_connection()
        .await
        .map_err(|_| anyhow!("Redis不可用，暂停新增模型请求"))?;
    let script = redis::Script::new(
        "local n=redis.call('INCR',KEYS[1]); if n==1 then redis.call('EXPIRE',KEYS[1],60) end; if n>tonumber(ARGV[1]) then return 0 end; return 1",
    );
    let ok: i64 = script
        .key(format!("ai_video:rpm:{digest}"))
        .arg(limit)
        .invoke_async(&mut c)
        .await?;
    Ok(ok == 1)
}
async fn execute(a: &App, j: &Value) -> Result<Option<Value>> {
    let id = string(j, "id");
    let dir = a.data.join("jobs").join(&id);
    tokio::fs::create_dir_all(&dir).await?;
    match string(j, "type").as_str() {
        "card_plan" => Ok(Some(card_generation::plan(a, j).await?)),
        "card_image" => Ok(Some(card_generation::image(a, j, &dir).await?)),
        "script" | "storyboard" | "preview_storyboard" => Ok(Some(providers::text(a, j).await?)),
        "image" | "preview_image" => Ok(Some(providers::image(a, j, &dir).await?)),
        "studio_image" => Ok(Some(crate::image_studio::run(a, j).await?)),
        "video" | "preview_video" => {
            if j["remoteId"].is_string() {
                providers::video_poll(a, j, &dir).await
            } else {
                let remote = providers::video_submit(a, j).await?;
                let updated = sqlx::query(
                    "UPDATE jobs SET remote_id=$3 WHERE id=$1 AND owner=$2 AND attempt=$4",
                )
                .bind(&id)
                .bind(a.owner.as_str())
                .bind(&remote)
                .bind(j["attempt"].as_i64())
                .execute(&a.db)
                .await?;
                if updated.rows_affected() != 1 {
                    bail!("执行租约已失效")
                };
                Ok(None)
            }
        }
        "narrate" => Ok(Some(production::media(a, j, "narrate").await?)),
        "render" => Ok(Some(production::media(a, j, "render").await?)),
        "demo" => Ok(Some(production::demo(a, j).await?)),
        _ => bail!("任务类型不支持"),
    }
}
async fn run(a: App, j: Value) {
    let id = string(&j, "id");
    let attempt = j["attempt"].as_i64().unwrap();
    let hb_a = a.clone();
    let hb_id = id.clone();
    let heartbeat = tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            let _=sqlx::query("UPDATE jobs SET lease_until=now()+interval '60 seconds' WHERE id=$1 AND owner=$2 AND attempt=$3 AND state='running'").bind(&hb_id).bind(hb_a.owner.as_str()).bind(attempt).execute(&hb_a.db).await;
        }
    });
    let outcome=async{if !j["remoteId"].is_string()&&!rate(&a,&j).await?{return Ok(None)}if ["image","video","text"].contains(&string(&j,"channel").as_str())&&!j["remoteId"].is_string(){sqlx::query("UPDATE jobs SET submission_started_at=now() WHERE id=$1 AND owner=$2 AND attempt=$3").bind(&id).bind(a.owner.as_str()).bind(attempt).execute(&a.db).await?;}execute(&a,&j).await}.await;
    heartbeat.abort();
    let (state, result, error, next) = match outcome {
        Ok(Some(v)) => ("succeeded", Some(v), None, 0),
        Ok(None) => {
            let remote: Option<String> =
                sqlx::query_scalar("SELECT remote_id FROM jobs WHERE id=$1")
                    .bind(&id)
                    .fetch_one(&a.db)
                    .await
                    .unwrap_or(None);
            (
                if remote.is_some() {
                    "waiting_remote"
                } else {
                    "queued"
                },
                None,
                None,
                5,
            )
        }
        Err(e) => {
            let mut msg = e.to_string();
            if let Ok(s) = a.settings().await {
                for k in ["text", "image", "video", "tts"] {
                    let key = string(&s[k], "apiKey");
                    if !key.is_empty() {
                        msg = msg.replace(&key, "[REDACTED]")
                    }
                }
            };
            (
                if msg.contains("SUBMISSION_UNKNOWN") {
                    "submission_unknown"
                } else {
                    "failed"
                },
                None,
                Some(msg),
                0,
            )
        }
    };
    let updated=sqlx::query("UPDATE jobs SET state=$4,result=$5,error=$6,message=$4,progress=CASE WHEN $4='succeeded' THEN 100 ELSE progress END,owner=NULL,lease_until=NULL,next_poll_at=now()+make_interval(secs=>$7),updated_at=now() WHERE id=$1 AND owner=$2 AND attempt=$3 AND state='running'").bind(&id).bind(a.owner.as_str()).bind(attempt).bind(state).bind(result).bind(error).bind(next as f64).execute(&a.db).await;
    if updated.is_ok() {
        let _ = sqlx::query(
            "UPDATE job_attempts SET state=$3,finished_at=now() WHERE job_id=$1 AND attempt=$2",
        )
        .bind(&id)
        .bind(attempt)
        .bind(state)
        .execute(&a.db)
        .await;
        let _ = a
            .event(
                j["episodeId"].as_str(),
                "job.updated",
                json!({"id":id,"state":state}),
            )
            .await;
    }
}
pub async fn serve(a: App) -> Result<()> {
    println!("Rust Worker {}", a.owner);
    let mut tick = tokio::time::interval(Duration::from_millis(700));
    let mut beat = tokio::time::interval(Duration::from_secs(8));
    loop {
        tokio::select! {_=tick.tick()=>{match claim(&a).await{Ok(Some(j))=>{tokio::spawn(run(a.clone(),j));},Ok(None)=>(),Err(e)=>eprintln!("任务调度: {e}")}},_=beat.tick()=>{a.event(None,"worker.heartbeat",json!({"owner":a.owner.as_str()})).await?;},_=tokio::signal::ctrl_c()=>return Ok(())}
    }
}
pub async fn apply(a: &App, id: &str, revision: i64) -> Result<Value> {
    let j = sqlx::query("SELECT episode_id,type,result,state FROM jobs WHERE id=$1")
        .bind(id)
        .fetch_one(&a.db)
        .await?;
    if j.get::<String, _>("state") != "succeeded" {
        bail!("任务未完成")
    };
    let kind: String = j.get("type");
    let eid: String = j.get("episode_id");
    let r: Value = j.get("result");
    let mut ep = a.get("episodes", &eid).await?;
    ep["revision"] = json!(revision);
    match kind.as_str() {
        "script" => {
            ep["script"] = r["script"].clone();
            ep["summary"] = r["summary"].clone();
        }
        "storyboard" => {
            if !ep["shots"].as_array().unwrap().is_empty() {
                bail!("已有分镜，不能覆盖；请新建一集或手工调整")
            };
            ep["shots"] = r["shots"].clone();
        }
        "image" | "video" => {
            let asset = a
                .get(
                    "assets",
                    r["assetId"].as_str().ok_or(anyhow!("候选缺少素材"))?,
                )
                .await?;
            let shot = ep["shots"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|s| s["id"] == asset["shotId"])
                .ok_or(anyhow!("原镜头已删除"))?;
            shot[format!("{kind}AssetId")] = asset["id"].clone();
        }
        "narrate" => {
            for voice in r["voices"].as_array().ok_or(anyhow!("没有配音结果"))? {
                let asset = a.get("assets", voice["assetId"].as_str().unwrap()).await?;
                let shot = ep["shots"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|s| s["id"] == voice["shotId"])
                    .ok_or(anyhow!("原镜头已删除"))?;
                if asset["sourceText"] != shot["narration"] {
                    bail!("旁白已修改，请核对后手动采用")
                };
                shot["audioAssetId"] = voice["assetId"].clone();
            }
        }
        _ => bail!("该任务无需采用"),
    };
    a.save_episode(&eid, ep, "采用任务结果").await
}
