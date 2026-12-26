use crate::domain::string;
use crate::*;
use anyhow::{Context, Result, bail, ensure};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const PLAN_PROMPT: &str = "为当前集规划需要跨镜头复用的视觉参考卡。读取作品设定及本集剧本或创作要求，返回 cards 数组。每项包含 kind、title、note，可选 existingCardId（仅限已有目录中的同类卡）。kind 为 character（独立人物身份）、prop（重要道具）、costume（具体人物与造型或剧情状态）。同一人物换装沿用人物卡，服装单独记卡。沿用已有卡的 ID 和名称，不重复创建别名。note 写清画面中可见的稳定特征、年代、造型、材质或状态，优先保留剧本已明确的细节。服装卡名称应包含人物和造型，说明应包含服装形制、颜色、面料。只为本集实际出现或明确设定的主体建卡，无需为临时背景物建卡。按重要性排序，最多12张。没有合适的主体时可返回空数组。";

const CHARACTER_VIEWS: &[(&str, &str, &str)] = &[
    (
        "front",
        "正面全身",
        "一个人物正面全身，从头顶到鞋底完整入画，标准中性站姿，正交视角，无透视缩放，宽松中性服装，以还原角色体态和身份为主。",
    ),
    (
        "side",
        "侧面全身",
        "同一人物的严格 90 度正侧面全身，头顶到鞋底完整入画，沿用基准图的服装、姿态、身体比例、镜头高度及画面尺度。",
    ),
    (
        "back",
        "背面全身",
        "同一人物的严格背面全身，从头顶到鞋底完整入画，人物不回头。沿用基准图的服装、姿态、身体比例、镜头高度及画面尺度。",
    ),
    (
        "face",
        "面部特写",
        "同一人物的正面头肩特写，保留面部轮廓、五官、年龄、肤色、发际及已有可辨识特征。",
    ),
    (
        "body_detail",
        "身体局部",
        "同一人物的手、手腕和前臂细节特写，体现剧本有依据的身体局部特征，保留肤色、比例及已有细节。",
    ),
];
const PROP_VIEWS: &[(&str, &str, &str)] = &[
    (
        "overview",
        "道具全貌",
        "单个道具完整入画，略带角度便于看清轮廓和厚度，表现设定中的真实材质、尺度和操作面，无手或人物。",
    ),
    (
        "detail",
        "道具细节",
        "同一道具的关键操作面或剧情证据的近景特写，延续基准图的材质、颜色和结构。剧情未给定文字时不添加文字。",
    ),
];
const COSTUME_VIEWS: &[(&str, &str, &str)] = &[
    (
        "front",
        "服装正面",
        "无面部特征的人体模特展示该套服装正面全貌。完整呈现领型、门襟、袖口、腰线、下装、鞋履和配饰。",
    ),
    (
        "back",
        "服装背面",
        "同一套服装的背面全貌，沿用基准图款式、材质、穿着状态，只改变观察方向。",
    ),
    (
        "detail",
        "服装细节",
        "同一套服装的布料、缝线、领口、袖口或配饰细节，保留基准图的颜色、材质及剧情状态。",
    ),
];

fn views(kind: &str) -> &'static [(&'static str, &'static str, &'static str)] {
    match kind {
        "character" => CHARACTER_VIEWS,
        "prop" => PROP_VIEWS,
        "costume" => COSTUME_VIEWS,
        _ => &[],
    }
}

fn card_key(card: &Value) -> (String, String) {
    let title = string(card, "title")
        .split_whitespace()
        .collect::<String>()
        .to_lowercase();
    (string(card, "kind"), title)
}

pub fn validate_plan(job: &Value, candidate: &Value) -> Result<Value> {
    let specs = candidate["cards"].as_array().context("cards 须为数组")?;
    ensure!(specs.len() <= 12, "一次最多规划 12 张参考卡");
    let mut unique = HashSet::new();
    let mut cards = Vec::with_capacity(specs.len());
    for spec in specs {
        let kind = string(spec, "kind");
        ensure!(
            !views(&kind).is_empty(),
            "参考卡类型须为 character、prop 或 costume"
        );
        let title = string(spec, "title").trim().to_owned();
        let note = string(spec, "note").trim().to_owned();
        ensure!(
            !title.is_empty() && title.chars().count() <= 100,
            "参考卡名称须为 1–100 字"
        );
        ensure!(
            !note.is_empty() && note.chars().count() <= 2000,
            "参考卡设定须为 1–2000 字"
        );
        let existing = spec["existingCardId"].as_str().filter(|id| !id.is_empty());
        if let Some(id) = existing {
            ensure!(
                job["input"]["cardCatalog"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|card| card["id"] == id && card["kind"] == kind),
                "existingCardId 须指向目录中的同类参考卡"
            );
        }
        let card = json!({"kind":kind,"title":title,"note":note,"existingCardId":existing});
        ensure!(
            unique.insert(card_key(&card)),
            "参考卡名称重复，请合并同类条目"
        );
        cards.push(card);
    }
    Ok(json!({"cards":cards}))
}

