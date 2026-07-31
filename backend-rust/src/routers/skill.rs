use crate::errors::{AppError, AppResult};
use crate::models::skill_config::*;
use axum::extract::{Multipart, Path, State};
use axum::Json;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::path::PathBuf;

pub fn router() -> axum::Router<SqlitePool> {
    axum::Router::new()
        .route("/list", axum::routing::get(list_skills))
        .route("/add", axum::routing::post(add_skill))
        .route("/upload-zip", axum::routing::post(upload_zip))
        .route("/:id/toggle", axum::routing::put(toggle_skill))
        .route("/:id", axum::routing::delete(delete_skill))
        .route("/:id/detail", axum::routing::get(get_skill_detail))
}

async fn list_skills(State(pool): State<SqlitePool>) -> AppResult<Json<Value>> {
    let skills: Vec<SkillConfig> =
        sqlx::query_as("SELECT * FROM skill_configs ORDER BY created_at DESC")
            .fetch_all(&pool)
            .await?;

    Ok(Json(json!({"skills": skills})))
}

async fn add_skill(
    State(pool): State<SqlitePool>,
    Json(req): Json<CreateSkillConfig>,
) -> AppResult<Json<Value>> {
    let id = uuid::Uuid::new_v4().to_string();
    let config = req.config_json.clone().unwrap_or_default();
    let version = req.version.clone().unwrap_or_else(|| "1.0.0".to_string());
    let description = req.description.clone().unwrap_or_default();

    let skills_dir = std::env::var("SKILLS_DIR").unwrap_or_else(|_| "./data/skills".to_string());
    let skill_dir = PathBuf::from(&skills_dir).join(&id);

    match req.source_type.as_str() {
        "github" => {
            std::fs::create_dir_all(&skill_dir)?;
            let output = tokio::process::Command::new("git")
                .args(["clone", "--depth", "1", &req.source_url, &skill_dir.to_string_lossy()])
                .output()
                .await
                .map_err(|e| AppError::Internal(anyhow::anyhow!("Git clone failed: {}", e)))?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(AppError::Internal(anyhow::anyhow!(
                    "Git clone error: {}",
                    stderr
                )));
            }
        }
        "clawhub" => {
            std::fs::create_dir_all(&skill_dir)?;
            let client = reqwest::Client::new();
            let resp = client.get(&req.source_url).send().await.map_err(|e| {
                AppError::Internal(anyhow::anyhow!("Download from Clawhub failed: {}", e))
            })?;
            let bytes = resp.bytes().await.map_err(|e| {
                AppError::Internal(anyhow::anyhow!("Download read failed: {}", e))
            })?;
            let zip_path = skill_dir.join("skill.zip");
            std::fs::write(&zip_path, &bytes)?;
            extract_zip(&zip_path, &skill_dir)?;
        }
        _ => {}
    }

    sqlx::query(
        "INSERT INTO skill_configs (id, name, source_type, source_url, description, version, config_json, is_active) VALUES (?, ?, ?, ?, ?, ?, ?, 0)",
    )
    .bind(&id)
    .bind(&req.name)
    .bind(&req.source_type)
    .bind(&req.source_url)
    .bind(&description)
    .bind(&version)
    .bind(&config)
    .execute(&pool)
    .await?;

    Ok(Json(json!({"id": id, "message": "Skill added successfully"})))
}

async fn upload_zip(
    State(pool): State<SqlitePool>,
    mut multipart: Multipart,
) -> AppResult<Json<Value>> {
    let mut name = String::new();
    let mut zip_data = Vec::new();

    while let Some(field) = multipart.next_field().await.map_err(|e| {
        AppError::BadRequest(format!("Multipart error: {}", e))
    })? {
        let field_name = field.name().unwrap_or("").to_string();
        match field_name.as_str() {
            "name" => {
                name = field.text().await.map_err(|e| AppError::BadRequest(format!("{}", e)))?;
            }
            "file" => {
                zip_data = field.bytes().await.map_err(|e| AppError::BadRequest(format!("{}", e)))?.to_vec();
            }
            _ => {}
        }
    }

    if name.is_empty() || zip_data.is_empty() {
        return Err(AppError::BadRequest("Name and file are required".to_string()));
    }

    let id = uuid::Uuid::new_v4().to_string();
    let skills_dir = std::env::var("SKILLS_DIR").unwrap_or_else(|_| "./data/skills".to_string());
    let skill_dir = PathBuf::from(&skills_dir).join(&id);
    std::fs::create_dir_all(&skill_dir)?;

    let zip_path = skill_dir.join("skill.zip");
    std::fs::write(&zip_path, &zip_data)?;
    extract_zip(&zip_path, &skill_dir)?;

    sqlx::query(
        "INSERT INTO skill_configs (id, name, source_type, source_url, description, version, config_json, is_active) VALUES (?, ?, 'zip', '', ?, '1.0.0', '{}', 0)",
    )
    .bind(&id)
    .bind(&name)
    .bind(&name)
    .execute(&pool)
    .await?;

    Ok(Json(json!({"id": id, "message": "Skill uploaded successfully"})))
}

async fn toggle_skill(
    State(pool): State<SqlitePool>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let skill: SkillConfig = sqlx::query_as("SELECT * FROM skill_configs WHERE id = ?")
        .bind(&id)
        .fetch_one(&pool)
        .await
        .map_err(|_| AppError::NotFound("Skill not found".to_string()))?;

    let new_active = !skill.is_active;
    sqlx::query("UPDATE skill_configs SET is_active = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(new_active)
        .bind(&id)
        .execute(&pool)
        .await?;

    Ok(Json(json!({"id": id, "is_active": new_active})))
}

async fn delete_skill(
    State(pool): State<SqlitePool>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let skills_dir = std::env::var("SKILLS_DIR").unwrap_or_else(|_| "./data/skills".to_string());
    let skill_dir = PathBuf::from(&skills_dir).join(&id);
    if skill_dir.exists() {
        let _ = std::fs::remove_dir_all(&skill_dir);
    }

    sqlx::query("DELETE FROM skill_configs WHERE id = ?")
        .bind(&id)
        .execute(&pool)
        .await?;

    Ok(Json(json!({"message": "Skill deleted successfully"})))
}

async fn get_skill_detail(
    State(pool): State<SqlitePool>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let skill: SkillConfig = sqlx::query_as("SELECT * FROM skill_configs WHERE id = ?")
        .bind(&id)
        .fetch_one(&pool)
        .await
        .map_err(|_| AppError::NotFound("Skill not found".to_string()))?;

    let skills_dir = std::env::var("SKILLS_DIR").unwrap_or_else(|_| "./data/skills".to_string());
    let skill_dir = PathBuf::from(&skills_dir).join(&id);

    let files = if skill_dir.exists() {
        list_files_recursive(&skill_dir, &skill_dir)
    } else {
        vec![]
    };

    Ok(Json(json!({"skill": skill, "files": files})))
}

fn list_files_recursive(dir: &PathBuf, base: &PathBuf) -> Vec<String> {
    let mut result = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                result.extend(list_files_recursive(&path, base));
            } else {
                if let Ok(relative) = path.strip_prefix(base) {
                    result.push(relative.to_string_lossy().to_string());
                }
            }
        }
    }
    result
}

fn extract_zip(zip_path: &PathBuf, dest_dir: &PathBuf) -> AppResult<()> {
    let file = std::fs::File::open(zip_path)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("Open zip failed: {}", e)))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("Read zip failed: {}", e)))?;

    archive
        .extract(dest_dir)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("Extract zip failed: {}", e)))?;

    Ok(())
}
