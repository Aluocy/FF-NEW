use runtime::domain::string;
use runtime::*;
use serde_json::json;
use std::sync::Arc;
#[tokio::test]
#[ignore = "Requires isolated AI_VIDEO_TEST_DATABASE_URL and Redis"]
async fn postgres_queue_and_engine_contract() -> anyhow::Result<()> {
    let test_url = std::env::var("DATABASE_URL")?;
    assert!(test_url.ends_with("/ai_video_test"), "只允许独立测试库");
    let app = App::connect("test").await?;
    sqlx::query("TRUNCATE series CASCADE")
        .execute(&app.db)
        .await?;
    let series = app
        .create_series(json!({"title":"集成验证","premise":"排队与Agent合同"}))
        .await?;
    let episode = app
        .create_episode(&string(&series, "id"), json!({}))
        .await?;
    let eid = string(&episode, "id");
    let edited = app
        .save_episode(&eid, json!({"revision":1,"premise":"第二版"}), "测试版本")
        .await?;
    assert_eq!(edited["revision"], 2);
    assert!(
        app.save_episode(&eid, json!({"revision":1,"premise":"过期"}), "测试冲突")
            .await
            .is_err()
    );
    let c=app.save_canvas(&eid,json!({"revision":1,"data":{"positions":{"shot:test":{"x":-120,"y":-340}},"viewport":{"x":0,"y":0,"z":0.7}}})).await?;
    assert_eq!(c["revision"], 2);
    assert_eq!(c["data"]["positions"]["shot:test"]["y"], -340);
    assert!(
        app.save_canvas(&eid, json!({"revision":1,"data":{}}))
            .await
            .is_err()
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router=axum::Router::new().route("/v1/chat/completions",axum::routing::post(||async{axum::Json(json!({"choices":[{"message":{"content":"{\"tool_calls\":[{\"tool_name\":\"save_candidate\",\"arguments\":{\"script\":\"雨夜，小满收到一封来自明天的信。\",\"summary\":\"收到神秘来信\"}}]}"}}],"usage":{"prompt_tokens":10,"completion_tokens":20}}))}));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    app.save_settings(json!({"text":{"baseUrl":format!("http://{address}/v1"),"model":"fixture","apiKey":"test-key","protocol":"chat_completions"},"limits":{"text":1}})).await?;
    let queued = runtime::jobs::enqueue(&app, &eid, "script", json!({})).await?;
    assert!(
        runtime::jobs::enqueue(&app, &eid, "script", json!({}))
            .await
            .is_err()
    );
    let a = app.clone();
    let mut b = app.clone();
    b.owner = Arc::new("second-test-worker".into());
    let (c1, c2) = tokio::join!(runtime::jobs::claim(&a), runtime::jobs::claim(&b));
    let claimed = [c1?, c2?].into_iter().flatten().collect::<Vec<_>>();
    assert_eq!(claimed.len(), 1, "同一任务只能由一个Worker领取");
    let job = &claimed[0];
    assert_eq!(job["id"], queued["id"]);
    let candidate = runtime::providers::text(&app, job).await?;
    assert!(string(&candidate, "script").contains("明天"));
    assert_eq!(
        app.get("episodes", &eid).await?["script"],
        "",
        "生成候选不能直接覆盖正文"
    );
    let step_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM agent_steps s JOIN agent_runs r ON r.id=s.run_id WHERE r.job_id=$1",
    )
    .bind(string(job, "id"))
    .fetch_one(&app.db)
    .await?;
    assert_eq!(step_count, 3);
    sqlx::query("UPDATE jobs SET state='succeeded',result=$2 WHERE id=$1")
        .bind(string(job, "id"))
        .bind(candidate)
        .execute(&app.db)
        .await?;
    let adopted = runtime::jobs::apply(&app, &string(job, "id"), 2).await?;
    assert!(string(&adopted, "script").contains("明天"));
    let updated_series = app
        .update_series(
            &string(&series, "id"),
            json!({"format":"16:9","targetSeconds":45}),
        )
        .await?;
    assert_eq!(updated_series["format"], "16:9");
    assert_eq!(updated_series["targetSeconds"], 45.0);
    assert!(
        app.update_series(&string(&series, "id"), json!({"targetSeconds":0}))
            .await
            .is_err()
    );
    assert!(
        app.update_series(&string(&series, "id"), json!({"format":"invalid"}))
            .await
            .is_err()
    );
    let reference_id = uid();
    sqlx::query("INSERT INTO assets(id,series_id,episode_id,kind,data) VALUES($1,$2,$3,'character',$4)")
        .bind(&reference_id).bind(string(&series, "id")).bind(&eid)
        .bind(json!({"id":reference_id,"seriesId":series["id"],"episodeId":eid,"kind":"character","mime":"image/png"}))
        .execute(&app.db).await?;
    app.save_episode(
        &eid,
        json!({"revision":adopted["revision"],"bible":{"referenceIds":[reference_id]}}),
        "旧版剧集参考继承测试",
    )
    .await?;
    let next = app
        .create_episode(&string(&series, "id"), json!({}))
        .await?;
    assert_eq!(next["previousSummary"], "收到神秘来信");
    assert!(
        next["bible"]["referenceIds"]
            .as_array()
            .unwrap()
            .contains(&json!(reference_id))
    );
    let retry = runtime::jobs::enqueue(&app, &string(&next, "id"), "script", json!({})).await?;
    sqlx::query("UPDATE jobs SET state='running',submission_started_at=now(),lease_until=now()-interval '1 second' WHERE id=$1").bind(string(&retry,"id")).execute(&app.db).await?;
    let _ = runtime::jobs::claim(&app).await?;
    let status: String = sqlx::query_scalar("SELECT state FROM jobs WHERE id=$1")
        .bind(string(&retry, "id"))
        .fetch_one(&app.db)
        .await?;
    assert_eq!(status, "submission_unknown");
    let state = app.state().await?;
    assert!(state["settings"]["text"].get("apiKey").is_none());
    assert_eq!(state["settings"]["text"]["hasKey"], true);
    server.abort();
    println!(
        "PostgreSQL版本冲突、画布版本、双Worker领取、Engine工具链、候选采用、续集与未知提交检查通过"
    );
    Ok(())
}
