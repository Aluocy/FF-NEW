use crate::domain::string;
use crate::*;
use anyhow::{Result, anyhow, bail};
use std::collections::HashSet;

const MAX_SELECTION: usize = 3;

pub(crate) fn segments(script: &str) -> Vec<String> {
    let script = script.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = vec![];
    let mut paragraph = vec![];
    for line in script.lines().map(str::trim).chain([""]) {
        if line.is_empty() {
            if !paragraph.is_empty() {
                out.push(paragraph.join("\n"));
                paragraph.clear();
            }
        } else {
            paragraph.push(line);
        }
    }
    if out.len() == 1 {
        let lines = out[0].lines().map(str::to_owned).collect::<Vec<_>>();
        if lines.len() > 1 {
            return lines;
        }
        return out[0].split_inclusive(['。', '！', '？', '!', '?'])
            .map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect();
    }
    out
}

pub async fn read(a: &App, eid: &str) -> Result<Value> {
    let ep = a.get("episodes", eid).await?;
    Ok(json!({"segments":segments(&string(&ep,"script")),"revision":ep["revision"]}))
}

fn selection<'a>(body: &'a Value, key: &str) -> Result<&'a Vec<Value>> {
    let list = body[key].as_array().ok_or_else(|| anyhow!("请先勾选片段"))?;
    if list.is_empty() || list.len() > MAX_SELECTION {
        bail!("每次请选择 1–{MAX_SELECTION} 项")
    }
    if list.iter().collect::<HashSet<_>>().len() != list.len() {
        bail!("请勿重复选择同一项")
    }
    Ok(list)
}

