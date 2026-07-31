use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct AIModelConfig {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub api_key: String,
    pub model_id: String,
    pub model_type: String,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateAIModelConfig {
    pub name: String,
    pub provider: String,
    pub api_key: String,
    pub model_id: String,
    pub model_type: String,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateAIModelConfig {
    pub name: Option<String>,
    pub provider: Option<String>,
    pub api_key: Option<String>,
    pub model_id: Option<String>,
    pub model_type: Option<String>,
    pub is_active: Option<bool>,
}
