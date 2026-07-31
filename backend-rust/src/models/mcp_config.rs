use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MCPConfig {
    pub id: String,
    pub name: String,
    pub install_type: String,
    pub config_json: String,
    pub npm_package: String,
    pub npm_args: String,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateMCPConfig {
    pub name: String,
    pub install_type: String,
    pub config_json: Option<String>,
    pub npm_package: Option<String>,
    pub npm_args: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddMCPJsonRequest {
    pub name: String,
    pub config_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddMCPNpmRequest {
    pub name: String,
    pub npm_package: String,
    pub npm_args: Option<String>,
}