pub async fn queue(a: &App, eid: &str, b: &Value) -> Result<Value> {
    let ep = a.get("episodes", eid).await?;
    if b["revision"] != ep["revision"] {
        bail!("CONFLICT:剧集已修改，请刷新段落和镜头后重试")
    }
    let series = a.get("series", ep["seriesId"].as_str().unwrap()).await?;
    let settings = a.settings().await?;
    let mut refs = ep["bible"]["referenceIds"].as_array().cloned().unwrap_or_default();
    let action = string(b, "action");
    let mut work = Vec::new();
    let kind;
    if action == "plan" {
        kind = "preview_storyboard";
        providers::check_text_settings(&settings["text"])?;
        let parts = segments(&string(&ep, "script"));
        let mut indices = selection(b, "segmentIndices")?.iter()
            .map(|i| i.as_u64().and_then(|i| usize::try_from(i).ok()).filter(|i| *i < parts.len())
                .ok_or_else(|| anyhow!("所选剧本段落不存在")))
            .collect::<Result<Vec<_>>>()?;
        indices.sort_unstable();
        let script = indices.iter().map(|i| parts[*i].as_str()).collect::<Vec<_>>().join("\n\n");
        if script.chars().count() > 6000 { bail!("所选剧本超过 6000 字符，请减少选择") }
        if !b["seconds"].as_f64().is_some_and(|s| (0.2..=60.0).contains(&s)) {
            bail!("试片单镜时长须在 0.2–60 秒之间")
        }
        let seconds = b["seconds"].clone();
        work.push((json!({"segmentIndices":indices}), json!({"id":eid,"seriesId":ep["seriesId"],"revision":ep["revision"],"script":script,"bible":ep["bible"],"shots":[]}), seconds));
    } else if ["image", "video"].contains(&action.as_str()) {
        kind = if action == "image" { "preview_image" } else { "preview_video" };
        let plan_id = b["planId"].as_str().filter(|s| !s.is_empty());
        let plan: Value = if let Some(pid) = plan_id {
            sqlx::query_scalar("SELECT result FROM jobs WHERE id=$1 AND episode_id=$2 AND type='preview_storyboard' AND state='succeeded'")
                .bind(pid).bind(eid).fetch_optional(&a.db).await?.ok_or_else(|| anyhow!("试片分镜不属于当前剧集或尚未完成"))?
        } else { ep.clone() };
        let chosen = selection(b, "shotIds")?;
        let shots = plan["shots"].as_array().ok_or_else(|| anyhow!("分镜不存在"))?;
        for src in shots.iter().filter(|s| chosen.contains(&s["id"])) {
            let mut shot = src.clone();
            let shot_id = shot["id"].as_str().ok_or_else(|| anyhow!("镜头缺少编号"))?.to_owned();
            let prompt = if action == "image" { "imagePrompt" } else { "videoPrompt" };
            if string(&shot, prompt).trim().is_empty() { bail!("镜头「{}」缺少{}提示词", string(&shot,"title"), if action == "image" {"首帧"} else {"视频"}) }
            if let Some(ids) = shot["referenceIds"].as_array() { refs.extend(ids.iter().cloned()) }
            if action == "image" {
                let has_refs = shot["referenceIds"].as_array().is_some_and(|ids| !ids.is_empty());
                if has_refs && settings["image"]["mode"] != "edits" { bail!("所选镜头绑定了参考图，图片模型需配置多图参考（edits）") }
                providers::configured(&settings["image"], if has_refs { "/images/edits" } else { "/images/generations" })?;
            } else {
                let mode = b["videoMode"].as_str().unwrap_or("first_frame");
                if mode == "first_frame" {
                    let preview_frame: Option<String> = sqlx::query_scalar("SELECT result->>'assetId' FROM jobs WHERE episode_id=$1 AND type='preview_image' AND state='succeeded' AND input->>'shotId'=$2 ORDER BY created_at DESC LIMIT 1")
                        .bind(eid).bind(&shot_id).fetch_optional(&a.db).await?;
                    if let Some(id) = preview_frame { shot["imageAssetId"] = json!(id); }
                    let first = string(&shot, "imageAssetId");
                    if first.is_empty() { bail!("镜头「{}」没有首帧，请先生成试片首帧，或选择直接文生视频",string(&shot,"title")) }
                    let asset = a.get("assets", &first).await?;
                    if asset["seriesId"] != ep["seriesId"] || !string(&asset,"mime").starts_with("image/") || !a.asset_path(&asset)?.is_file() {
                        bail!("所选镜头的首帧缺失或格式不符")
                    }
                } else if mode == "text" { shot["imageAssetId"] = json!(""); }
                else { bail!("未知的试片视频方式") }
                providers::video_config(&settings["video"], !string(&shot,"imageAssetId").is_empty())?;
            }
            let revision = plan_id.map_or_else(|| ep["revision"].clone(), |_| plan["sourceRevision"].clone());
            work.push((json!({"shotId":shot_id,"title":shot["title"],"planId":plan_id}), json!({"id":eid,"seriesId":ep["seriesId"],"revision":revision,"bible":ep["bible"],"shots":[shot]}), Value::Null));
        }
        if work.len() != chosen.len() { bail!("请选择当前列表中存在的镜头") }
    } else { bail!("未知的试片操作") }
    let references = reference_cards::references(a, series["id"].as_str().unwrap(), &refs, action == "plan").await?;
    let mut tx = a.db.begin().await?;
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM episodes WHERE id=$1 FOR SHARE")
        .bind(eid).fetch_one(&mut *tx).await?;
    if Some(revision) != b["revision"].as_i64() { bail!("CONFLICT:剧集已修改，请刷新段落和镜头后重试") }
    let mut queued = Vec::with_capacity(work.len());
    for (preview, episode, seconds) in work {
        let shot_id = preview["shotId"].as_str().unwrap_or("");
        let input = json!({"series":series,"episode":episode,"references":references,"providers":settings,
            "shotId":shot_id,"preview":preview,"previewSeconds":seconds});
        queued.push(jobs::insert(&mut tx, eid, kind, input).await?);
    }
    tx.commit().await?;
    for j in &queued {
        let _ = a.event(Some(eid), "job.queued", json!({"id":j["id"],"type":kind})).await;
    }
    Ok(json!({"jobs":queued}))
}
