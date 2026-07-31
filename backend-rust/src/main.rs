pub mod config;
pub mod errors;
pub mod models;
pub mod routers;
pub mod services;

use axum::Router;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use config::AppConfig;
use models::database;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = AppConfig::from_env();
    config.ensure_dirs()?;

    tracing::info!("🚀 {} v{} starting...", config.app_name, config.version);
    tracing::info!("📁 Data directory: {:?}", config.data_dir);

    let pool = database::init_pool(&config.database_url).await?;
    database::run_migrations(&pool).await?;

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .nest("/api/video", routers::video::router())
        .nest("/api/ai-model", routers::ai_model::router())
        .nest("/api/skill", routers::skill::router())
        .nest("/api/mcp", routers::mcp::router())
        .nest("/api/chat", routers::chat::router())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(pool);

    let addr = format!("{}:{}", config.host, config.port);
    tracing::info!("🌐 Server listening on {}", addr);

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