pub async fn enqueue(app: &App, eid: &str) -> Result<Value> {
    let episode = app.get("episodes", eid).await?;
    let sid = episode["seriesId"].as_str().context("剧集缺少作品")?;
    let series = app.get("series", sid).await?;
    ensure!(
        [
            &episode["script"],
            &episode["premise"],
            &series["premise"],
            &series["characters"],
            &episode["bible"]["characters"]
        ]
        .into_iter()
        .any(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())),
        "请先保存作品人物设定、本集创作要求或剧本"
    );
    let settings = app.settings().await?;
    providers::check_text_settings(&settings["text"])?;
    providers::configured(&settings["image"], "/images/generations")?;
    ensure!(
        settings["image"]["mode"] == "edits",
        "生成参考卡的关联视图需要以基准图继续生图，请在模型设置选择多图参考 edits，并使用同时支持生图和图生图的模型"
    );
    let cards: Vec<Value> = sqlx::query_scalar(
        "SELECT data FROM reference_cards WHERE series_id=$1 ORDER BY created_at,id",
    )
    .bind(sid)
    .fetch_all(&app.db)
    .await?;
    let catalog: Vec<Value> = cards.iter().map(|card| json!({"id":card["id"],"kind":card["kind"],"title":card["title"],"note":card["note"]})).collect();
    let episode_context = json!({"script":episode["script"],"premise":episode["premise"],"bible":episode["bible"],"summary":episode["summary"],"revision":episode["revision"]});
    let input = json!({"series":series,"episode":episode_context,"cardCatalog":catalog,"providers":settings});
    let mut connection = app.db.acquire().await?;
    let queued = jobs::insert(&mut connection, eid, "card_plan", input).await?;
    Ok(queued)
}

