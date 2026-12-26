#[tokio::main]
async fn main() -> anyhow::Result<()> { runtime::jobs::serve(runtime::App::connect("worker").await?).await }
