use crate::*;
use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};
use sqlx::Row;
pub fn string(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}
pub fn table(t: &str) -> Result<&str> {
    if ["series", "episodes", "assets", "versions"].contains(&t) {
        Ok(t)
    } else {
        bail!("不支持的数据类型")
    }
}
impl App {
    pub async fn get(&self, t: &str, id: &str) -> Result<Value> {
        let q = format!("SELECT data FROM {} WHERE id=$1", table(t)?);
        sqlx::query_scalar(&q)
            .bind(id)
            .fetch_optional(&self.db)
            .await?
            .ok_or(anyhow!("记录不存在"))
    }
    pub async fn list(&self, t: &str) -> Result<Vec<Value>> {
        let q = format!("SELECT data FROM {} ORDER BY created_at DESC,id", table(t)?);
        Ok(sqlx::query_scalar(&q).fetch_all(&self.db).await?)
    }
    pub async fn state(&self) -> Result<Value> {
        let mut s = self.settings().await?;
        for k in ["text", "image", "video", "tts"] {
            let has = !string(&s[k], "apiKey").is_empty();
            s[k].as_object_mut().unwrap().remove("apiKey");
            s[k]["hasKey"] = json!(has);
        }
        let jobs:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('id',j.id,'episodeId',j.episode_id,'seriesId',e.series_id,'type',j.type,'state',j.state,'progress',j.progress,'message',j.message,'result',j.result,'error',j.error,'remoteId',j.remote_id,'attempt',j.attempt,'createdAt',j.created_at,'sourceRevision',j.input->'episode'->'revision','preview',j.input->'preview','cardImage',CASE WHEN j.type='card_image' THEN jsonb_build_object('cardId',j.input #> '{cardImage,cardId}','title',j.input #> '{cardImage,title}','label',j.input #> '{cardImage,label}') END) FROM jobs j JOIN episodes e ON e.id=j.episode_id WHERE e.series_id <> $1 ORDER BY j.created_at DESC LIMIT 300").bind(crate::image_studio::SERIES).fetch_all(&self.db).await?;
        let runs:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('id',id,'jobId',job_id,'episodeId',episode_id,'role',role,'state',state,'output',output,'createdAt',created_at) FROM agent_runs ORDER BY created_at DESC LIMIT 100").fetch_all(&self.db).await?;
        let mut assets = self.list("assets").await?;
        assets.retain(|item| item["seriesId"] != crate::image_studio::SERIES);
        let mut series = self.list("series").await?;
        series.retain(|item| item["id"] != crate::image_studio::SERIES);
        let mut episodes = self.list("episodes").await?;
        episodes.retain(|item| item["seriesId"] != crate::image_studio::SERIES);
        for a in &mut assets {
            a.as_object_mut().unwrap().remove("file");
        }
        Ok(
            json!({"series":series,"episodes":episodes,"assets":assets,"referenceCards":sqlx::query_scalar::<_,Value>("SELECT data FROM reference_cards ORDER BY created_at DESC,id").fetch_all(&self.db).await?,"jobs":jobs,"agentRuns":runs,"settings":s,"health":self.health().await}),
        )
    }
    pub async fn create_series(&self, b: Value) -> Result<Value> {
        let title = string(&b, "title");
        if title.trim().is_empty() {
            bail!("请输入作品名称")
        };
        let format = b["format"].as_str().unwrap_or("9:16");
        if !["9:16", "16:9", "1:1"].contains(&format) {
            bail!("画幅无效")
        };
        let seconds = b["targetSeconds"].as_f64().unwrap_or(60.0);
        if !(10.0..=600.0).contains(&seconds) {
            bail!("目标时长应为10–600秒")
        };
        let d = json!({"id":uid(),"title":title,"premise":string(&b,"premise"),"style":string(&b,"style"),"characters":string(&b,"characters"),"scenes":string(&b,"scenes"),"format":format,"targetSeconds":seconds,"createdAt":now(),"updatedAt":now()});
        sqlx::query("INSERT INTO series(id,data) VALUES($1,$2)")
            .bind(d["id"].as_str().unwrap())
            .bind(&d)
            .execute(&self.db)
            .await?;
        Ok(d)
    }
    pub async fn update_series(&self, id: &str, b: Value) -> Result<Value> {
        let mut d = self.get("series", id).await?;
        for k in ["title", "premise", "style", "characters", "scenes"] {
            if b[k].is_string() {
                d[k] = b[k].clone();
            }
        }
        if string(&d, "title").trim().is_empty() {
            bail!("请输入作品名称")
        };
        if let Some(format) = b["format"].as_str() {
            if !["9:16", "16:9", "1:1"].contains(&format) {
                bail!("画幅无效")
            }
            d["format"] = json!(format);
        }
        if let Some(seconds) = b.get("targetSeconds") {
            let seconds = seconds.as_f64().ok_or(anyhow!("目标时长须为数字"))?;
            if !(10.0..=600.0).contains(&seconds) {
                bail!("目标时长应为10–600秒")
            }
            d["targetSeconds"] = json!(seconds);
        }
        d["updatedAt"] = json!(now());
        sqlx::query("UPDATE series SET data=$2 WHERE id=$1")
            .bind(id)
            .bind(&d)
            .execute(&self.db)
            .await?;
        Ok(d)
    }
    pub async fn create_episode(&self, id: &str, b: Value) -> Result<Value> {
        let mut tx = self.db.begin().await?;
        let s: Value = sqlx::query_scalar("SELECT data FROM series WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(anyhow!("作品不存在"))?;
        let prior:Option<Value>=sqlx::query_scalar("SELECT data FROM episodes WHERE series_id=$1 ORDER BY (data->>'number')::int DESC LIMIT 1").bind(id).fetch_optional(&mut *tx).await?;
        let num = prior
            .as_ref()
            .and_then(|v| v["number"].as_u64())
            .unwrap_or(0)
            + 1;
        let mut refs:Vec<String>=sqlx::query_scalar("SELECT id FROM assets WHERE series_id=$1 AND episode_id IS NULL AND kind IN ('style','story','character','scene')").bind(id).fetch_all(&mut *tx).await?;
        if let Some(prior) = &prior {
            if let Some(inherited) = prior["bible"]["referenceIds"].as_array() {
                for aid in inherited.iter().filter_map(Value::as_str) {
                    if !refs.iter().any(|id| id == aid) {
                        refs.push(aid.to_owned())
                    }
                }
            }
        }
        let d = json!({"id":uid(),"seriesId":id,"number":num,"title":b["title"].as_str().filter(|s|!s.is_empty()).map(str::to_owned).unwrap_or(format!("第 {num} 集")),"premise":string(&b,"premise"),"script":"","summary":"","previousSummary":prior.as_ref().map(|v|string(v,"summary")).unwrap_or_default(),"bible":{"style":s["style"],"characters":s["characters"],"scenes":s["scenes"],"referenceIds":refs},"shots":[],"composition":{"burnSubtitles":true,"bgmAssetId":"","bgmVolume":0.15,"customSrt":""},"revision":1,"createdAt":now(),"updatedAt":now()});
        sqlx::query("INSERT INTO episodes(id,series_id,data) VALUES($1,$2,$3)")
            .bind(d["id"].as_str().unwrap())
            .bind(id)
            .bind(&d)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(d)
    }
    pub async fn save_episode(&self, id: &str, b: Value, reason: &str) -> Result<Value> {
        let mut tx = self.db.begin().await?;
        let row = sqlx::query("SELECT data,revision FROM episodes WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(anyhow!("剧集不存在"))?;
        let mut d: Value = row.get("data");
        let revision: i64 = row.get("revision");
        if b["revision"].as_i64() != Some(revision) {
            bail!("CONFLICT:内容已更新，请刷新后重试")
        };
        let previous = d.clone();
        for k in [
            "title",
            "premise",
            "script",
            "summary",
            "previousSummary",
            "bible",
            "shots",
            "composition",
        ] {
            if let Some(v) = b.get(k) {
                d[k] = v.clone();
            }
        }
        validate_episode(&d)?;
        // Validate asset ownership inside the same transaction before publishing an edit.
        let mut ids = Vec::new();
        if let Some(a) = d["bible"]["referenceIds"].as_array() {
            for v in a {
                if let Some(v) = v.as_str() {
                    ids.push(v.to_string())
                }
            }
        };
        if let Some(shots) = d["shots"].as_array() {
            for s in shots {
                for k in ["imageAssetId", "videoAssetId", "audioAssetId"] {
                    let v = string(s, k);
                    if !v.is_empty() {
                        ids.push(v)
                    }
                }
                if let Some(a) = s["referenceIds"].as_array() {
                    for v in a {
                        if let Some(v) = v.as_str() {
                            ids.push(v.to_string())
                        }
                    }
                }
            }
        };
        let bgm = string(&d["composition"], "bgmAssetId");
        if !bgm.is_empty() {
            ids.push(bgm)
        }
        for aid in ids {
            let owner: Option<String> =
                sqlx::query_scalar("SELECT series_id FROM assets WHERE id=$1")
                    .bind(&aid)
                    .fetch_optional(&mut *tx)
                    .await?;
            if owner.as_deref() != d["seriesId"].as_str() {
                bail!("素材不属于当前作品")
            }
        }
        d["revision"] = json!(revision + 1);
        d["updatedAt"] = json!(now());
        let v = json!({"id":uid(),"episodeId":id,"reason":reason,"snapshot":previous,"createdAt":now()});
        sqlx::query("INSERT INTO versions(id,episode_id,data) VALUES($1,$2,$3)")
            .bind(v["id"].as_str().unwrap())
            .bind(id)
            .bind(&v)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE episodes SET revision=$2,data=$3 WHERE id=$1")
            .bind(id)
            .bind(revision + 1)
            .bind(&d)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.event(Some(id), "episode.updated", json!({"revision":revision+1}))
            .await?;
        Ok(d)
    }
    pub async fn save_settings(&self, b: Value) -> Result<Value> {
        let mut tx = self.db.begin().await?;
        let mut d: Value =
            sqlx::query_scalar("SELECT data FROM settings WHERE id='main' FOR UPDATE")
                .fetch_one(&mut *tx)
                .await?;
        for k in ["text", "image", "video", "tts"] {
            if let Some(p) = b[k].as_object() {
                if k == "text" {
                    if let Some(protocol) = p.get("protocol") {
                        if !matches!(protocol.as_str(), Some("chat_completions" | "responses")) {
                            bail!("文本模型接口协议无效");
                        }
                    }
                }
                // A key for one endpoint must not follow a change to a different origin.
                if let Some(base) = p.get("baseUrl").filter(|v| *v != &d[k]["baseUrl"]) {
                    let origin = |v: &Value| v.as_str().and_then(|s| reqwest::Url::parse(s).ok()).map(|u| u.origin());
                    if origin(&d[k]["baseUrl"]) != origin(base) { d[k]["apiKey"] = json!(""); }
                }
                for (key, v) in p {
                    if ["hasKey", "clearKey"].contains(&key.as_str()) {
                        continue;
                    }
                    if key == "apiKey" && v.as_str().unwrap_or("").is_empty() {
                        continue;
                    }
                    d[k][key] = v.clone();
                }
                if b[k]["clearKey"] == true {
                    d[k]["apiKey"] = json!("");
                }
            }
            if let Some(url) = d[k]["baseUrl"].as_str().filter(|s| !s.is_empty()) {
                let u = reqwest::Url::parse(url)?;
                if !["https", "http"].contains(&u.scheme()) {
                    bail!("模型地址必须使用HTTP(S)")
                };
            }
        }
        for k in ["text", "image", "video", "media"] {
            if let Some(n) = b["limits"][k].as_u64() {
                d["limits"][k] = json!(n.clamp(1, 16));
            }
        }
        for k in ["rpm", "videoInFlight"] {
            if let Some(n) = b["rate"][k].as_u64() {
                d["rate"][k] = json!(n.clamp(1, 1000));
            }
        }
        sqlx::query("UPDATE settings SET data=$1 WHERE id='main'")
            .bind(d)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(json!({"saved":true}))
    }
    pub async fn save_canvas(&self, id: &str, b: Value) -> Result<Value> {
        self.get("episodes", id).await?;
        let mut tx = self.db.begin().await?;
        sqlx::query(
            "INSERT INTO canvas_documents(episode_id,data) VALUES($1,'{}') ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        let revision: i64 = sqlx::query_scalar(
            "SELECT revision FROM canvas_documents WHERE episode_id=$1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if b["revision"].as_i64() != Some(revision) {
            bail!("CONFLICT:画布已更新，请刷新")
        };
        let d = b["data"].clone();
        if !d.is_object() || d.to_string().len() > 2_000_000 {
            bail!("画布数据无效")
        };
        sqlx::query("UPDATE canvas_documents SET data=$2,revision=revision+1,updated_at=now() WHERE episode_id=$1").bind(id).bind(&d).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(json!({"revision":revision+1,"data":d}))
    }
    pub async fn register(&self, file: &std::path::Path, mut meta: Value) -> Result<Value> {
        let id = uid();
        let ext = file.extension().and_then(|s| s.to_str()).unwrap_or("bin");
        let filename = format!("{id}.{ext}");
        let target = self.data.join("files").join(&filename);
        tokio::fs::copy(file, &target).await?;
        let info = if string(&meta, "mime").starts_with("text/") {
            json!({})
        } else {
            crate::production::probe(&target).await?
        };
        let bytes = tokio::fs::read(&target).await?;
        use sha2::Digest;
        meta["sha256"] = json!(format!("{:x}", sha2::Sha256::digest(&bytes)));
        meta["id"] = json!(id);
        meta["file"] = json!(filename);
        meta["bytes"] = json!(bytes.len());
        meta["createdAt"] = json!(now());
        for (k, v) in info.as_object().unwrap() {
            meta[k] = v.clone()
        }
        sqlx::query("INSERT INTO assets(id,series_id,episode_id,shot_id,kind,data) VALUES($1,$2,$3,$4,$5,$6)").bind(&id).bind(meta["seriesId"].as_str().ok_or(anyhow!("缺少作品ID"))?).bind(meta["episodeId"].as_str()).bind(meta["shotId"].as_str()).bind(string(&meta,"kind")).bind(&meta).execute(&self.db).await?;
        Ok(meta)
    }
    pub fn asset_path(&self, a: &Value) -> Result<std::path::PathBuf> {
        let name = string(a, "file");
        if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
            bail!("素材路径无效")
        };
        Ok(self.data.join("files").join(name))
    }
}
pub fn validate_episode(d: &Value) -> Result<()> {
    if let Some(v) = d["composition"]["bgmVolume"].as_f64() {
        if !(0.0..=1.0).contains(&v) {
            bail!("音乐音量须为0–1")
        }
    };
    let shots = d["shots"].as_array().ok_or(anyhow!("分镜须为数组"))?;
    if shots.len() > 200 {
        bail!("单集最多200个镜头")
    };
    let mut ids = std::collections::HashSet::new();
    let mut total = 0.0;
    for s in shots {
        let id = string(s, "id");
        if id.is_empty() || !ids.insert(id) {
            bail!("分镜ID缺失或重复")
        };
        let sec = s["duration"].as_f64().unwrap_or(0.0);
        if !(0.2..=60.0).contains(&sec) {
            bail!("镜头时长应为0.2–60秒")
        };
        total += sec;
        if s["trimIn"].as_f64().unwrap_or(0.0) < 0.0 {
            bail!("裁切起点不能为负")
        };
    }
    if total > 3600.0 {
        bail!("单次合成最多一小时")
    };
    Ok(())
}
