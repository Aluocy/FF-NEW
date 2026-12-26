use crate::domain::string;
use crate::*;
use anyhow::{Result, anyhow, bail};
use engine::capability::{ToolCall, ToolResult};
use engine::model::{
    ModelChunkSink, ModelCompletionInput, ModelCompletionResult, ModelMessage, ModelRole,
    ModelUsage,
};
#[derive(Clone)]
struct TextSupply {
    app: App,
    job_id: String,
    config: Value,
    references: Vec<Value>,
}
#[anchor::async_trait]
impl engine::model::Supply for TextSupply {
    async fn health(&self) -> anchor::Result<()> {
        Ok(())
    }
    async fn chat_completion(
        &self,
        input: ModelCompletionInput,
    ) -> anchor::Result<ModelCompletionResult> {
        self.request(input)
            .await
            .map_err(|e| anchor::Error::_unexpected(e))
    }
    async fn chat_completion_stream(
        &self,
        input: ModelCompletionInput,
        sink: &mut dyn ModelChunkSink,
    ) -> anchor::Result<ModelCompletionResult> {
        let result = self.chat_completion(input).await?;
        sink.push_text(&result.message.text_content())?;
        Ok(result)
    }
}
#[derive(Clone, Copy)]
enum TextProtocol {
    ChatCompletions,
    Responses,
}
impl TextProtocol {
    fn from_settings(p: &Value) -> Result<Self> {
        match p["protocol"].as_str().unwrap_or_default() {
            "" | "chat_completions" => Ok(Self::ChatCompletions),
            "responses" => Ok(Self::Responses),
            _ => bail!("文本模型接口协议无效"),
        }
    }
    fn endpoint(self) -> &'static str {
        match self {
            Self::ChatCompletions => "/chat/completions",
            Self::Responses => "/responses",
        }
    }
    fn text_part(self, text: String) -> Value {
        let kind = match self {
            Self::ChatCompletions => "text",
            Self::Responses => "input_text",
        };
        json!({"type":kind,"text":text})
    }
    fn image_part(self, url: String) -> Value {
        match self {
            Self::ChatCompletions => json!({"type":"image_url","image_url":{"url":url}}),
            Self::Responses => json!({"type":"input_image","image_url":url,"detail":"auto"}),
        }
    }
    fn body(self, model: &str, messages: Vec<Value>) -> Value {
        match self {
            Self::ChatCompletions => json!({"model":model,"messages":messages,"temperature":0.7}),
            Self::Responses => {
                let (system, input): (Vec<_>, Vec<_>) = messages.into_iter()
                    .partition(|message| message["role"] == "system");
                let instructions = system.iter().map(|m| string(m, "content")).collect::<Vec<_>>().join("\n\n");
                json!({"model":model,"instructions":instructions,"input":input,"store":false,"stream":true})
            }
        }
    }
    async fn response(self, response: reqwest::Response) -> Result<Value> {
        if matches!(self, Self::Responses)
            && response.headers().get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.split(';').next() == Some("text/event-stream"))
        {
            return read_responses_stream(response).await;
        }
        response.json().await.map_err(|_| anyhow!("模型返回了无法读取的 JSON"))
    }
    fn read(self, raw: &Value) -> Result<(String, ModelUsage)> {
        let usage = &raw["usage"];
        let (content, input, output) = match self {
            Self::ChatCompletions => (
                string(&raw["choices"][0]["message"], "content"),
                "prompt_tokens",
                "completion_tokens",
            ),
            Self::Responses => {
                if let Some(status) = raw["status"].as_str() {
                    if status != "completed" {
                        if raw["incomplete_details"]["reason"] == "max_output_tokens" {
                            bail!("Responses 达到输出长度限制，模型未完成");
                        }
                        bail!("Responses 未完成：{status}");
                    }
                }
                let mut content = String::new();
                let mut refused = false;
                for message in raw["output"].as_array().into_iter().flatten() {
                    if message["type"] != "message" {
                        continue;
                    }
                    for part in message["content"].as_array().into_iter().flatten() {
                        match part["type"].as_str() {
                            Some("output_text") => content.push_str(&string(part, "text")),
                            Some("refusal") => refused = true,
                            _ => {}
                        }
                    }
                }
                if content.trim().is_empty() && refused {
                    bail!("Responses 模型拒绝生成");
                }
                (content, "input_tokens", "output_tokens")
            }
        };
        if content.trim().is_empty() {
            bail!("模型未返回文本");
        }
        let count = |name: &str| usage[name].as_u64().and_then(|n| u32::try_from(n).ok());
        Ok((content, ModelUsage {
            input_tokens: count(input),
            output_tokens: count(output),
            total_tokens: count("total_tokens"),
        }))
    }
}
// Wait for the complete response so the production engine can validate its JSON candidate.
async fn read_responses_stream(mut response: reqwest::Response) -> Result<Value> {
    let mut pending = Vec::new();
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| anyhow!("Responses 流在完成前中断"))? {
        pending.extend_from_slice(&chunk);
        let mut consumed = 0;
        for line in pending.split_inclusive(|b| *b == b'\n') {
            let Some(line_text) = line.strip_suffix(b"\n") else { break };
            consumed += line.len();
            let line_text = line_text.strip_suffix(b"\r").unwrap_or(line_text);
            if let Some(value) = line_text.strip_prefix(b"data:") {
                if !data.is_empty() {
                    data.push(b'\n');
                }
                data.extend_from_slice(value.strip_prefix(b" ").unwrap_or(value));
            } else if line_text.is_empty() && !data.is_empty() {
                if data == b"[DONE]" {
                    bail!("Responses 流在收到最终响应前结束");
                }
                let event: Value = serde_json::from_slice(&data)
                    .map_err(|_| anyhow!("Responses 返回了无法读取的流式事件"))?;
                data.clear();
                match event["type"].as_str() {
                    Some("response.completed" | "response.incomplete" | "response.failed") => {
                        return event.get("response").cloned().ok_or(anyhow!("Responses 缺少最终响应"));
                    }
                    Some("error") => bail!("Responses 上游返回流式错误"),
                    _ => {}
                }
            }
        }
        pending.drain(..consumed);
        if pending.len() + data.len() > 8 * 1024 * 1024 {
            bail!("Responses 单条流式事件超过 8MB");
        }
    }
    bail!("Responses 流在收到最终响应前结束")
}
pub fn check_text_settings(p: &Value) -> Result<()> {
    configured(p, TextProtocol::from_settings(p)?.endpoint())?;
    Ok(())
}
impl TextSupply {
    async fn request(&self, input: ModelCompletionInput) -> Result<ModelCompletionResult> {
        let p = &self.config;
        let protocol = TextProtocol::from_settings(p)?;
        let (url, key, model) = configured(p, protocol.endpoint())?;
        throttle(&self.app, p).await?;
        let mut messages: Vec<Value> = input.messages.iter().map(|m| {
            let role = match m.role {
                ModelRole::System => "system",
                ModelRole::Assistant => "assistant",
                ModelRole::User => "user",
            };
            json!({"role":role,"content":m.text_content()})
        }).collect();
        if let Some(message) = messages.iter_mut().rev().find(|m| p["vision"] == true && m["role"] == "user") {
            let mut parts = vec![protocol.text_part(string(message, "content"))];
            for a in self
                .references
                .iter()
                .filter(|a| string(a, "mime").starts_with("image/"))
                .take(6)
            {
                let bytes = tokio::fs::read(self.app.asset_path(a)?).await?;
                if bytes.len() > 8 * 1024 * 1024 {
                    bail!("视觉参考图超过8MB")
                };
                use base64::Engine;
                parts.push(protocol.text_part(format!(
                    "参考ID={}，用途={}，说明={}",
                    string(a, "id"), string(a, "kind"), reference_cards::image_usage(a)
                )));
                parts.push(protocol.image_part(format!(
                    "data:{};base64,{}", string(a, "mime"),
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                )));
            }
            if parts.len() > 1 {
                message["content"] = json!(parts);
            }
        }
        let cid = uid();
        sqlx::query("INSERT INTO model_calls(id,job_id,provider,model,state) VALUES($1,$2,$3,$4,'submitting')").bind(&cid).bind(&self.job_id).bind(string(p,"baseUrl")).bind(&model).execute(&self.app.db).await?;
        let response = self
            .app
            .http
            .post(url)
            .bearer_auth(key)
            .json(&protocol.body(&model, messages))
            .send()
            .await;
        let response = match response {
            Ok(r) => r,
            Err(_) => {
                sqlx::query("UPDATE model_calls SET state='submission_unknown' WHERE id=$1")
                    .bind(&cid)
                    .execute(&self.app.db)
                    .await?;
                bail!("SUBMISSION_UNKNOWN:文本请求中断，先核对用量，不能自动重发")
            }
        };
        if !response.status().is_success() {
            sqlx::query("UPDATE model_calls SET state='failed' WHERE id=$1")
                .bind(&cid)
                .execute(&self.app.db)
                .await?;
            bail!("模型返回HTTP {}", response.status())
        };
        let raw = protocol.response(response).await;
        let result = raw.as_ref().map_err(|e| anyhow!("{e}")).and_then(|raw| protocol.read(raw));
        sqlx::query("UPDATE model_calls SET state=$2,usage=$3 WHERE id=$1")
            .bind(cid)
            .bind(if result.is_ok() { "succeeded" } else { "failed" })
            .bind(raw.as_ref().ok().map(|v| &v["usage"]))
            .execute(&self.app.db)
            .await?;
        let (content, usage) = result?;
        Ok(ModelCompletionResult {
            message: ModelMessage::text(ModelRole::Assistant, content),
            provider: string(p, "baseUrl"),
            model,
            usage,
        })
    }
}
#[derive(Clone)]
struct ProductionSupply {
    app: App,
    job: Value,
    run_id: String,
    model: engine::model::Engine,
}
#[anchor::async_trait]
impl engine::production::Supply for ProductionSupply {
    async fn health(&self) -> anchor::Result<()> {
        Ok(())
    }
    async fn complete(&self, messages: Vec<ModelMessage>) -> anchor::Result<String> {
        let result = self
            .model
            .chat_completion(ModelCompletionInput {
                messages,
                enable_thinking: Some(false),
            })
            .await?;
        Ok(result.message.text_content())
    }
    async fn execute(&self, call: ToolCall) -> anchor::Result<ToolResult> {
        let output = if call.tool_name == "get_production_context" {
            {
                let mut context = self.job["input"].clone();
                context.as_object_mut().unwrap().remove("providers");
                Ok(context)
            }
        } else if call.tool_name == "save_candidate" {
            validate_candidate(&self.job, call.arguments)
        } else {
            Err(anyhow!("工具不在白名单"))
        };
        Ok(match output {
            Ok(v) => ToolResult {
                tool_name: call.tool_name,
                success: true,
                content: v.to_string(),
                error: None,
                metadata: v,
            },
            Err(e) => ToolResult {
                tool_name: call.tool_name,
                success: false,
                content: String::new(),
                error: Some(e.to_string()),
                metadata: json!({}),
            },
        })
    }
    async fn checkpoint(
        &self,
        ordinal: usize,
        kind: String,
        input: Value,
        output: Value,
    ) -> anchor::Result<()> {
        sqlx::query("INSERT INTO agent_steps(id,run_id,ordinal,kind,state,input,output) VALUES($1,$2,$3,$4,'succeeded',$5,$6) ON CONFLICT(run_id,ordinal) DO NOTHING").bind(uid()).bind(&self.run_id).bind(ordinal as i32).bind(kind).bind(input).bind(output).execute(&self.app.db).await.map_err(|e|anchor::Error::_unexpected(e))?;
        Ok(())
    }
}
fn validate_candidate(job: &Value, mut v: Value) -> Result<Value> {
    if job["type"] == "card_plan" {
        return card_generation::validate_plan(job, &v);
    }
    if job["type"] == "script" {
        if v["script"].as_str().map(str::len).unwrap_or(0) < 6 {
            bail!("script须为完整剧本文本")
        };
        v["summary"] = json!(string(&v, "summary"));
    } else {
        let shots = v["shots"]
            .as_array_mut()
            .ok_or(anyhow!("shots须为分镜数组"))?;
        if shots.is_empty() {
            bail!("分镜不能为空")
        };
        let preview = job["type"] == "preview_storyboard";
        if preview && shots.len() > 3 { bail!("试片分镜最多允许 3 镜") }
        for (i, s) in shots.iter_mut().enumerate() {
            if preview {
                for k in ["imagePrompt", "videoPrompt"] {
                    if string(s, k).trim().is_empty() { bail!("试片镜头必须有首帧提示词和视频提示词") }
                }
                s["duration"] = job["input"]["previewSeconds"].clone();
                for k in ["imageAssetId", "videoAssetId", "audioAssetId"] { s[k] = json!(""); }
            }
            s["id"] = json!(uid());
            s["order"] = json!(i + 1);
            for k in [
                "title",
                "visual",
                "imagePrompt",
                "videoPrompt",
                "narration",
                "subtitle",
                "imageAssetId",
                "videoAssetId",
                "audioAssetId",
            ] {
                if !s[k].is_string() {
                    s[k] = json!("")
                }
            }
            s["trimIn"] = json!(0);
            if !s["referenceIds"].is_array() {
                s["referenceIds"] = json!([])
            }
        }
        crate::domain::validate_episode(&json!({"shots":shots}))?;
        let total: f64 = shots
            .iter()
            .map(|s| s["duration"].as_f64().unwrap_or(0.0))
            .sum();
        let target = job["input"]["series"]["targetSeconds"]
            .as_f64()
            .unwrap_or(60.0);
        if !preview && (total - target).abs() > 2.0 {
            bail!("总时长{total}秒不符合目标{target}秒")
        };
        let allowed: Vec<&str> = job["input"]["references"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v["id"].as_str()).collect())
            .unwrap_or_default();
        for s in shots {
            let refs = s["referenceIds"].as_array().unwrap();
            if refs
                .iter()
                .any(|r| !allowed.contains(&r.as_str().unwrap_or("")))
            {
                bail!("参考图ID不属于已绑定素材")
            }
        }
    }
    v["sourceRevision"] = job["input"]["episode"]["revision"].clone();
    Ok(v)
}
pub async fn text(app: &App, job: &Value) -> Result<Value> {
    let p = job["input"]["providers"]["text"].clone();
    check_text_settings(&p)?;
    let rid = uid();
    sqlx::query("INSERT INTO agent_runs(id,job_id,episode_id,role,state,input) VALUES($1,$2,$3,$4,'running',$5)").bind(&rid).bind(string(job,"id")).bind(string(job,"episodeId")).bind(string(job,"type")).bind({let mut v=job["input"].clone();v.as_object_mut().unwrap().remove("providers");v}).execute(&app.db).await?;
    let model = engine::model::Engine::new(Arc::new(TextSupply {
        app: app.clone(),
        job_id: string(job, "id"),
        config: p,
        references: job["input"]["references"]
            .as_array()
            .cloned()
            .unwrap_or_default(),
    }));
    let agent = engine::production::Engine::new(Arc::new(ProductionSupply {
        app: app.clone(),
        job: job.clone(),
        run_id: rid.clone(),
        model,
    }));
    let task = if job["type"] == "card_plan" {
        card_generation::PLAN_PROMPT
    } else if job["type"] == "script" {
        "生成约目标时长的本集剧本，候选字段script和summary。结合前集摘要、角色与画风，包含开场钩子、冲突、结尾悬念。"
    } else if job["type"] == "preview_storyboard" {
        "只根据 episode.script 中所选文字写 1–3 个独立试片镜头，只覆盖选段范围。不要扩写成整集。返回 shots 数组，每镜填写 title、visual、imagePrompt、videoPrompt、narration、subtitle、referenceIds。previewSeconds 是每镜时长；将动作控制在该时长。参考ID只能使用上下文已提供的素材。只选择本镜画面实际需要的人物身份、服装状态和道具视图。"
    } else {
        "将已保存剧本拆成8–12个可生产镜头，总时长符合targetSeconds（容差2秒）。候选字段shots，每镜包含title,visual,imagePrompt,videoPrompt,narration,subtitle,duration,referenceIds。静态首帧与动作提示词分开。参考ID只能选上下文已提供ID。只选择本镜画面实际需要的人物身份、服装状态和道具视图。"
    };
    let result = agent.run(task.into()).await.map_err(|e| anyhow!("{e}"));
    let (state, output) = match &result {
        Ok(v) => ("succeeded", v.clone()),
        Err(e) => ("failed", json!({"error":e.to_string()})),
    };
    sqlx::query("UPDATE agent_runs SET state=$2,output=$3,updated_at=now() WHERE id=$1")
        .bind(rid)
        .bind(state)
        .bind(output)
        .execute(&app.db)
        .await?;
    result
}
pub fn configured(p: &Value, suffix: &str) -> Result<(String, String, String)> {
    let base = string(p, "baseUrl");
    let key = string(p, "apiKey");
    let model = string(p, "model");
    if base.is_empty() || key.is_empty() || model.is_empty() {
        bail!("模型待配置：请填写baseURL、模型ID和API Key")
    };
    let url = format!("{}{}", base.trim_end_matches('/'), suffix);
    let parsed = reqwest::Url::parse(&url)?;
    if !["https", "http"].contains(&parsed.scheme()) {
        bail!("模型地址必须为HTTP(S)")
    };
    Ok((url, key, model))
}
pub async fn image(app: &App, job: &Value, dir: &std::path::Path) -> Result<Value> {
    let p = job["input"]["providers"]["image"].clone();
    let ep = &job["input"]["episode"];
    let shot = ep["shots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == job["input"]["shotId"])
        .ok_or(anyhow!("分镜不存在"))?;
    let refs: Vec<&Value> = job["input"]["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| {
            shot["referenceIds"]
                .as_array()
                .map(|v| v.contains(&r["id"]))
                .unwrap_or(false)
        })
        .collect();
    let prompt = format!(
        "画风：{}\n人物：{}\n场景：{}\n镜头：{}",
        string(&ep["bible"], "style"),
        string(&ep["bible"], "characters"),
        string(&ep["bible"], "scenes"),
        string(shot, "imagePrompt")
    );
    let prompt = if refs.iter().any(|r| !r["referenceCard"].is_null()) {
        let guidance = refs.iter().enumerate().map(|(index, r)| {
            format!("参考图 {}（{}）：{}", index + 1, string(r, "name"), reference_cards::image_usage(r))
        }).collect::<Vec<_>>().join("
");
        format!("{prompt}
参考图按以下用途使用。依据镜头描述生成一张完整画面，组合图中的视角属于同一主体。
{guidance}")
    } else {
        prompt
    };
    let file = request_image(app, &p, &prompt, &refs, dir).await?;
    app.register(&file,json!({"seriesId":job["input"]["series"]["id"],"episodeId":job["episodeId"],"shotId":shot["id"],"kind":if job["type"] == "preview_image" {"preview_image"} else {"image"},"mime":"image/png","name":format!("{}-候选.png",string(shot,"title")),"jobId":job["id"]})).await.map(|a|json!({"assetId":a["id"],"sourceRevision":ep["revision"]}))
}
pub(crate) async fn request_image(app: &App, p: &Value, prompt: &str, refs: &[&Value], dir: &std::path::Path) -> Result<std::path::PathBuf> {
    let (url, key, model) = configured(
        p,
        if refs.is_empty() {
            "/images/generations"
        } else {
            "/images/edits"
        },
    )?;
    let mut req = app.http.post(url).bearer_auth(key);
    if refs.is_empty() {
        req = req.json(&json!({"model":model,"prompt":prompt,"n":1,"size":"1024x1024"}));
    } else {
        if p["mode"] != "edits" {
            bail!("已绑定参考图，需要支持多图的images/edits接口")
        };
        let mut form = reqwest::multipart::Form::new()
            .text("model", model)
            .text("prompt", prompt.to_owned());
        for r in refs {
            let bytes = tokio::fs::read(app.asset_path(r)?).await?;
            form = form.part(
                "image[]",
                reqwest::multipart::Part::bytes(bytes)
                    .file_name(string(r, "name"))
                    .mime_str(&string(r, "mime"))?,
            );
        }
        req = req.multipart(form);
    }
    let response = req
        .send()
        .await
        .map_err(|_| anyhow!("SUBMISSION_UNKNOWN:图片请求中断，请先核对上游用量"))?;
    if !response.status().is_success() {
        bail!("图片服务HTTP {}", response.status())
    };
    let raw: Value = response.json().await?;
    let file = dir.join("image.png");
    if let Some(b64) = raw["data"][0]["b64_json"].as_str() {
        use base64::Engine;
        tokio::fs::write(
            &file,
            base64::engine::general_purpose::STANDARD.decode(b64)?,
        )
        .await?;
    } else {
        download(
            app,
            raw["data"][0]["url"]
                .as_str()
                .ok_or(anyhow!("图片响应缺少data[0]"))?,
            &file,
        )
        .await?;
    }
    Ok(file)
}

pub async fn download(_app: &App, url: &str, file: &std::path::Path) -> Result<()> {
    use futures_util::StreamExt;
    let u = reqwest::Url::parse(url)?;
    if !["http", "https"].contains(&u.scheme()) {
        bail!("下载地址无效")
    };
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .timeout(std::time::Duration::from_secs(240))
        .build()?;
    let r = client.get(u).send().await?.error_for_status()?;
    let mut stream = r.bytes_stream();
    use tokio::io::AsyncWriteExt;
    let mut out = tokio::fs::File::create(file).await?;
    let mut size = 0;
    while let Some(bytes) = stream.next().await {
        let bytes = bytes?;
        size += bytes.len();
        if size > 512 * 1024 * 1024 {
            bail!("素材超过512MB")
        };
        out.write_all(&bytes).await?;
    }
    Ok(())
}
pub fn select<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.').try_fold(v, |v, k| {
        if let Ok(i) = k.parse::<usize>() {
            v.get(i)
        } else {
            v.get(k)
        }
    })
}
pub fn template(v: &Value, vars: &std::collections::HashMap<&str, String>) -> Value {
    match v {
        Value::String(s) => {
            let mut s = s.clone();
            for (k, v) in vars {
                s = s.replace(&format!("{{{{{k}}}}}"), v)
            }
            json!(s)
        }
        Value::Array(a) => Value::Array(a.iter().map(|v| template(v, vars)).collect()),
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, v)| (k.clone(), template(v, vars)))
                .collect(),
        ),
        v => v.clone(),
    }
}
pub(crate) fn video_config(p: &Value, first_frame: bool) -> Result<(String, String, String)> {
    let a = &p["adapter"];
    if !string(a, "statusPath").contains("{id}")
        || string(a, "idPath").is_empty()
        || string(a, "statePath").is_empty()
        || string(a, "urlPath").is_empty()
        || !a["body"].is_object()
        || a["successStates"]
            .as_array()
            .map(Vec::is_empty)
            .unwrap_or(true)
        || a["failureStates"]
            .as_array()
            .map(Vec::is_empty)
            .unwrap_or(true)
    {
        bail!("视频适配器不完整：必须先配置提交、查询、状态及结果协议")
    };
    if first_frame && !a["body"].to_string().contains("{{imageDataUrl}}") {
        bail!("视频模板未发送已采用首帧，不能忽略参考素材")
    }
    configured(p, a["submitPath"].as_str().filter(|s| !s.is_empty()).ok_or(anyhow!("视频待配置：缺少提交/查询协议"))?)
}