pub async fn plan(app: &App, job: &Value) -> Result<Value> {
    let plan = providers::text(app, job).await?;
    let sid = job["input"]["series"]["id"]
        .as_str()
        .context("任务缺少作品")?;
    let mut tx = app.db.begin().await?;
    lock_series(&mut tx, sid).await?;
    check_lease(&mut tx, job, app.owner.as_str()).await?;
    let mut stored: Vec<Value> = sqlx::query_scalar(
        "SELECT data FROM reference_cards WHERE series_id=$1 ORDER BY created_at,id",
    )
    .bind(sid)
    .fetch_all(&mut *tx)
    .await?;
    let active_rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT input #>> '{cardImage,cardId}', input #>> '{cardImage,view}', id, state FROM jobs WHERE type='card_image' AND input #>> '{series,id}'=$1 AND state IN ('queued','running','submission_unknown')"
    ).bind(sid).fetch_all(&mut *tx).await?;
    let active: HashMap<_, _> = active_rows
        .into_iter()
        .map(|(card, view, id, state)| ((card, view), (id, state)))
        .collect();
    let mut card_ids = Vec::new();
    let mut job_ids = Vec::new();
    let mut already_active = 0;
    let mut unknown = 0;
    for spec in plan["cards"].as_array().context("卡片计划无效")? {
        let key = card_key(spec);
        let existing = spec["existingCardId"]
            .as_str()
            .and_then(|id| {
                stored
                    .iter()
                    .find(|c| c["id"] == id && c["kind"] == spec["kind"])
            })
            .or_else(|| stored.iter().find(|card| card_key(card) == key));
        let card = if let Some(card) = existing {
            card.clone()
        } else {
            let id = uid();
            let card = json!({"id":id,"seriesId":sid,"revision":1,"kind":spec["kind"],"title":spec["title"],"note":spec["note"],"images":[]});
            sqlx::query("INSERT INTO reference_cards(id,series_id,data) VALUES($1,$2,$3)")
                .bind(&id)
                .bind(sid)
                .bind(&card)
                .execute(&mut *tx)
                .await?;
            stored.push(card.clone());
            card
        };
        let card_id = string(&card, "id");
        if card_ids.contains(&card_id) {
            continue;
        }
        card_ids.push(card_id.clone());
        let kind = key.0;
        let variants = views(&kind);
        let images = card["images"].as_array().context("参考卡图片列表无效")?;
        let main_view = variants[0].0;
        let seed = images
            .iter()
            .find(|image| image["view"] == main_view)
            .or_else(|| {
                images.iter().find(|image| {
                    [
                        "turnaround",
                        "look_sheet",
                        "overview",
                        "front",
                        "side",
                        "back",
                        "face",
                    ]
                    .contains(&image["view"].as_str().unwrap_or(""))
                })
            })
            .or_else(|| images.first());
        let seed_id = seed.map(|image| string(image, "assetId"));
        let mut main_job = None;
        if seed_id.is_none() {
            if let Some((id, state)) = active.get(&(card_id.clone(), main_view.into())) {
                if state == "submission_unknown" {
                    unknown += 1;
                    continue;
                }
                main_job = Some(id.clone());
            }
        }
        let mut pending = images.len();
        for &(view, label, _) in variants {
            if images.iter().any(|image| image["view"] == view) {
                continue;
            }
            if let Some((_, state)) = active.get(&(card_id.clone(), view.into())) {
                if state == "submission_unknown" {
                    unknown += 1;
                } else {
                    already_active += 1;
                }
                continue;
            }
            if pending >= 32 {
                break;
            }
            let input = json!({"series":{"id":sid},"episode":{"revision":job["input"]["episode"]["revision"]},
            "providers":{"image":job["input"]["providers"]["image"]},
            "shotId":format!("{card_id}:{view}"),"cardImage":{
                "cardId":card_id,"kind":kind,"title":card["title"],"note":card["note"],"view":view,"label":label,
                "seedAssetId":seed_id,"seedJobId":main_job,"style":job["input"]["series"]["style"],"planId":job["id"]
            }});
            let scheduled =
                jobs::insert(&mut tx, &string(job, "episodeId"), "card_image", input).await?;
            let image_id = string(&scheduled, "id");
            if let Some(parent) = &main_job {
                sqlx::query("INSERT INTO job_dependencies(job_id,depends_on) VALUES($1,$2)")
                    .bind(&image_id)
                    .bind(parent)
                    .execute(&mut *tx)
                    .await?;
            }
            if view == main_view && seed_id.is_none() {
                main_job = Some(image_id.clone());
            }
            job_ids.push(image_id);
            pending += 1;
        }
    }
    tx.commit().await?;
    Ok(
        json!({"cardIds":card_ids,"imageJobIds":job_ids,"alreadyActive":already_active,"submissionUnknown":unknown}),
    )
}

async fn lock_series(conn: &mut sqlx::PgConnection, sid: &str) -> Result<()> {
    sqlx::query_scalar::<_, String>("SELECT id FROM series WHERE id=$1 FOR UPDATE")
        .bind(sid)
        .fetch_optional(conn)
        .await?
        .context("作品不存在")?;
    Ok(())
}

async fn check_lease(conn: &mut sqlx::PgConnection, job: &Value, owner: &str) -> Result<()> {
    let current: Option<String> = sqlx::query_scalar(
        "SELECT id FROM jobs WHERE id=$1 AND owner=$2 AND attempt=$3 AND state='running' AND lease_until>now() FOR UPDATE"
    ).bind(string(job,"id")).bind(owner).bind(job["attempt"].as_i64()).fetch_optional(conn).await?;
    ensure!(current.is_some(), "生成任务租约已失效");
    Ok(())
}

