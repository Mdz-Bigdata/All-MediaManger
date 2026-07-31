use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct SkillConfig {
    pub id: String,
    pub name: String,
    pub source_type: String,
    pub source_url: String,
    pub description: String,
    pub version: String,
    pub config_json: String,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSkillConfig {
    pub name: String,
    pub source_type: String,
    pub source_url: String,
    pub description: Option<String>,
    pub version: Option<String>,
    pub config_json: Option<String>,
}
