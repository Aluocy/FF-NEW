use crate::domain::string;
use crate::*;
use anyhow::{Result, anyhow, bail};
pub async fn probe(p: &std::path::Path) -> Result<Value> {
    let mut c =
        tokio::process::Command::new(std::env::var("FFPROBE_PATH").unwrap_or("ffprobe".into()));
    c.args([
        "-v",
        "error",
        "-show_format",
        "-show_streams",
        "-of",
        "json",
    ])
    .arg(p);
    #[cfg(windows)]
    c.creation_flags(0x08000000);
    let output = tokio::time::timeout(std::time::Duration::from_secs(30), c.output()).await??;
    if !output.status.success() {
        bail!("无法识别媒体文件")
    };
    let raw: Value = serde_json::from_slice(&output.stdout)?;
    let streams = raw["streams"].as_array().ok_or(anyhow!("没有媒体流"))?;
    let v = streams.iter().find(|s| s["codec_type"] == "video");
    let a = streams.iter().find(|s| s["codec_type"] == "audio");
    Ok(
        json!({"duration":raw["format"]["duration"].as_str().and_then(|s|s.parse::<f64>().ok()).unwrap_or(0.0),"width":v.map(|v|v["width"].clone()).unwrap_or(json!(0)),"height":v.map(|v|v["height"].clone()).unwrap_or(json!(0)),"hasVideo":v.is_some(),"hasAudio":a.is_some(),"videoCodec":v.map(|v|string(v,"codec_name")).unwrap_or_default()}),
    )
}
async fn request(a: &App, j: &Value, op: &str) -> Result<Value> {
    let assets = a
        .list("assets")
        .await?
        .into_iter()
        .filter(|v| v["seriesId"] == j["input"]["series"]["id"])
        .collect::<Vec<_>>();
    let task = json!({"jobId":j["id"],"operation":op,"episode":j["input"]["episode"],"series":j["input"]["series"],"assets":assets,"quality":j["input"]["quality"].as_str().unwrap_or("hd"),"allowSilent":j["input"]["allowSilent"].as_bool().unwrap_or(false)});
    if let Some(python) = std::env::var_os("CHIMON_CREATIVE_PYTHON") {
        use std::process::Stdio;
        use tokio::io::AsyncWriteExt;
        let mut cmd = tokio::process::Command::new(python);
        cmd.args(["-I","-B","-X","utf8"]).arg(a.root.join("media-worker/main.py")).arg("--desktop-worker")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let mut child = cmd.spawn().context("无法打开内置媒体处理器")?;
        child.stdin.take().unwrap().write_all(&serde_json::to_vec(&task)?).await?;
        let output = tokio::time::timeout(std::time::Duration::from_secs(1800),child.wait_with_output()).await??;
        if !output.status.success() {
            let msg = serde_json::from_slice::<String>(&output.stderr).unwrap_or_else(|_| String::from_utf8_lossy(&output.stderr).into_owned());
            bail!("媒体处理失败：{msg}");
        }
        return Ok(serde_json::from_slice(&output.stdout)?);
    }
    let token = std::env::var("MEDIA_TOKEN").context("请配置 MEDIA_TOKEN 并启动媒体服务")?;
    let response=a.http.post(std::env::var("MEDIA_URL").unwrap_or("http://127.0.0.1:4319/process".into())).header("x-media-token",token).timeout(std::time::Duration::from_secs(1800)).json(&task).send().await.map_err(|_|anyhow!("媒体服务未响应，请检查 Conda 媒体服务"))?;
    if !response.status().is_success() {
        let raw: Value = response.json().await.unwrap_or(json!({}));
        bail!("媒体处理失败：{}", raw["detail"])
    }
    Ok(response.json().await?)
}
pub async fn media(a: &App, j: &Value, op: &str) -> Result<Value> {
    let ep = &j["input"]["episode"];
    let s = &j["input"]["series"];
    if op == "narrate" && j["input"]["providers"]["tts"]["mode"] == "api" {
        return crate::providers::speech(a, j, &a.data.join("jobs").join(string(j, "id"))).await;
    }
    let mut r = request(a, j, op).await?;
    let dir = a.data.join("jobs").join(string(j, "id"));
    if op == "narrate" {
        let mut voices = vec![];
        for v in r["voices"].as_array().ok_or(anyhow!("配音结果为空"))? {
            let file = dir.join(v["file"].as_str().unwrap());
            let asset=a.register(&file,json!({"seriesId":s["id"],"episodeId":ep["id"],"shotId":v["shotId"],"kind":"voice","mime":"audio/wav","name":"镜头配音.wav","sourceText":v["sourceText"],"jobId":j["id"]})).await?;
            voices.push(
                json!({"shotId":v["shotId"],"assetId":asset["id"],"duration":asset["duration"]}),
            );
        }
        return Ok(json!({"voices":voices,"sourceRevision":ep["revision"]}));
    }
    for (field, key, kind, mime) in [
        ("video", "videoAssetId", "export", "video/mp4"),
        ("subtitle", "subtitleAssetId", "subtitle", "text/plain"),
        ("report", "reportAssetId", "report", "text/json"),
    ] {
        let name = r[field].as_str().ok_or(anyhow!("媒体输出缺少文件"))?;
        if name.contains('/') || name.contains('\\') {
            bail!("输出文件名无效")
        };
        let asset=a.register(&dir.join(name),json!({"seriesId":s["id"],"episodeId":ep["id"],"kind":kind,"mime":mime,"name":format!("{}-{name}",string(ep,"title")),"sourceRevision":ep["revision"],"jobId":j["id"]})).await?;
        r[key] = asset["id"].clone();
    }
    r["sourceRevision"] = ep["revision"].clone();
    Ok(r)
}
pub async fn demo(a: &App, j: &Value) -> Result<Value> {
    let r = request(a, j, "demo").await?;
    let mut ep = j["input"]["episode"].clone();
    let mut shots = vec![];
    let dir = a.data.join("jobs").join(string(j, "id"));
    for (i, s) in r["shots"].as_array().unwrap().iter().enumerate() {
        let mut shot = s.clone();
        let id = uid();
        shot["id"] = json!(id);
        shot["order"] = json!(i + 1);
        shot["trimIn"] = json!(0);
        shot["referenceIds"] = json!([]);
        let image=a.register(&dir.join(string(s,"file")),json!({"seriesId":ep["seriesId"],"episodeId":ep["id"],"shotId":id,"kind":"image","mime":"image/png","name":format!("{}-演示.png",string(s,"title")),"demo":true})).await?;
        shot["imageAssetId"] = image["id"].clone();
        shot["videoAssetId"] = json!("");
        shot["audioAssetId"] = json!("");
        shot.as_object_mut().unwrap().remove("file");
        shots.push(shot);
    }
    ep["shots"] = json!(shots);
    ep["script"] = json!(
        shots
            .iter()
            .map(|s| string(s, "narration"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    ep["summary"] = json!("小满在旧书店收到失踪哥哥的来信，门外出现熟悉身影。");
    let eid = string(&ep, "id");
    ep = a.save_episode(&eid, ep, "载入演示素材，非AI生成").await?;
    let mut job = j.clone();
    job["input"]["episode"] = ep.clone();
    let voices = media(a, &job, "narrate").await?;
    for v in voices["voices"].as_array().unwrap() {
        let shot = ep["shots"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|s| s["id"] == v["shotId"])
            .unwrap();
        shot["audioAssetId"] = v["assetId"].clone();
    }
    ep = a.save_episode(&eid, ep, "采用演示配音").await?;
    job["input"]["episode"] = ep;
    job["input"]["quality"] = json!("draft");
    let mut result = media(a, &job, "render").await?;
    result["demo"] = json!(true);
    Ok(result)
}
