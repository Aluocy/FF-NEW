use crate::domain::string;
use crate::*;
use anyhow::{Result, anyhow};
macro_rules! bail { ($($arg:tt)*) => { return Err(anyhow!($($arg)*).into()) }; }
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, Request, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, patch, post},
};
use std::{collections::HashMap, convert::Infallible};
use tower_http::services::{ServeDir, ServeFile};
struct ApiError(anyhow::Error);
impl<E: Into<anyhow::Error>> From<E> for ApiError {
    fn from(e: E) -> Self {
        Self(e.into())
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let msg = self.0.to_string();
        let code = if msg.starts_with("CONFLICT:") {
            StatusCode::CONFLICT
        } else {
            StatusCode::BAD_REQUEST
        };
        (code, Json(json!({"error":msg}))).into_response()
    }
}
type AResult<T> = std::result::Result<T, ApiError>;
async fn guard(State(a): State<App>, mut req: Request, next: Next) -> Response {
    let h = req.headers();
    let host = h.get("host").and_then(|v| v.to_str().ok()).unwrap_or("");
    let desktop = std::env::var("CHIMON_CREATIVE_SESSION").ok();
    if let Some(token) = &desktop {
        if std::env::var("AI_VIDEO_BIND").as_deref() != Ok(host) { return StatusCode::FORBIDDEN.into_response(); }
        let session = format!("chimon_creative_{port}={token}", port=host.rsplit(':').next().unwrap_or(""));
        if matches!(req.uri().path(), "/desktop-open" | "/desktop-image") && req.method() == axum::http::Method::GET
            && req.uri().query() == Some(token.as_str()) {
            let target = if req.uri().path() == "/desktop-image" { "/?studio=image" } else { "/" };
            return (StatusCode::SEE_OTHER, [("location", target), ("set-cookie", &format!("{session}; Path=/; HttpOnly; SameSite=Strict")), ("referrer-policy", "no-referrer")]).into_response();
        }
        if !h.get("cookie").and_then(|v| v.to_str().ok()).is_some_and(|cookies| cookies.split(';').any(|pair| pair.trim()==session)) {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    let allowed = host.starts_with("127.0.0.1:") || host.starts_with("localhost:");
    if !allowed {
        return StatusCode::FORBIDDEN.into_response();
    };
    if !["GET", "HEAD", "OPTIONS"].contains(&req.method().as_str()) {
        let marker = h.get("x-workbench-request").and_then(|v| v.to_str().ok()) == Some("1");
        let origin = h.get("origin").and_then(|v| v.to_str().ok()).unwrap_or("");
        let valid = if desktop.is_some() { origin == format!("http://{host}") } else { origin.is_empty()
            || [
                "http://127.0.0.1:4318",
                "http://localhost:4318",
                "http://127.0.0.1:5173",
                "http://localhost:5173",
            ]
            .contains(&origin) };
        if !marker || !valid {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({"error":"不允许跨站写入"})),
            )
                .into_response();
        }
    }
    let trace = anchor::Id::generate().await;
    req.extensions_mut().insert(Arc::new(anchor::Context::cloud(
        trace,
        Some(a.foundation.clone()),
    )));
    let mut res = next.run(req).await;
    if let Ok(v) = trace.to_string().parse() {
        res.headers_mut().insert("x-trace-id", v);
    }
    if desktop.is_some() {
        res.headers_mut().insert("referrer-policy", axum::http::HeaderValue::from_static("no-referrer"));
        res.headers_mut().insert("x-frame-options", axum::http::HeaderValue::from_static("DENY"));
    }
    res
}
pub async fn serve(app: App) -> Result<()> {
    let dist = app.root.join("web/dist");
    let router = Router::new()
        .route("/api/health", get(health))
        .route("/api/state", get(state))
        .route("/api/settings", patch(settings))
        .route("/api/desktop-providers", get(desktop_providers).patch(save_desktop_providers))
        .route("/api/desktop-providers/check", post(check_desktop_provider))
        .route("/api/image-studio", get(image_studio_state).post(image_studio_queue))
        .route("/api/image-studio/upload", post(image_studio_upload))
        .route("/api/image-studio/assets/{id}", patch(image_studio_star))
        .route("/api/series", post(series))
        .route("/api/series/{id}", patch(edit_series))
        .route("/api/series/{id}/episodes", post(episode))
        .route("/api/episodes/{id}", patch(edit_episode))
        .route("/api/episodes/{id}/canvas", get(canvas).put(edit_canvas))
        .route("/api/episodes/{id}/jobs", post(queue))
        .route("/api/episodes/{id}/batch", post(batch))
        .route("/api/episodes/{id}/generate-reference-cards", post(generate_reference_cards))
        .route("/api/episodes/{id}/preview", get(preview_segments).post(queue_preview))
        .route("/api/episodes/{id}/adopt", post(adopt))
        .route("/api/episodes/{id}/align", post(align))
        .route("/api/episodes/{id}/sync-bible", post(sync_bible))
        .route("/api/episodes/{id}/versions", get(versions))
        .route("/api/episodes/{id}/restore", post(restore))
        .route("/api/jobs/{id}/{action}", post(job_action))
        .route("/api/uploads", post(upload))
        .route("/api/assets/{id}", patch(edit_asset))
        .route("/api/series/{id}/reference-cards", post(create_reference_card))
        .route("/api/series/{id}/reference-cards/{card}", patch(edit_reference_card).delete(remove_reference_card))
        .route("/api/events", get(events))
        .route("/api/agent-runs/{id}", get(agent_run))
        .route("/api/demo", post(demo))
        .route("/media/{id}", get(media))
        .fallback_service(
            ServeDir::new(&dist).not_found_service(ServeFile::new(dist.join("index.html"))),
        )
        .layer(axum::extract::DefaultBodyLimit::max(256 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app);
    let bind = std::env::var("AI_VIDEO_BIND").unwrap_or("127.0.0.1:4318".into());
    let addr: std::net::SocketAddr = bind.parse()?;
    if !addr.ip().is_loopback() {
        bail!("当前版本只允许本机监听")
    };
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("映序画布 Rust API http://{addr}");
    axum::serve(listener, router).await?;
    Ok(())
}
async fn health(State(a): State<App>) -> Json<Value> {
    Json(a.health().await)
}
async fn state(State(a): State<App>) -> AResult<Json<Value>> {
    Ok(Json(a.state().await?))
}
async fn settings(State(a): State<App>, Json(b): Json<Value>) -> AResult<Json<Value>> {
    Ok(Json(a.save_settings(b).await?))
}
async fn desktop_providers(State(a): State<App>) -> AResult<Json<Value>> {
    let mut s = a.settings().await?;
    Ok(Json(json!({"image": public_provider(&mut s["image"]), "video": public_provider(&mut s["video"]), "text":public_provider(&mut s["text"]), "tts":public_provider(&mut s["tts"])})))
}
fn public_provider(p: &mut Value) -> Value {
    let has = !string(p, "apiKey").is_empty();
    if let Some(o) = p.as_object_mut() { o.remove("apiKey"); }
    p["hasKey"] = json!(has);
    p.clone()
}
async fn save_desktop_providers(State(a): State<App>, Json(b): Json<Value>) -> AResult<Json<Value>> {
    a.save_settings(json!({"image":b["image"],"video":b["video"],"text":b["text"],"tts":b["tts"]})).await?;
    desktop_providers(State(a)).await
}
async fn check_desktop_provider(State(a): State<App>, Json(b): Json<Value>) -> AResult<Json<Value>> {
    let kind=string(&b,"kind");
    if !matches!(kind.as_str(),"image"|"video"|"text"|"tts") { bail!("未知创作模型") };
    let settings=a.settings().await?;
    let p=&settings[&kind];
    let base=string(p,"baseUrl");let key=string(p,"apiKey");let model=string(p,"model");
    if base.is_empty()||key.is_empty(){bail!("请先保存服务地址和 API Key")};
    let action=string(&b,"action");
    if action=="test" {
        if model.is_empty(){bail!("请先保存要测试的模型")};
        let mut url=reqwest::Url::parse(&format!("{}/models",base.trim_end_matches('/')))?;
        url.path_segments_mut().map_err(|_|anyhow!("服务地址无效"))?.push(&model);
        if a.http.get(url).bearer_auth(&key).timeout(std::time::Duration::from_secs(12)).send().await.is_ok_and(|r|r.status().is_success()){return Ok(Json(json!(true)));}
    }else if action!="list"{bail!("无效的模型设置操作")};
    let r=a.http.get(format!("{}/models",base.trim_end_matches('/'))).bearer_auth(&key).timeout(std::time::Duration::from_secs(12)).send().await.map_err(|_|anyhow!("连接模型服务超时或网络异常"))?;
    if !r.status().is_success(){bail!("模型服务 HTTP {}。检查 Key 与权限；不提供 /models 的服务可手动填写模型 ID。",r.status());}
    let raw:Value=r.json().await.map_err(|_|anyhow!("模型列表返回格式无效"))?;
    let mut entries:Vec<&str>=raw["data"].as_array().ok_or(anyhow!("模型列表没有 data 字段"))?.iter().filter_map(|x|x["id"].as_str()).filter(|id|!id.is_empty()&&id.len()<=200).take(4096).collect();
    entries.sort_unstable();entries.dedup();
    if action=="test"{if entries.contains(&model.as_str()){return Ok(Json(json!(true)));}bail!("连接成功，但服务没有返回所选模型")};
    Ok(Json(json!(entries)))
}
async fn image_studio_state(State(a): State<App>) -> AResult<Json<Value>> {
    Ok(Json(crate::image_studio::state(&a).await?))
}
async fn image_studio_queue(State(a): State<App>, Json(b): Json<Value>) -> AResult<Json<Value>> {
    Ok(Json(crate::image_studio::enqueue(&a, b).await?))
}
async fn image_studio_upload(State(a): State<App>, Query(q): Query<HashMap<String, String>>, bytes: axum::body::Bytes) -> AResult<Json<Value>> {
    Ok(Json(crate::image_studio::upload(&a, q.get("kind").map(String::as_str).unwrap_or("source"), &bytes).await?))
}
async fn image_studio_star(State(a): State<App>, Path(id): Path<String>, Json(b): Json<Value>) -> AResult<Json<Value>> {
    Ok(Json(crate::image_studio::star(&a, &id, b["favorite"].as_bool().unwrap_or(false)).await?))
}
async fn series(State(a): State<App>, Json(b): Json<Value>) -> AResult<Json<Value>> {
    Ok(Json(a.create_series(b).await?))
}
async fn edit_series(
    State(a): State<App>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    Ok(Json(a.update_series(&id, b).await?))
}
async fn episode(
    State(a): State<App>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    Ok(Json(a.create_episode(&id, b).await?))
}
async fn edit_episode(
    State(a): State<App>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    Ok(Json(a.save_episode(&id, b, "手动编辑").await?))
}
async fn canvas(State(a): State<App>, Path(id): Path<String>) -> AResult<Json<Value>> {
    a.get("episodes", &id).await?;
    let data:Option<Value>=sqlx::query_scalar("SELECT jsonb_build_object('revision',revision,'data',data) FROM canvas_documents WHERE episode_id=$1").bind(id).fetch_optional(&a.db).await?;
    Ok(Json(data.unwrap_or(json!({"revision":1,"data":{}}))))
}
async fn edit_canvas(
    State(a): State<App>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    Ok(Json(a.save_canvas(&id, b).await?))
}
async fn queue(
    State(a): State<App>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    Ok(Json(
        crate::jobs::enqueue(&a, &id, &string(&b, "type"), b.clone()).await?,
    ))
}
async fn preview_segments(State(a): State<App>, Path(id): Path<String>) -> AResult<Json<Value>> {
    Ok(Json(crate::preview::read(&a, &id).await?))
}
async fn queue_preview(State(a): State<App>, Path(id): Path<String>, Json(b): Json<Value>) -> AResult<Json<Value>> {
    Ok(Json(crate::preview::queue(&a, &id, &b).await?))
}
async fn batch(
    State(a): State<App>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    let kind = string(&b, "type");
    if !["image", "video"].contains(&kind.as_str()) {
        bail!("仅支持批量图片或视频")
    };
    let ep = a.get("episodes", &id).await?;
    let mut out = vec![];
    for s in ep["shots"].as_array().ok_or(anyhow!("没有分镜"))? {
        out.push(crate::jobs::enqueue(&a, &id, &kind, json!({"shotId":s["id"]})).await?)
    }
    Ok(Json(json!({"jobs":out})))
}
async fn adopt(
    State(a): State<App>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    let mut ep = a.get("episodes", &id).await?;
    let aid = string(&b, "assetId");
    let slot = string(&b, "slot");
    if !["image", "video", "audio"].contains(&slot.as_str()) {
        bail!("素材类型错误")
    };
    if !aid.is_empty() {
        let asset = a.get("assets", &aid).await?;
        let mime = string(&asset, "mime");
        if asset["seriesId"] != ep["seriesId"]
            || !(if slot == "audio" {
                asset["hasAudio"] == true
            } else {
                mime.starts_with(&(slot.clone() + "/"))
            })
        {
            bail!("采用的素材类型或归属无效")
        }
    }
    let shot = ep["shots"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s["id"] == b["shotId"])
        .ok_or(anyhow!("镜头不存在"))?;
    shot[format!("{slot}AssetId")] = json!(aid);
    ep["revision"] = b["revision"].clone();
    Ok(Json(a.save_episode(&id, ep, "采用候选").await?))
}
async fn align(
    State(a): State<App>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    let mut ep = a.get("episodes", &id).await?;
    for s in ep["shots"].as_array_mut().unwrap() {
        if let Some(aid) = s["audioAssetId"].as_str().filter(|s| !s.is_empty()) {
            let asset = a.get("assets", aid).await?;
            s["duration"] = json!(
                s["duration"]
                    .as_f64()
                    .unwrap_or(6.0)
                    .max(asset["duration"].as_f64().unwrap_or(0.0) + 0.15)
            );
        }
    }
    ep["revision"] = b["revision"].clone();
    Ok(Json(a.save_episode(&id, ep, "同步配音时长").await?))
}
async fn sync_bible(
    State(a): State<App>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    let mut ep = a.get("episodes", &id).await?;
    let s = a.get("series", ep["seriesId"].as_str().unwrap()).await?;
    let mut refs:Vec<String>=sqlx::query_scalar("SELECT id FROM assets WHERE series_id=$1 AND episode_id IS NULL AND kind IN ('style','story','character','scene')").bind(s["id"].as_str()).fetch_all(&a.db).await?;
    if let Some(existing) = ep["bible"]["referenceIds"].as_array() {
        for aid in existing.iter().filter_map(Value::as_str) {
            if !refs.iter().any(|id| id == aid) {
                refs.push(aid.to_owned())
            }
        }
    }
    ep["bible"] = json!({"style":s["style"],"characters":s["characters"],"scenes":s["scenes"],"referenceIds":refs});
    ep["revision"] = b["revision"].clone();
    Ok(Json(a.save_episode(&id, ep, "同步作品设定").await?))
}
async fn versions(State(a): State<App>, Path(id): Path<String>) -> AResult<Json<Value>> {
    let v: Vec<Value> = sqlx::query_scalar(
        "SELECT data FROM versions WHERE episode_id=$1 ORDER BY created_at DESC LIMIT 50",
    )
    .bind(id)
    .fetch_all(&a.db)
    .await?;
    Ok(Json(json!(v)))
}
async fn restore(
    State(a): State<App>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    let v = a.get("versions", &string(&b, "versionId")).await?;
    if v["episodeId"] != id {
        bail!("版本不属于当前剧集")
    };
    let mut ep = v["snapshot"].clone();
    ep["revision"] = b["revision"].clone();
    Ok(Json(a.save_episode(&id, ep, "恢复历史版本").await?))
}
async fn job_action(
    State(a): State<App>,
    Path((id, action)): Path<(String, String)>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    if action == "apply" {
        return Ok(Json(
            crate::jobs::apply(&a, &id, b["revision"].as_i64().unwrap_or(0)).await?,
        ));
    };
    let sql = match action.as_str() {
        "cancel" => {
            "UPDATE jobs SET state='cancelled',updated_at=now() WHERE id=$1 AND state='queued' RETURNING id"
        }
        "resume" => {
            "UPDATE jobs SET state='waiting_remote',next_poll_at=now(),updated_at=now() WHERE id=$1 AND remote_id IS NOT NULL AND state IN ('failed','interrupted') RETURNING id"
        }
        _ => bail!("操作不支持"),
    };
    let found: Option<String> = sqlx::query_scalar(sql)
        .bind(id)
        .fetch_optional(&a.db)
        .await?;
    if found.is_none() {
        bail!("当前任务状态不允许此操作")
    };
    Ok(Json(json!({"ok":true})))
}
async fn generate_reference_cards(State(a): State<App>, Path(id): Path<String>) -> AResult<Json<Value>> {
    Ok(Json(card_generation::enqueue(&a, &id).await?))
}
async fn create_reference_card(State(a): State<App>, Path(id): Path<String>, Json(b): Json<Value>) -> AResult<Json<Value>> {
    Ok(Json(reference_cards::save(&a, &id, None, b).await?))
}
async fn edit_reference_card(State(a): State<App>, Path((id, card)): Path<(String, String)>, Json(b): Json<Value>) -> AResult<Json<Value>> {
    Ok(Json(reference_cards::save(&a, &id, Some(&card), b).await?))
}
async fn remove_reference_card(State(a): State<App>, Path((id, card)): Path<(String, String)>, Json(b): Json<Value>) -> AResult<Json<Value>> {
    Ok(Json(reference_cards::remove(&a, &id, &card, b["revision"].as_i64().unwrap_or(0)).await?))
}
async fn upload(
    State(a): State<App>,
    Query(q): Query<HashMap<String, String>>,
    body: axum::body::Bytes,
) -> AResult<Json<Value>> {
    let sid = q.get("seriesId").ok_or(anyhow!("缺少作品"))?;
    a.get("series", sid).await?;
    let eid = q.get("episodeId").filter(|v| !v.is_empty());
    if let Some(e) = eid {
        if a.get("episodes", e).await?["seriesId"] != *sid {
            bail!("剧集归属错误")
        }
    }
    let kind = q.get("kind").map(String::as_str).unwrap_or("image");
    if ![
        "style",
        "story",
        "character",
        "scene",
        "card_reference",
        "image",
        "video",
        "voice",
        "bgm",
    ]
    .contains(&kind)
    {
        bail!("用途不支持")
    };
    let name = q.get("name").ok_or(anyhow!("缺少文件名"))?;
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        _ => bail!("素材格式不支持"),
    };
    if body.is_empty() {
        bail!("文件为空")
    };
    if ["style", "story", "character", "scene", "card_reference", "image"].contains(&kind)
        && !mime.starts_with("image/")
    {
        bail!("此用途需要图片")
    };
    let dir = a.data.join("uploads");
    tokio::fs::create_dir_all(&dir).await?;
    let file = dir.join(format!("{}.{}", uid(), ext));
    tokio::fs::write(&file, body).await?;
    let outcome=async{let p=crate::production::probe(&file).await?;if mime.starts_with("image/")&&!matches!(p["videoCodec"].as_str(),Some("png"|"mjpeg"|"webp")){bail!("文件内容不是有效图片")};if mime.starts_with("video/")&&p["hasVideo"]!=true{bail!("文件没有视频")};if mime.starts_with("audio/")&&p["hasAudio"]!=true{bail!("文件没有音轨")};if p["width"].as_u64().unwrap_or(0)*p["height"].as_u64().unwrap_or(0)>50_000_000{bail!("图片尺寸过大")};if let Some(shot)=q.get("shotId").filter(|s|!s.is_empty()){let ep=a.get("episodes",eid.ok_or(anyhow!("缺少剧集"))?).await?;if !ep["shots"].as_array().unwrap().iter().any(|s|s["id"]==*shot){bail!("分镜不存在")}}a.register(&file,json!({"seriesId":sid,"episodeId":eid,"shotId":q.get("shotId"),"kind":kind,"name":name,"mime":mime,"note":q.get("note").cloned().unwrap_or_default()})).await}.await;
    let _ = tokio::fs::remove_file(file).await;
    Ok(Json(outcome?))
}
async fn edit_asset(
    State(a): State<App>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> AResult<Json<Value>> {
    let mut d = a.get("assets", &id).await?;
    for k in ["name", "note"] {
        if b[k].is_string() {
            d[k] = b[k].clone();
        }
    }
    sqlx::query("UPDATE assets SET data=$2 WHERE id=$1")
        .bind(id)
        .bind(&d)
        .execute(&a.db)
        .await?;
    Ok(Json(d))
}
async fn media(
    State(a): State<App>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> AResult<Response> {
    let d = a.get("assets", &id).await?;
    let mut req = axum::http::Request::builder()
        .uri("/")
        .body(Body::empty())?;
    *req.headers_mut() = headers;
    let res = ServeFile::new(a.asset_path(&d)?).try_call(req).await?;
    let mut response = res.into_response();
    if q.contains_key("download") {
        let name = string(&d, "file");
        let ext = std::path::Path::new(&name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("bin");
        let value = format!("attachment; filename=\"export.{ext}\"");
        response
            .headers_mut()
            .insert(axum::http::header::CONTENT_DISPOSITION, value.parse()?);
    }
    Ok(response)
}
async fn events(
    State(a): State<App>,
    Query(q): Query<HashMap<String, String>>,
) -> Sse<impl futures_util::Stream<Item = std::result::Result<Event, Infallible>>> {
    let cursor = q
        .get("after")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    let stream = futures_util::stream::unfold((a, cursor), |(a, mut cursor)| async move {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let rows:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('id',id,'kind',kind,'episodeId',episode_id,'data',data) FROM events WHERE id>$1 ORDER BY id LIMIT 100").bind(cursor).fetch_all(&a.db).await.unwrap_or_default();
        if let Some(last) = rows.last() {
            cursor = last["id"].as_i64().unwrap_or(cursor)
        }
        Some((
            Ok(Event::default()
                .id(cursor.to_string())
                .event("state")
                .data(json!({"events":rows}).to_string())),
            (a, cursor),
        ))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}
async fn agent_run(State(a): State<App>, Path(id): Path<String>) -> AResult<Json<Value>> {
    let steps:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('id',id,'ordinal',ordinal,'kind',kind,'state',state,'input',input,'output',output,'error',error) FROM agent_steps WHERE run_id=$1 ORDER BY ordinal").bind(id).fetch_all(&a.db).await?;
    Ok(Json(json!({"steps":steps})))
}
async fn demo(State(a): State<App>) -> AResult<Json<Value>> {
    let s=a.create_series(json!({"title":"雨夜来信 · 媒体链路演示","premise":"演示素材验证，不代表AI生成效果","style":"程序生成色卡，非AI画面","characters":"小满、哥哥","scenes":"雨夜旧书店"})).await?;
    let e = a
        .create_episode(
            s["id"].as_str().unwrap(),
            json!({"title":"第1集 · 没有邮票的信"}),
        )
        .await?;
    let j = crate::jobs::enqueue(&a, e["id"].as_str().unwrap(), "demo", json!({})).await?;
    Ok(Json(json!({"series":s,"episode":e,"job":j})))
}
