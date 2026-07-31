use crate::errors::AppResult;
use crate::models::ai_model::*;
use crate::services::ai_providers::base::ModelType;
use crate::services::ai_providers::registry;
use crate::services::asr::embedding_service::EmbeddingService;
use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::SqlitePool;

pub fn router() -> axum::Router<SqlitePool> {
    axum::Router::new()
        .route("/providers", axum::routing::get(list_providers))
        .route("/providers/:id/models", axum::routing::get(list_provider_models))
        .route("/test-connection", axum::routing::post(test_connection))
        .route("/configs", axum::routing::get(list_configs).post(create_config))
        .route("/configs/:id", axum::routing::put(update_config).delete(delete_config))
        .route("/active-models", axum::routing::get(get_active_models))
        .route("/builtin-models", axum::routing::get(get_builtin_models))
        .route("/download-model", axum::routing::post(download_model))
        .route("/download-status/:task_id", axum::routing::get(get_download_status))
}

async fn list_providers() -> Json<Value> {
    let providers = registry::get_providers();
    let list: Vec<Value> = providers
        .iter()
        .map(|p| {
            json!({
                "id": p.name,
                "name": p.display_name,
                "base_url": p.base_url,
            })
        })
        .collect();
    Json(json!({"providers": list}))
}

#[derive(Deserialize)]
struct ListModelsQuery {
    api_key: Option<String>,
}

async fn list_provider_models(
    Path(provider_id): Path<String>,
    State(pool): State<SqlitePool>,
    Query(query): Query<ListModelsQuery>,
) -> AppResult<Json<Value>> {
    if provider_id == "builtin" {
        let sidecar_url = std::env::var("SIDECAR_URL").unwrap_or_else(|_| "http://localhost:8765".to_string());
        let sidecar_token = std::env::var("SIDECAR_TOKEN").unwrap_or_else(|_| "transcribe-sidecar-token".to_string());
        let client = reqwest::Client::new();
        let url = format!("{}/builtin-models", sidecar_url);

        match client.get(&url).header("X-Sidecar-Token", &sidecar_token).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(json) = resp.json::<Value>().await {
                    let models = json.get("models").and_then(|v| v.as_array()).cloned();
                    if let Some(models_arr) = models {
                        let embedding: Vec<Value> = models_arr.iter()
                            .filter(|m| m.get("type").and_then(|v| v.as_str()) == Some("embedding") || m.get("model_type").and_then(|v| v.as_str()) == Some("embedding"))
                            .map(|m| json!({"id": m["name"], "name": m.get("description").and_then(|v| v.as_str()).unwrap_or(m["name"].as_str().unwrap_or("")), "type": "embedding"}))
                            .collect();
                        let asr: Vec<Value> = models_arr.iter()
                            .filter(|m| m.get("type").and_then(|v| v.as_str()) == Some("asr") || m.get("model_type").and_then(|v| v.as_str()) == Some("asr"))
                            .map(|m| json!({"id": m["name"], "name": m.get("description").and_then(|v| v.as_str()).unwrap_or(m["name"].as_str().unwrap_or("")), "type": "asr"}))
                            .collect();
                        let grouped = json!({"embedding": embedding, "asr": asr});
                        return Ok(Json(json!({"models": models_arr, "grouped": grouped})));
                    }

                    let asr_arr = json.get("asr").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    let emb_arr = json.get("embedding").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    let local_emb = EmbeddingService::get_builtin_models();
                    let local_asr = EmbeddingService::get_builtin_asr_models();

                    let embedding: Vec<Value> = emb_arr.iter().map(|m| {
                        let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let info = local_emb.iter().find(|l| l.name == id);
                        json!({"id": id, "name": info.map(|i| i.description.as_str()).unwrap_or(id), "type": "embedding", "dimension": m.get("dimension").and_then(|v| v.as_u64()).unwrap_or(0)})
                    }).collect();
                    let asr: Vec<Value> = asr_arr.iter().map(|m| {
                        let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let info = local_asr.iter().find(|l| l.name == id);
                        json!({"id": id, "name": info.map(|i| i.description.as_str()).unwrap_or(m.get("name").and_then(|v| v.as_str()).unwrap_or(id)), "type": "asr"})
                    }).collect();

                    let mut all_models: Vec<Value> = Vec::new();
                    for m in &emb_arr {
                        let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let info = local_emb.iter().find(|l| l.name == id);
                        all_models.push(json!({"name": id, "type": "embedding", "dimension": m.get("dimension").and_then(|v| v.as_u64()).unwrap_or(0), "description": info.map(|i| i.description.as_str()).unwrap_or(id)}));
                    }
                    for m in &asr_arr {
                        let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let info = local_asr.iter().find(|l| l.name == id);
                        all_models.push(json!({"name": id, "type": "asr", "dimension": 0, "description": info.map(|i| i.description.as_str()).unwrap_or(id)}));
                    }

                    let grouped = json!({"embedding": embedding, "asr": asr});
                    return Ok(Json(json!({"models": all_models, "grouped": grouped})));
                }
            }
            _ => {}
        }

        let embedding_models = EmbeddingService::get_builtin_models();
        let asr_models = EmbeddingService::get_builtin_asr_models();
        let all_models: Vec<Value> = embedding_models.iter()
            .chain(asr_models.iter())
            .map(|m| json!({"name": m.name, "type": m.model_type, "dimension": m.dimension, "description": m.description}))
            .collect();
        let grouped = json!({
            "embedding": embedding_models.iter().map(|m| json!({"id": m.name, "name": m.description, "type": "embedding"})).collect::<Vec<_>>(),
            "asr": asr_models.iter().map(|m| json!({"id": m.name, "name": m.description, "type": "asr"})).collect::<Vec<_>>(),
        });
        return Ok(Json(json!({"models": all_models, "grouped": grouped})));
    }

    let api_key = query.api_key.unwrap_or_default();
    if api_key.is_empty() && provider_id != "ollama" {
        let configs: Vec<AIModelConfig> = sqlx::query_as(
            "SELECT * FROM ai_model_configs WHERE provider = ?",
        )
        .bind(&provider_id)
        .fetch_all(&pool)
        .await
        .unwrap_or_default();

        let db_key = configs
            .first()
            .map(|c| c.api_key.clone())
            .unwrap_or_default();

        if db_key.is_empty() {
            return Ok(Json(json!({"models": [], "grouped": {}, "error": "请输入 API Key"})));
        }

        let provider = registry::create_provider(&provider_id);
        match provider.list_models(&db_key).await {
            Ok(models) => {
                let grouped = json!({
                    "text": models.iter().filter(|m| m.model_type == ModelType::Text).map(|m| json!({"id": m.id, "name": m.name})).collect::<Vec<_>>(),
                    "image": models.iter().filter(|m| m.model_type == ModelType::Image).map(|m| json!({"id": m.id, "name": m.name})).collect::<Vec<_>>(),
                    "video": models.iter().filter(|m| m.model_type == ModelType::Video).map(|m| json!({"id": m.id, "name": m.name, "multimodal": m.multimodal})).collect::<Vec<_>>(),
                });
                Ok(Json(json!({"models": models, "grouped": grouped})))
            }
            Err(e) => Ok(Json(json!({"models": [], "grouped": {}, "error": e.to_string()}))),
        }
    } else {
        let provider = registry::create_provider(&provider_id);
        match provider.list_models(&api_key).await {
            Ok(models) => {
                let grouped = json!({
                    "text": models.iter().filter(|m| m.model_type == ModelType::Text).map(|m| json!({"id": m.id, "name": m.name})).collect::<Vec<_>>(),
                    "image": models.iter().filter(|m| m.model_type == ModelType::Image).map(|m| json!({"id": m.id, "name": m.name})).collect::<Vec<_>>(),
                    "video": models.iter().filter(|m| m.model_type == ModelType::Video).map(|m| json!({"id": m.id, "name": m.name, "multimodal": m.multimodal})).collect::<Vec<_>>(),
                });
                Ok(Json(json!({"models": models, "grouped": grouped})))
            }
            Err(e) => Ok(Json(json!({"models": [], "grouped": {}, "error": e.to_string()}))),
        }
    }
}