pub async fn video_submit(app: &App, job: &Value) -> Result<String> {
    let p = &job["input"]["providers"]["video"];
    let a = &p["adapter"];
    let shot = job["input"]["episode"]["shots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == job["input"]["shotId"])
        .ok_or(anyhow!("镜头不存在"))?;
    let first = shot["imageAssetId"].as_str().filter(|s| !s.is_empty());
    let (url, key, model) = video_config(p, first.is_some())?;
    let mut image = String::new();
    if let Some(id) = first {
        let asset = app.get("assets", id).await?;
        use base64::Engine;
        image = format!(
            "data:{};base64,{}",
            string(&asset, "mime"),
            base64::engine::general_purpose::STANDARD
                .encode(tokio::fs::read(app.asset_path(&asset)?).await?)
        );
    }
    let vars = std::collections::HashMap::from([
        ("model", model),
        ("prompt", string(shot, "videoPrompt")),
        ("duration", shot["duration"].to_string()),
        ("imageDataUrl", image),
    ]);
    let body = template(&a["body"], &vars);
    let r = app
        .http
        .post(url)
        .bearer_auth(key)
        .json(&body)
        .send()
        .await
        .map_err(|_| anyhow!("SUBMISSION_UNKNOWN:视频提交中断，先查回或核对用量"))?;
    if !r.status().is_success() {
        bail!("视频服务HTTP {}", r.status())
    };
    let raw: Value = r.json().await?;
    let id = select(&raw, a["idPath"].as_str().unwrap_or("id"))
        .and_then(Value::as_str)
        .ok_or(anyhow!("SUBMISSION_UNKNOWN:响应缺少远端ID，不得直接重发"))?;
    Ok(id.into())
}
pub async fn video_poll(app: &App, job: &Value, dir: &std::path::Path) -> Result<Option<Value>> {
    let p = job["input"]["providers"]["video"].clone();
    let a = &p["adapter"];
    let path = string(a, "statusPath").replace("{id}", &string(job, "remoteId"));
    let (url, key, _) = configured(&p, &path)?;
    let raw: Value = app
        .http
        .get(url)
        .bearer_auth(key)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let state = select(&raw, &string(a, "statePath"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if a["failureStates"]
        .as_array()
        .map(|s| s.contains(&json!(state)))
        .unwrap_or(false)
    {
        bail!("上游视频任务失败")
    };
    if !a["successStates"]
        .as_array()
        .map(|s| s.contains(&json!(state)))
        .unwrap_or(false)
    {
        return Ok(None);
    };
    let url = select(&raw, &string(a, "urlPath"))
        .and_then(Value::as_str)
        .ok_or(anyhow!("成功任务缺少下载地址"))?;
    let file = dir.join("video.mp4");
    download(app, url, &file).await?;
    let asset=app.register(&file,json!({"seriesId":job["input"]["series"]["id"],"episodeId":job["episodeId"],"shotId":job["input"]["shotId"],"kind":if job["type"] == "preview_video" {"preview_video"} else {"video"},"mime":"video/mp4","name":if job["type"] == "preview_video" {"试片视频.mp4"} else {"生成视频.mp4"},"jobId":job["id"]})).await?;
    if asset["hasVideo"] != true {
        bail!("结果不是有效视频")
    };
    Ok(Some(
        json!({"assetId":asset["id"],"sourceRevision":job["input"]["episode"]["revision"]}),
    ))
}

pub async fn speech(app: &App, job: &Value, dir: &std::path::Path) -> Result<Value> {
    let p = &job["input"]["providers"]["tts"];
    let (url, key, model) = configured(p, "/audio/speech")?;
    let voice = string(p, "voice");
    if voice.is_empty() {
        bail!("请填写TTS音色ID")
    };
    let ep = &job["input"]["episode"];
    let mut voices = vec![];
    for (i, shot) in ep["shots"].as_array().unwrap().iter().enumerate() {
        let text = string(shot, "narration");
        if text.trim().is_empty() {
            continue;
        }
        throttle(app, p).await?;
        let r = app
            .http
            .post(&url)
            .bearer_auth(&key)
            .json(&json!({"model":model,"input":text,"voice":voice,"response_format":"wav"}))
            .send()
            .await
            .map_err(|_| anyhow!("SUBMISSION_UNKNOWN:TTS请求中断，请先核对用量"))?
            .error_for_status()?;
        let file = dir.join(format!("voice-{i}.wav"));
        tokio::fs::write(&file, r.bytes().await?).await?;
        let asset=app.register(&file,json!({"seriesId":ep["seriesId"],"episodeId":ep["id"],"shotId":shot["id"],"kind":"voice","mime":"audio/wav","name":"模型配音.wav","sourceText":text,"jobId":job["id"]})).await?;
        voices
            .push(json!({"shotId":shot["id"],"assetId":asset["id"],"duration":asset["duration"]}));
    }
    if voices.is_empty() {
        bail!("没有旁白文本")
    }
    Ok(json!({"voices":voices,"sourceRevision":ep["revision"]}))
}

async fn throttle(app: &App, p: &Value) -> Result<()> {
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
    let settings = app.settings().await?;
    let ok: i64 = if let Some(redis) = &app.redis {
        let mut c = redis.get_multiplexed_async_connection().await
            .map_err(|_| anyhow!("Redis不可用，暂停新模型请求"))?;
        redis::Script::new("local n=redis.call('INCR',KEYS[1]); if n==1 then redis.call('EXPIRE',KEYS[1],60) end; return n")
            .key(format!("ai_video:rpm:{digest}")).invoke_async(&mut c).await?
    } else {
        sqlx::query_scalar(
            "INSERT INTO desktop_media_rate (key, started, count) VALUES ($1, now(), 1)
             ON CONFLICT (key) DO UPDATE SET
               started = CASE WHEN desktop_media_rate.started <= now() - interval '60 seconds' THEN now() ELSE desktop_media_rate.started END,
               count = CASE WHEN desktop_media_rate.started <= now() - interval '60 seconds' THEN 1 ELSE desktop_media_rate.count + 1 END
             RETURNING count",
        ).bind(digest).fetch_one(&app.db).await?
    };
    if ok > settings["rate"]["rpm"].as_i64().unwrap_or(30) {
        bail!("模型请求达到共享RPM上限，请稍后继续")
    };
    Ok(())
}