pub async fn image(app: &App, job: &Value, dir: &Path) -> Result<Value> {
    let input = &job["input"]["cardImage"];
    let sid = job["input"]["series"]["id"]
        .as_str()
        .context("任务缺少作品")?;
    let card_id = string(input, "cardId");
    let view = string(input, "view");
    let label = string(input, "label");
    let card: Option<Value> =
        sqlx::query_scalar("SELECT data FROM reference_cards WHERE id=$1 AND series_id=$2")
            .bind(&card_id)
            .bind(sid)
            .fetch_optional(&app.db)
            .await?;
    let card = card.context("参考卡已移除")?;
    if let Some(image) = image_at(&card, &view) {
        return Ok(json!({"assetId":image["assetId"],"cardId":card_id,"view":view,"reused":true}));
    }
    ensure!(
        card["kind"] == input["kind"],
        "参考卡类型已修改，请重新生成"
    );
    let (_, _, direction) = views(&string(input, "kind"))
        .iter()
        .find(|(name, _, _)| *name == view)
        .context("未知视图")?;
    let mut references = Vec::new();
    let seed_asset = if let Some(parent) = input["seedJobId"].as_str() {
        let id: Option<String> = sqlx::query_scalar(
            "SELECT result->>'assetId' FROM jobs WHERE id=$1 AND state='succeeded'",
        )
        .bind(parent)
        .fetch_optional(&app.db)
        .await?;
        Some(id.context("基准图尚未生成")?)
    } else {
        input["seedAssetId"].as_str().map(str::to_owned)
    };
    if let Some(id) = seed_asset {
        let asset = app.get("assets", &id).await?;
        ensure!(
            asset["seriesId"] == sid && string(&asset, "mime").starts_with("image/"),
            "基准图不可用"
        );
        references.push(asset);
    }
    let prompt = format!(
        "为短剧制作单张可复用的资产参考图。对象：{}。视觉设定：{}。作品画风：{}。本图要求：{direction} 使用纯净中性背景、均匀布光。保持主体比例与识别特征，画面不含分镜边框、编号、字幕或水印。",
        string(input, "title"),
        string(input, "note"),
        string(input, "style")
    );
    let path = providers::request_image(
        app,
        &job["input"]["providers"]["image"],
        &prompt,
        &references.iter().collect::<Vec<_>>(),
        dir,
    )
    .await?;
    let info = production::probe(&path).await?;
    let (extension, mime) = match info["videoCodec"].as_str() {
        Some("png") => ("png", "image/png"),
        Some("mjpeg") => ("jpg", "image/jpeg"),
        Some("webp") => ("webp", "image/webp"),
        _ => bail!("模型未返回可用的 PNG、JPEG 或 WebP 参考图"),
    };
    ensure!(
        info["width"].as_u64().unwrap_or(0) * info["height"].as_u64().unwrap_or(0) <= 50_000_000,
        "参考图尺寸过大"
    );
    let file = dir.join(format!("reference.{extension}"));
    tokio::fs::rename(path, &file).await?;
    let asset = app.register(&file, json!({"seriesId":sid,"episodeId":null,"kind":"card_reference","mime":mime,
        "name":format!("{} · {label}.{extension}", string(input,"title")),"jobId":job["id"],"note":""})).await?;
    let mut tx = app.db.begin().await?;
    lock_series(&mut tx, sid).await?;
    check_lease(&mut tx, job, app.owner.as_str()).await?;
    let (mut current, revision): (Value, i64) = sqlx::query_as(
        "SELECT data,revision FROM reference_cards WHERE id=$1 AND series_id=$2 FOR UPDATE",
    )
    .bind(&card_id)
    .bind(sid)
    .fetch_optional(&mut *tx)
    .await?
    .context("参考卡已移除，生成图片仍可在素材库找到")?;
    ensure!(
        current["kind"] == input["kind"],
        "参考卡类型已修改，生成图片仍可在素材库找到"
    );
    if let Some(existing) = image_at(&current, &view) {
        return Ok(
            json!({"assetId":existing["assetId"],"cardId":card_id,"view":view,"reused":true}),
        );
    }
    let images = current["images"]
        .as_array_mut()
        .context("参考卡图片列表无效")?;
    ensure!(images.len() < 32, "参考卡已满，生成图片仍可在素材库找到");
    images.push(json!({"assetId":asset["id"],"view":view,"note":label}));
    current["revision"] = json!(revision + 1);
    sqlx::query("UPDATE reference_cards SET revision=$2,data=$3 WHERE id=$1")
        .bind(&card_id)
        .bind(revision + 1)
        .bind(current)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(json!({"assetId":asset["id"],"cardId":card_id,"view":view}))
}

fn image_at<'a>(card: &'a Value, view: &str) -> Option<&'a Value> {
    card["images"]
        .as_array()?
        .iter()
        .find(|image| image["view"] == view)
}
