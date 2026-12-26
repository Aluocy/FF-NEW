pub mod api;
pub mod domain;
pub mod jobs;
pub mod image_studio;
pub mod production;
pub mod preview;
pub mod reference_cards;
pub mod card_generation;
pub mod providers;
use anyhow::{Context as _, Result};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{path::PathBuf, sync::Arc};
#[derive(Clone)]
pub struct App {
    pub db: PgPool,
    pub foundation: anchor::Database,
    pub redis: Option<redis::Client>,
    pub http: reqwest::Client,
    pub data: Arc<PathBuf>,
    pub root: Arc<PathBuf>,
    pub owner: Arc<String>,
    pub _instance_guard: Arc<tokio::sync::Mutex<sqlx::pool::PoolConnection<sqlx::Postgres>>>,
}
pub fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
impl App {
    pub async fn connect(role: &str) -> Result<Self> {
        let root = std::env::var_os("AI_VIDEO_ROOT").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf());
        let data = std::env::var_os("AI_VIDEO_DATA")
            .map(PathBuf::from)
            .unwrap_or(root.join("data"));
        tokio::fs::create_dir_all(data.join("files")).await?;
        let database_url = std::env::var("DATABASE_URL")
            .context("请设置本项目 DATABASE_URL；可运行 scripts/start-infra.ps1")?;
        let foundation = anchor::Database::new(database_url, 16)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let db = foundation.pool.clone();
        sqlx::migrate!("./database/migrations").run(&db).await?;
        let instance = std::env::var("INSTANCE_ID")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(if role == "api" { 1 } else { 2 });
        anchor::Id::init(instance, 1)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut guard = db.acquire().await?;
        let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(734817,$1)")
            .bind(instance as i32)
            .fetch_one(&mut *guard)
            .await?;
        if !locked {
            anyhow::bail!("INSTANCE_ID {instance} 已被使用，请为并行进程设置不同实例号")
        }
        let redis = if std::env::var_os("CHIMON_CREATIVE_LOCAL").is_some() { None } else { Some(redis::Client::open(
            std::env::var("REDIS_URL").unwrap_or("redis://127.0.0.1:6386/0".into()),
        )?) };
        let app = Self {
            db,
            foundation,
            redis,
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            data: Arc::new(data),
            root: Arc::new(root),
            owner: Arc::new(format!("{role}-{}", uid())),
            _instance_guard: Arc::new(tokio::sync::Mutex::new(guard)),
        };
        Ok(app)
    }
    pub fn context(&self) -> anchor::Context {
        anchor::Context::cloud(anchor::Id::ZERO, Some(self.foundation.clone()))
    }
    pub async fn event(&self, episode: Option<&str>, kind: &str, data: Value) -> Result<()> {
        sqlx::query("INSERT INTO events(episode_id,kind,data) VALUES($1,$2,$3)")
            .bind(episode)
            .bind(kind)
            .bind(data)
            .execute(&self.db)
            .await?;
        Ok(())
    }
    pub async fn settings(&self) -> Result<Value> {
        Ok(
            sqlx::query_scalar("SELECT data FROM settings WHERE id='main'")
                .fetch_one(&self.db)
                .await?,
        )
    }
    pub async fn health(&self) -> Value {
        let pg = self.foundation.health().await.is_ok();
        let cache = if let Some(redis) = &self.redis { match redis.get_multiplexed_async_connection().await {
            Ok(mut c) => redis::cmd("PING")
                .query_async::<String>(&mut c)
                .await
                .is_ok(),
            Err(_) => false,
        }} else { sqlx::query("SELECT 1 FROM desktop_media_rate LIMIT 1").execute(&self.db).await.is_ok() };
        let workers: i64=sqlx::query_scalar("SELECT count(*) FROM events WHERE kind='worker.heartbeat' AND created_at>now()-interval '20 seconds'").fetch_one(&self.db).await.unwrap_or(0);
        json!({"backend":"Rust / Axum","database":"PostgreSQL","postgres":pg,"redis":cache,"worker":workers>0,"anchor":true,"engine":true,"localOnly":true})
    }
}
