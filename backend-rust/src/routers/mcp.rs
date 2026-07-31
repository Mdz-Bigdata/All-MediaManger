use crate::errors::AppResult;
use crate::models::mcp_config::*;
use axum::extract::{Path, State};
use axum::Json;
use serde_json::{json, Value};
use sqlx::SqlitePool;

pub fn router() -> axum::Router<SqlitePool> {
    axum::Router::new()
        .route("/list", axum::routing::get(list_mcps))
        .route("/add-json", axum::routing::post(add_json))
        .route("/add-npm", axum::routing::post(add_npm))
        .route("/:id/toggle", axum::routing::put(toggle_mcp))
        .route("/:id", axum::routing::delete(delete_mcp))
        .route("/config-all", axum::routing::get(config_all))
}

async fn list_mcps(State(pool): State<SqlitePool>) -> AppResult<Json<Value>> {
    let mcps: Vec<MCPConfig> = sqlx::query_as("SELECT * FROM mcp_configs ORDER BY created_at DESC")
        .fetch_all(&pool)
        .await?;

    Ok(Json(json!({"mcps": mcps})))
}

async fn add_json(
    State(pool): State<SqlitePool>,
    Json(req): Json<AddMCPJsonRequest>,
) -> AppResult<Json<Value>> {
    let _: Value = serde_json::from_str(&req.config_json)
        .map_err(|e| crate::errors::AppError::BadRequest(format!("Invalid JSON config: {}", e)))?;

    let id = uuid::Uuid::new_v4().to_string();

    sqlx::query(
        "INSERT INTO mcp_configs (id, name, install_type, config_json, npm_package, npm_args, is_active) VALUES (?, ?, 'json', ?, '', '', 0)",
    )
    .bind(&id)
    .bind(&req.name)
    .bind(&req.config_json)
    .execute(&pool)
    .await?;

    Ok(Json(json!({"id": id, "message": "MCP added successfully"})))
}

async fn add_npm(
    State(pool): State<SqlitePool>,
    Json(req): Json<AddMCPNpmRequest>,
) -> AppResult<Json<Value>> {
    let id = uuid::Uuid::new_v4().to_string();
    let npm_args = req.npm_args.clone().unwrap_or_default();
    let name = req.name.clone();

    let mut servers = serde_json::Map::new();
    servers.insert(
        name.clone(),
        serde_json::json!({
            "command": "npx",
            "args": ["-y", &req.npm_package],
        }),
    );
    let mut root = serde_json::Map::new();
    root.insert("mcpServers".to_string(), serde_json::Value::Object(servers));
    let config_json = serde_json::Value::Object(root).to_string();

    sqlx::query(
        "INSERT INTO mcp_configs (id, name, install_type, config_json, npm_package, npm_args, is_active) VALUES (?, ?, 'npm', ?, ?, ?, 0)",
    )
    .bind(&id)
    .bind(&name)
    .bind(&config_json)
    .bind(&req.npm_package)
    .bind(&npm_args)
    .execute(&pool)
    .await?;

    Ok(Json(json!({"id": id, "message": "MCP added successfully"})))
}

async fn toggle_mcp(
    State(pool): State<SqlitePool>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let mcp: MCPConfig = sqlx::query_as("SELECT * FROM mcp_configs WHERE id = ?")
        .bind(&id)
        .fetch_one(&pool)
        .await
        .map_err(|_| crate::errors::AppError::NotFound("MCP not found".to_string()))?;

    let new_active = !mcp.is_active;
    sqlx::query("UPDATE mcp_configs SET is_active = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(new_active)
        .bind(&id)
        .execute(&pool)
        .await?;

    Ok(Json(json!({"id": id, "is_active": new_active})))
}

async fn delete_mcp(
    State(pool): State<SqlitePool>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    sqlx::query("DELETE FROM mcp_configs WHERE id = ?")
        .bind(&id)
        .execute(&pool)
        .await?;

    Ok(Json(json!({"message": "MCP deleted successfully"})))
}

async fn config_all(State(pool): State<SqlitePool>) -> AppResult<Json<Value>> {
    let mcps: Vec<MCPConfig> = sqlx::query_as("SELECT * FROM mcp_configs WHERE is_active = 1")
        .fetch_all(&pool)
        .await?;

    let mut merged = serde_json::Map::new();
    for mcp in &mcps {
        if let Ok(config) = serde_json::from_str::<Value>(&mcp.config_json) {
            if let Some(servers) = config.get("mcpServers").and_then(|v| v.as_object()) {
                for (key, value) in servers {
                    merged.insert(key.clone(), value.clone());
                }
            }
        }
    }

    Ok(Json(json!({
        "mcpServers": merged,
    })))
}
