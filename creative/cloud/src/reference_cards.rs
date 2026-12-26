use crate::domain::string;
use crate::*;
use anyhow::{Context, Result, bail, ensure};
use std::collections::{HashMap, HashSet};

const CHARACTER_VIEWS: &[&str] = &[
    "front",
    "side",
    "back",
    "turnaround",
    "look_sheet",
    "face",
    "body_detail",
    "detail",
];
const ITEM_VIEWS: &[&str] = &["overview", "front", "side", "back", "detail", "state"];

pub async fn save(app: &App, series_id: &str, card_id: Option<&str>, body: Value) -> Result<Value> {
    let kind = string(&body, "kind");
    let views = match kind.as_str() {
        "character" => CHARACTER_VIEWS,
        "prop" | "costume" => ITEM_VIEWS,
        _ => bail!("参考卡类型无效"),
    };
    let title = string(&body, "title").trim().to_owned();
    let note = string(&body, "note").trim().to_owned();
    ensure!(
        !title.is_empty() && title.chars().count() <= 100,
        "请输入 1–100 字的卡片名称"
    );
    ensure!(note.chars().count() <= 2000, "卡片说明最多 2000 字");
    let images = body["images"].as_array().context("图片列表无效")?;
    ensure!(images.len() <= 32, "一张卡最多收录 32 张图片");
    let mut image_ids = HashSet::new();
    let mut entries = Vec::new();
    for image in images {
        let id = image["assetId"].as_str().context("缺少图片 ID")?;
        let view = image["view"].as_str().unwrap_or("");
        let note = string(image, "note").trim().to_owned();
        ensure!(views.contains(&view), "图片用途与卡片类型不匹配");
        ensure!(note.chars().count() <= 500, "图片说明最多 500 字");
        ensure!(image_ids.insert(id), "同一图片不能在卡片中重复收录");
        entries.push(json!({"assetId": id, "view": view, "note": note}));
    }

    let mut tx = app.db.begin().await?;
    // Serialize edits within a work so two cards cannot claim the same image at once.
    sqlx::query_scalar::<_, String>("SELECT id FROM series WHERE id=$1 FOR UPDATE")
        .bind(series_id)
        .fetch_optional(&mut *tx)
        .await?
        .context("作品不存在")?;
    let id = card_id.map(str::to_owned).unwrap_or_else(uid);
    let revision = if let Some(card_id) = card_id {
        let revision: i64 = sqlx::query_scalar(
            "SELECT revision FROM reference_cards WHERE id=$1 AND series_id=$2 FOR UPDATE",
        )
        .bind(card_id)
        .bind(series_id)
        .fetch_optional(&mut *tx)
        .await?
        .context("参考卡不存在")?;
        ensure!(
            body["revision"].as_i64() == Some(revision),
            "CONFLICT:参考卡已修改，请重新打开后编辑"
        );
        revision + 1
    } else {
        1
    };
    let ids: Vec<&str> = image_ids.into_iter().collect();
    if !ids.is_empty() {
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM assets WHERE series_id=$1 AND id=ANY($2) AND data->>'mime' LIKE 'image/%'")
            .bind(series_id).bind(&ids).fetch_one(&mut *tx).await?;
        ensure!(count as usize == ids.len(), "只能使用本作品中的图片");
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM reference_cards c CROSS JOIN LATERAL jsonb_array_elements(c.data->'images') i WHERE c.series_id=$1 AND c.id<>$2 AND i->>'assetId'=ANY($3))"
        ).bind(series_id).bind(&id).bind(&ids).fetch_one(&mut *tx).await?;
        ensure!(!taken, "有图片已收录在另一张参考卡中，请先从原卡移除");
    }
    let card = json!({"id":id,"seriesId":series_id,"revision":revision,"kind":kind,"title":title,"note":note,"images":entries});
    if card_id.is_some() {
        sqlx::query("UPDATE reference_cards SET revision=$3,data=$4 WHERE id=$1 AND series_id=$2")
            .bind(&id)
            .bind(series_id)
            .bind(revision)
            .bind(&card)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query("INSERT INTO reference_cards(id,series_id,data) VALUES($1,$2,$3)")
            .bind(&id)
            .bind(series_id)
            .bind(&card)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(card)
}

pub async fn remove(app: &App, series_id: &str, id: &str, revision: i64) -> Result<Value> {
    let removed =
        sqlx::query("DELETE FROM reference_cards WHERE series_id=$1 AND id=$2 AND revision=$3")
            .bind(series_id)
            .bind(id)
            .bind(revision)
            .execute(&app.db)
            .await?;
    ensure!(
        removed.rows_affected() == 1,
        "CONFLICT:参考卡已修改或移除，请刷新后重试"
    );
    Ok(json!({"ok": true}))
}

pub async fn references(
    app: &App,
    series_id: &str,
    ids: &[Value],
    include_card_library: bool,
) -> Result<Vec<Value>> {
    let cards: Vec<Value> =
        sqlx::query_scalar("SELECT data FROM reference_cards WHERE series_id=$1")
            .bind(series_id)
            .fetch_all(&app.db)
            .await?;
    let mut annotations = HashMap::new();
    for card in &cards {
        for view in card["images"].as_array().into_iter().flatten() {
            annotations.insert(string(view, "assetId"), json!({
                "kind":card["kind"],"title":card["title"],"note":card["note"],"view":view["view"],"imageNote":view["note"]
            }));
        }
    }
    let mut refs = Vec::new();
    for mut asset in app.list("assets").await? {
        if asset["seriesId"] != series_id || !string(&asset, "mime").starts_with("image/") {
            continue;
        }
        let annotation = annotations.get(&string(&asset, "id"));
        if !ids.contains(&asset["id"]) && !(include_card_library && annotation.is_some()) {
            continue;
        }
        if let Some(annotation) = annotation {
            asset["referenceCard"] = annotation.clone();
        }
        refs.push(asset);
    }
    // Keep explicitly selected references first when the vision input has an image limit.
    refs.sort_by_key(|asset| {
        ids.iter()
            .position(|id| id == &asset["id"])
            .unwrap_or(usize::MAX)
    });
    Ok(refs)
}

pub fn image_usage(reference: &Value) -> String {
    let card = &reference["referenceCard"];
    let kind = match card["kind"].as_str() {
        Some("character") => "人物身份与体态",
        Some("prop") => "道具形状、材质与当前状态",
        Some("costume") => "服装款式与当前造型，人物身份以人物参考为准",
        _ => return string(reference, "note"),
    };
    let view = match card["view"].as_str() {
        Some("front") => "正面",
        Some("side") => "侧面",
        Some("back") => "背面",
        Some("turnaround") => "正侧背三视图，多个视图属于同一人",
        Some("look_sheet") => "定妆板，多个分区属于同一人",
        Some("face") => "面部特写",
        Some("body_detail") => "身体局部",
        Some("detail") => "细节特写",
        Some("state") => "状态变化",
        _ => "全貌",
    };
    [
        format!("{}（{kind}，{view}）", string(card, "title")),
        string(card, "note"),
        string(card, "imageNote"),
        string(reference, "note"),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join("。")
}
