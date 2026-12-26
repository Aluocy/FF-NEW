#[tokio::main]
async fn main() -> anyhow::Result<()> { runtime::api::serve(runtime::App::connect("api").await?).await }