#[derive(serde::Deserialize)]
struct TestConnectionRequest {
    provider: String,
    api_key: String,
    model_id: String,
}

async fn test_connection(
    State(_pool): State<SqlitePool>,
    Json(req): Json<TestConnectionRequest>,
) -> AppResult<Json<Value>> {
    let provider = registry::create_provider(&req.provider);
    let result = provider.test_connection(&req.api_key, &req.model_id).await?;
    Ok(Json(json!({"success": result})))
}

async fn list_configs(State(pool): State<SqlitePool>) -> AppResult<Json<Value>> {
    let configs: Vec<AIModelConfig> = sqlx::query_as("SELECT * FROM ai_model_configs ORDER BY created_at DESC")
        .fetch_all(&pool)
        .await?;

    Ok(Json(json!({"configs": configs})))
}

async fn create_config(
    State(pool): State<SqlitePool>,
    Json(req): Json<CreateAIModelConfig>,
) -> AppResult<Json<Value>> {
    let id = uuid::Uuid::new_v4().to_string();
    let is_active = req.is_active.unwrap_or(false);

    sqlx::query(
        "INSERT INTO ai_model_configs (id, name, provider, api_key, model_id, model_type, is_active) VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&req.name)
    .bind(&req.provider)
    .bind(&req.api_key)
    .bind(&req.model_id)
    .bind(&req.model_type)
    .bind(is_active)
    .execute(&pool)
    .await?;

    if req.provider == "builtin" && is_active {
        let _ = EmbeddingService::load_builtin_model(&req.model_id).await;
    }

    Ok(Json(json!({"id": id, "message": "Config created successfully"})))
}

async fn update_config(
    State(pool): State<SqlitePool>,
    Path(id): Path<String>,
    Json(req): Json<UpdateAIModelConfig>,
) -> AppResult<Json<Value>> {
    let existing: AIModelConfig = sqlx::query_as("SELECT * FROM ai_model_configs WHERE id = ?")
        .bind(&id)
        .fetch_one(&pool)
        .await
        .map_err(|_| crate::errors::AppError::NotFound("Config not found".to_string()))?;

    let name = req.name.unwrap_or(existing.name);
    let provider = req.provider.unwrap_or(existing.provider);
    let api_key = req.api_key.unwrap_or(existing.api_key);
    let model_id = req.model_id.unwrap_or(existing.model_id);
    let model_type = req.model_type.unwrap_or(existing.model_type);
    let is_active = req.is_active.unwrap_or(existing.is_active);

    sqlx::query(
        "UPDATE ai_model_configs SET name=?, provider=?, api_key=?, model_id=?, model_type=?, is_active=?, updated_at=CURRENT_TIMESTAMP WHERE id=?",
    )
    .bind(&name)
    .bind(&provider)
    .bind(&api_key)
    .bind(&model_id)
    .bind(&model_type)
    .bind(is_active)
    .bind(&id)
    .execute(&pool)
    .await?;

    if provider == "builtin" && is_active && !existing.is_active {
        let _ = EmbeddingService::load_builtin_model(&model_id).await;
    }

    Ok(Json(json!({"message": "Config updated successfully"})))
}

async fn delete_config(
    State(pool): State<SqlitePool>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    sqlx::query("DELETE FROM ai_model_configs WHERE id = ?")
        .bind(&id)
        .execute(&pool)
        .await?;

    Ok(Json(json!({"message": "Config deleted successfully"})))
}

async fn get_active_models(State(pool): State<SqlitePool>) -> AppResult<Json<Value>> {
    let configs: Vec<AIModelConfig> =
        sqlx::query_as("SELECT * FROM ai_model_configs WHERE is_active = 1")
            .fetch_all(&pool)
            .await?;

    let text: Vec<Value> = configs
        .iter()
        .filter(|c| c.model_type == "text")
        .map(|c| json!({"id": c.id, "model_id": c.model_id, "provider": c.provider, "name": c.name}))
        .collect();

    let image: Vec<Value> = configs
        .iter()
        .filter(|c| c.model_type == "image")
        .map(|c| json!({"id": c.id, "model_id": c.model_id, "provider": c.provider, "name": c.name}))
        .collect();

    let video: Vec<Value> = configs
        .iter()
        .filter(|c| c.model_type == "video")
        .map(|c| json!({"id": c.id, "model_id": c.model_id, "provider": c.provider, "name": c.name}))
        .collect();

    let embedding: Vec<Value> = configs
        .iter()
        .filter(|c| c.model_type == "embedding")
        .map(|c| json!({"id": c.id, "model_id": c.model_id, "provider": c.provider, "name": c.name}))
        .collect();

    let asr: Vec<Value> = configs
        .iter()
        .filter(|c| c.model_type == "asr")
        .map(|c| json!({"id": c.id, "model_id": c.model_id, "provider": c.provider, "name": c.name}))
        .collect();

    Ok(Json(json!({
        "text": text,
        "image": image,
        "video": video,
        "embedding": embedding,
        "asr": asr,
    })))
}

async fn get_builtin_models() -> AppResult<Json<Value>> {
    match EmbeddingService::get_sidecar_builtin_models().await {
        Ok(models) => {
            let models_json: Vec<Value> = models.iter()
                .map(|m| json!({
                    "name": m.name,
                    "sidecar_id": m.sidecar_id,
                    "model_type": m.model_type,
                    "dimension": m.dimension,
                    "description": m.description,
                    "hf_repo": m.hf_repo,
                    "ms_repo": m.ms_repo,
                    "loaded": m.loaded,
                    "installed": m.installed,
                }))
                .collect();
            Ok(Json(json!({"models": models_json})))
        }
        Err(_) => {
            let embedding = EmbeddingService::get_builtin_models();
            let asr = EmbeddingService::get_builtin_asr_models();
            let all: Vec<Value> = embedding.iter()
                .chain(asr.iter())
                .map(|m| json!({
                    "name": m.name,
                    "sidecar_id": m.sidecar_id,
                    "model_type": m.model_type,
                    "dimension": m.dimension,
                    "description": m.description,
                    "hf_repo": m.hf_repo,
                    "ms_repo": m.ms_repo,
                    "loaded": m.loaded,
                    "installed": m.installed,
                }))
                .collect();
            Ok(Json(json!({"models": all})))
        }
    }
}

#[derive(Deserialize)]
struct DownloadModelRequest {
    model_name: String,
    source: Option<String>,
}

async fn download_model(
    Json(req): Json<DownloadModelRequest>,
) -> AppResult<Json<Value>> {
    let source = req.source.unwrap_or_else(|| "huggingface".to_string());
    let result = EmbeddingService::download_builtin_model(&req.model_name, &source).await?;
    Ok(Json(result))
}

async fn get_download_status(
    Path(task_id): Path<String>,
) -> AppResult<Json<Value>> {
    let result = EmbeddingService::get_download_status(&task_id).await?;
    Ok(Json(result))
}
