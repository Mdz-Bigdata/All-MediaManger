use crate::errors::AppResult;
use crate::models::chat_history::*;
use crate::services::ai_providers::base::{ChatMessage as AIChatMessage, StreamChunk};
use crate::services::ai_providers::registry;
use crate::services::mcp_client::MCPClient;
use crate::services::skill_service;
use axum::body::Body;
use axum::extract::{Multipart, State};
use axum::http::{header, StatusCode};
use axum::response::{sse::{Event, KeepAlive, Sse}};
use axum::response::Response;
use axum::Json;
use futures::stream::Stream;
use futures::StreamExt;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Column, Row, SqlitePool};
use std::convert::Infallible;
use std::sync::Arc;

static MCP_CLIENT: Lazy<Arc<MCPClient>> = Lazy::new(|| Arc::new(MCPClient::new()));

pub fn router() -> axum::Router<SqlitePool> {
    axum::Router::new()
        .route("/history", axum::routing::get(get_history).delete(clear_history))
        .route("/history/:id", axum::routing::delete(delete_message))
        .route("/history/batch", axum::routing::delete(delete_messages_batch))
        .route("/send", axum::routing::post(send_message))
        .route("/save-message", axum::routing::post(save_message))
        .route("/context", axum::routing::get(get_chat_context))
        .route("/mcp-tools", axum::routing::get(get_mcp_tools))
        .route("/execute-tool", axum::routing::post(execute_tool))
        .route("/transcribe-audio", axum::routing::post(transcribe_audio))
        .route("/tts", axum::routing::post(tts))
        .route("/execute-code", axum::routing::post(execute_code))
}

async fn get_history(State(pool): State<SqlitePool>) -> AppResult<Json<Value>> {
    let messages: Vec<ChatHistory> =
        sqlx::query_as("SELECT * FROM chat_histories ORDER BY created_at ASC")
            .fetch_all(&pool)
            .await?;

    Ok(Json(json!({"messages": messages})))
}

async fn clear_history(State(pool): State<SqlitePool>) -> AppResult<Json<Value>> {
    sqlx::query("DELETE FROM chat_histories")
        .execute(&pool)
        .await?;

    Ok(Json(json!({"message": "Chat history cleared"})))
}

async fn delete_message(
    State(pool): State<SqlitePool>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> AppResult<Json<Value>> {
    let result = sqlx::query("DELETE FROM chat_histories WHERE id = ?")
        .bind(&id)
        .execute(&pool)
        .await?;

    if result.rows_affected() > 0 {
        Ok(Json(json!({"message": "Message deleted", "id": id})))
    } else {
        Ok(Json(json!({"message": "Message not found", "id": id})))
    }
}

#[derive(Debug, Deserialize)]
struct DeleteBatchRequest {
    ids: Vec<String>,
}

async fn delete_messages_batch(
    State(pool): State<SqlitePool>,
    Json(req): Json<DeleteBatchRequest>,
) -> AppResult<Json<Value>> {
    if req.ids.is_empty() {
        return Ok(Json(json!({"message": "No IDs provided", "deleted": 0})));
    }

    let placeholders: Vec<String> = req.ids.iter().map(|_| "?".to_string()).collect();
    let query = format!(
        "DELETE FROM chat_histories WHERE id IN ({})",
        placeholders.join(",")
    );

    let mut q = sqlx::query(&query);
    for id in &req.ids {
        q = q.bind(id);
    }

    let result = q.execute(&pool).await?;

    Ok(Json(json!({
        "message": format!("Deleted {} messages", result.rows_affected()),
        "deleted": result.rows_affected()
    })))
}

async fn save_message(
    State(pool): State<SqlitePool>,
    Json(msg): Json<ChatMessage>,
) -> AppResult<Json<Value>> {
    let id = uuid::Uuid::new_v4().to_string();

    sqlx::query(
        "INSERT INTO chat_histories (id, role, content, model_id) VALUES (?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&msg.role)
    .bind(&msg.content)
    .bind(&msg.model_id)
    .execute(&pool)
    .await?;

    Ok(Json(json!({"id": id})))
}

async fn get_chat_context(State(pool): State<SqlitePool>) -> AppResult<Json<Value>> {
    let skills: Vec<crate::models::skill_config::SkillConfig> =
        sqlx::query_as("SELECT * FROM skill_configs WHERE is_active = 1")
            .fetch_all(&pool)
            .await
            .unwrap_or_default();

    let mcps: Vec<crate::models::mcp_config::MCPConfig> =
        sqlx::query_as("SELECT * FROM mcp_configs WHERE is_active = 1")
            .fetch_all(&pool)
            .await
            .unwrap_or_default();

    let active_models: Vec<crate::models::ai_model::AIModelConfig> =
        sqlx::query_as("SELECT * FROM ai_model_configs WHERE is_active = 1")
            .fetch_all(&pool)
            .await
            .unwrap_or_default();

    let mut text_models = Vec::new();
    let mut image_models = Vec::new();
    let mut video_models = Vec::new();

    for m in &active_models {
        let entry = json!({"id": m.id, "name": m.name, "model_id": m.model_id, "provider": m.provider});
        match m.model_type.as_str() {
            "text" => text_models.push(entry),
            "image" => image_models.push(entry),
            "video" => video_models.push(entry),
            _ => text_models.push(entry),
        }
    }

    let skills_info: Vec<Value> = skills
        .iter()
        .map(|s| {
            json!({
                "id": s.id,
                "name": s.name,
                "description": s.description,
            })
        })
        .collect();

    let mcps_info: Vec<Value> = mcps
        .iter()
        .map(|m| {
            json!({
                "id": m.id,
                "name": m.name,
                "install_type": m.install_type,
            })
        })
        .collect();

    Ok(Json(json!({
        "text_models": text_models,
        "image_models": image_models,
        "video_models": video_models,
        "skills": skills_info,
        "mcps": mcps_info,
    })))
}

async fn get_mcp_tools(State(pool): State<SqlitePool>) -> AppResult<Json<Value>> {
    let mcps: Vec<crate::models::mcp_config::MCPConfig> =
        sqlx::query_as("SELECT * FROM mcp_configs WHERE is_active = 1")
            .fetch_all(&pool)
            .await
            .unwrap_or_default();

    let mcp_configs: Vec<(String, String, String)> = mcps
        .iter()
        .map(|m| (m.name.clone(), m.install_type.clone(), m.config_json.clone()))
        .collect();

    let tools = MCP_CLIENT.list_tools_from_config(&mcp_configs).await;

    Ok(Json(json!({"tools": tools})))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteToolRequest {
    pub server_name: String,
    pub tool_name: String,
    pub arguments: Value,
}

async fn execute_tool(
    State(pool): State<SqlitePool>,
    Json(req): Json<ExecuteToolRequest>,
) -> AppResult<Json<Value>> {
    let mcps: Vec<crate::models::mcp_config::MCPConfig> =
        sqlx::query_as("SELECT * FROM mcp_configs WHERE is_active = 1")
            .fetch_all(&pool)
            .await
            .unwrap_or_default();

    let mcp_configs: Vec<(String, String, String)> = mcps
        .iter()
        .map(|m| (m.name.clone(), m.install_type.clone(), m.config_json.clone()))
        .collect();

    let result = MCP_CLIENT
        .execute_tool(&mcp_configs, &req.server_name, &req.tool_name, &req.arguments)
        .await
        .map_err(|e| crate::errors::AppError::Internal(anyhow::anyhow!("MCP tool execution failed: {}", e)))?;

    Ok(Json(json!({"result": result})))
}

async fn send_message(
    State(pool): State<SqlitePool>,
    Json(req): Json<ChatRequest>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let pool_clone = pool.clone();
    let (tx, rx) = flume::unbounded::<StreamChunk>();

    let use_skills = req.use_skills.unwrap_or(true);
    let use_mcps = req.use_mcps.unwrap_or(true);

    let user_id = uuid::Uuid::new_v4().to_string();
    let user_content = req.message.clone();
    let model_id = req.model_id.clone();

    tokio::spawn(async move {
        let _ = sqlx::query(
            "INSERT INTO chat_histories (id, role, content, model_id) VALUES (?, 'user', ?, ?)",
        )
        .bind(&user_id)
        .bind(&user_content)
        .bind(&model_id)
        .execute(&pool_clone)
        .await;
    });

    let pool_chat = pool.clone();
    tokio::spawn(async move {
        let model_config = if let Some(mid) = &req.model_id {
            sqlx::query_as::<_, crate::models::ai_model::AIModelConfig>(
                "SELECT * FROM ai_model_configs WHERE id = ?",
            )
            .bind(mid)
            .fetch_one(&pool_chat)
            .await
            .ok()
        } else {
            sqlx::query_as::<_, crate::models::ai_model::AIModelConfig>(
                "SELECT * FROM ai_model_configs WHERE is_active = 1 AND model_type = 'text' LIMIT 1",
            )
            .fetch_one(&pool_chat)
            .await
            .ok()
        };

        let (provider_name, api_key, model_id) = match model_config {
            Some(config) => (config.provider, config.api_key, config.model_id),
            None => {
                let _ = tx.send(StreamChunk {
                    delta: "Error: No active text model configured".to_string(),
                    done: true,
                });
                return;
            }
        };

        let history: Vec<ChatHistory> =
            sqlx::query_as("SELECT * FROM chat_histories ORDER BY created_at ASC LIMIT 50")
                .fetch_all(&pool_chat)
                .await
                .unwrap_or_default();

        let mut messages: Vec<AIChatMessage> = Vec::new();

        let mut system_parts: Vec<String> = Vec::new();
        system_parts.push("You are an intelligent AI assistant powered by All-MediaManager. You help users with video analysis, content extraction, and various media tasks.\n\nCRITICAL: WHEN PROVIDING CODE, YOU MUST ALWAYS USE MARKDOWN CODE BLOCKS WITH LANGUAGE SPECIFIED. FAILURE TO DO SO WILL RESULT IN NO SYNTAX HIGHLIGHTING.\n\nEXACT FORMAT REQUIREMENTS:\n```language\ncode here\n```\n\nEXAMPLES:\n```java\npublic class Hello {\n    public static void main(String[] args) {\n        System.out.println(\"Hello!\");\n    }\n}\n```\n\n```python\ndef hello():\n    print(\"Hello!\")\n```\n\nSupported languages for code execution (with run button):\n- Python (python, python3, py)\n- SQL\n- JavaScript (javascript, js, node)\n- TypeScript (typescript, ts)\n- Bash/Shell (bash, sh, shell, zsh)\n- Java (java)\n- Go (go)\n- Rust (rust, rs)\n- Ruby (ruby, rb)\n- PHP (php)\n- Perl (perl, pl)\n- Lua (lua)\n- R (r)\n- Swift (swift)\n- Kotlin (kotlin, kt)\n- C (c)\n- C++ (cpp, c++, cc)\n- Dart (dart)\n- Groovy (groovy)\n- Scala (scala)\n\nAll languages support syntax highlighting even if not executable.\n\nRULES:\n1. ALWAYS wrap ALL code in ```language``` blocks\n2. NEVER output code without wrapping in a code block\n3. ALWAYS specify the correct language identifier\n4. For Java, use ```java```\n5. For Go, use ```go```\n6. For Rust, use ```rust```\n7. For Kotlin, use ```kotlin```\n8. Ensure the code is well-formatted and follows best practices\n9. For executable code, make sure it is complete and runnable".to_string());

        if use_skills {
            let skills: Vec<crate::models::skill_config::SkillConfig> =
                sqlx::query_as("SELECT * FROM skill_configs WHERE is_active = 1")
                    .fetch_all(&pool_chat)
                    .await
                    .unwrap_or_default();

            if !skills.is_empty() {
                let skill_prompts: Vec<String> = skills
                    .iter()
                    .map(|s| skill_service::load_skill_prompt(&s.id, &s.name))
                    .collect();
                let skills_prompt = skill_service::build_skills_system_prompt(&skill_prompts);
                if !skills_prompt.is_empty() {
                    system_parts.push(skills_prompt);
                }
            }
        }

        if use_mcps {
            let mcps: Vec<crate::models::mcp_config::MCPConfig> =
                sqlx::query_as("SELECT * FROM mcp_configs WHERE is_active = 1")
                    .fetch_all(&pool_chat)
                    .await
                    .unwrap_or_default();

            if !mcps.is_empty() {
                let mcp_configs: Vec<(String, String, String)> = mcps
                    .iter()
                    .map(|m| (m.name.clone(), m.install_type.clone(), m.config_json.clone()))
                    .collect();

                let tools = MCP_CLIENT.list_tools_from_config(&mcp_configs).await;

                if !tools.is_empty() {
                    let mut mcp_prompt = "You have access to the following MCP tools. When you need to use a tool, respond with a JSON block in this format:\n```json\n{\"tool_call\": {\"server\": \"server_name\", \"tool\": \"tool_name\", \"arguments\": {...}}}\n```\n\nAvailable tools:\n\n".to_string();
                    for tool in &tools {
                        let name = tool.get("name").and_then(|v| v.as_str()).unwrap_or("unknown");
                        let desc = tool.get("description").and_then(|v| v.as_str()).unwrap_or("");
                        let server = tool.get("mcp_server").and_then(|v| v.as_str()).unwrap_or("");
                        mcp_prompt.push_str(&format!("- **{}** (server: {}): {}\n", name, server, desc));
                        if let Some(schema) = tool.get("inputSchema") {
                            if let Some(props) = schema.get("properties") {
                                mcp_prompt.push_str("  Parameters:\n");
                                if let Some(obj) = props.as_object() {
                                    for (key, val) in obj {
                                        let type_str = val.get("type").and_then(|v| v.as_str()).unwrap_or("any");
                                        let desc_str = val.get("description").and_then(|v| v.as_str()).unwrap_or("");
                                        mcp_prompt.push_str(&format!("    - {} ({}): {}\n", key, type_str, desc_str));
                                    }
                                }
                            }
                        }
                        mcp_prompt.push('\n');
                    }
                    system_parts.push(mcp_prompt);
                }
            }
        }

        let system_message = system_parts.join("\n\n");
        messages.push(AIChatMessage {
            role: "system".to_string(),
            content: system_message,
        });

        for h in &history {
            messages.push(AIChatMessage {
                role: h.role.clone(),
                content: h.content.clone(),
            });
        }

        messages.push(AIChatMessage {
            role: "user".to_string(),
            content: req.message.clone(),
        });

        let provider = registry::create_provider(&provider_name);

        match provider
            .chat_stream(&api_key, &model_id, &messages, tx.clone())
            .await
        {
            Ok(()) => {}
            Err(e) => {
                let _ = tx.send(StreamChunk {
                    delta: format!("Error: {}", e),
                    done: true,
                });
            }
        }
    });

    let pool_save = pool.clone();
    let stream = rx.into_stream();

    let mut full_response = String::new();
    let mapped = stream.map(move |chunk| {
        if !chunk.delta.is_empty() {
            full_response.push_str(&chunk.delta);
        }

        if chunk.done {
            let resp = full_response.clone();
            let pool = pool_save.clone();
            tokio::spawn(async move {
                let id = uuid::Uuid::new_v4().to_string();
                let _ = sqlx::query(
                    "INSERT INTO chat_histories (id, role, content) VALUES (?, 'assistant', ?)",
                )
                .bind(&id)
                .bind(&resp)
                .execute(&pool)
                .await;
            });
        }

        let data = if chunk.done {
            "[DONE]".to_string()
        } else {
            chunk.delta
        };

        Ok(Event::default().data(data))
    });

    Sse::new(mapped).keep_alive(KeepAlive::default())
}

fn get_sidecar_url() -> String {
    std::env::var("SIDECAR_URL").unwrap_or_else(|_| "http://localhost:8765".to_string())
}

fn get_sidecar_token() -> String {
    std::env::var("SIDECAR_TOKEN").unwrap_or_else(|_| "transcribe-sidecar-token".to_string())
}

async fn transcribe_audio(
    mut multipart: Multipart,
) -> AppResult<Json<Value>> {
    let mut audio_data: Option<Vec<u8>> = None;
    let mut model: Option<String> = None;

    while let Some(field) = multipart.next_field().await.map_err(|e| {
        crate::errors::AppError::Internal(anyhow::anyhow!("Multipart error: {}", e))
    })? {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "audio" => {
                audio_data = Some(field.bytes().await.map_err(|e| {
                    crate::errors::AppError::Internal(anyhow::anyhow!("Failed to read audio: {}", e))
                })?.to_vec());
            }
            "model" => {
                model = Some(field.text().await.map_err(|e| {
                    crate::errors::AppError::Internal(anyhow::anyhow!("Failed to read model: {}", e))
                })?);
            }
            _ => {}
        }
    }

    let audio_bytes = audio_data.ok_or_else(|| {
        crate::errors::AppError::Internal(anyhow::anyhow!("Missing audio field"))
    })?;

    let temp_dir = std::path::PathBuf::from("/tmp/allmediamanager_chat_audio");
    std::fs::create_dir_all(&temp_dir).map_err(|e| {
        crate::errors::AppError::Internal(anyhow::anyhow!("Failed to create temp dir: {}", e))
    })?;

    let file_id = uuid::Uuid::new_v4().to_string();
    let audio_path = temp_dir.join(format!("{}.webm", file_id));
    std::fs::write(&audio_path, &audio_bytes).map_err(|e| {
        crate::errors::AppError::Internal(anyhow::anyhow!("Failed to write audio: {}", e))
    })?;

    let sidecar_url = get_sidecar_url();
    let client = reqwest::Client::new();

    let body = serde_json::json!({
        "audio_path": audio_path.to_string_lossy().to_string(),
        "model": model,
    });

    let resp = client
        .post(format!("{}/transcribe", sidecar_url))
        .header("Content-Type", "application/json")
        .header("X-Sidecar-Token", get_sidecar_token())
        .json(&body)
        .send()
        .await
        .map_err(|e| crate::errors::AppError::Internal(anyhow::anyhow!("Sidecar request failed: {}", e)))?;

    let _ = std::fs::remove_file(&audio_path);

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(crate::errors::AppError::Internal(anyhow::anyhow!(
            "Sidecar transcribe failed ({}): {}",
            status,
            body
        )));
    }

    let json: serde_json::Value = resp.json().await.map_err(|e| {
        crate::errors::AppError::Internal(anyhow::anyhow!("Parse response failed: {}", e))
    })?;

    let text = json
        .pointer("/data/text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    Ok(Json(json!({
        "text": text,
        "status": "success",
    })))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsRequest {
    pub text: String,
    #[serde(default = "default_voice")]
    pub voice: String,
    #[serde(default = "default_rate")]
    pub rate: String,
}

fn default_voice() -> String {
    "zh-CN-XiaoxiaoNeural".to_string()
}

fn default_rate() -> String {
    "+0%".to_string()
}

async fn tts(
    Json(req): Json<TtsRequest>,
) -> Result<Response<Body>, StatusCode> {
    if req.text.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let sidecar_url = get_sidecar_url();
    let client = reqwest::Client::new();

    let body = serde_json::json!({
        "text": req.text,
        "voice": req.voice,
        "rate": req.rate,
    });

    let resp = client
        .post(format!("{}/tts", sidecar_url))
        .header("Content-Type", "application/json")
        .header("X-Sidecar-Token", get_sidecar_token())
        .json(&body)
        .send()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if !resp.status().is_success() {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }

    let audio_bytes = resp.bytes().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "audio/mpeg")
        .header(header::CONTENT_LENGTH, audio_bytes.len())
        .body(Body::from(audio_bytes.to_vec()))
        .unwrap())
}

#[derive(Deserialize)]
struct ExecuteCodeRequest {
    code: String,
    language: String,
}

async fn execute_code(
    State(pool): State<SqlitePool>,
    Json(req): Json<ExecuteCodeRequest>,
) -> AppResult<Json<Value>> {
    let language = req.language.to_lowercase();
    let code = req.code;

    match language.as_str() {
        "sql" => execute_sql(&pool, &code).await,
        "python" | "python3" | "py" => run_script(&code, "python3", ".py").await,
        "javascript" | "js" | "node" => run_script(&code, "node", ".js").await,
        "typescript" | "ts" => run_script_with_args(&code, "npx", ".ts", &["tsx"]).await,
        "bash" | "sh" | "shell" | "zsh" => run_script(&code, "bash", ".sh").await,
        "java" => execute_java(&code).await,
        "go" => execute_go(&code).await,
        "rust" | "rs" => execute_rust(&code).await,
        "ruby" | "rb" => run_script(&code, "ruby", ".rb").await,
        "php" => run_script(&code, "php", ".php").await,
        "perl" | "pl" => run_script(&code, "perl", ".pl").await,
        "lua" => run_script(&code, "lua", ".lua").await,
        "r" => run_script(&code, "Rscript", ".R").await,
        "swift" => run_script(&code, "swift", ".swift").await,
        "kotlin" | "kt" => execute_kotlin(&code).await,
        "c" | "cpp" | "c++" | "cc" => execute_c_cpp(&code, &language).await,
        "dart" => run_script(&code, "dart", ".dart").await,
        "groovy" => run_script(&code, "groovy", ".groovy").await,
        "scala" => run_script(&code, "scala", ".scala").await,
        _ => Ok(Json(json!({
            "success": false,
            "output": "",
            "error": format!("Unsupported language: {}. Supported: sql, python, javascript, typescript, bash, java, go, rust, ruby, php, perl, lua, r, swift, kotlin, c, cpp, dart, groovy, scala", language)
        }))),
    }
}

async fn execute_sql(pool: &SqlitePool, code: &str) -> AppResult<Json<Value>> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return Ok(Json(json!({
            "success": false,
            "output": "",
            "error": "Empty SQL query"
        })));
    }

    let is_select = trimmed.to_uppercase().starts_with("SELECT")
        || trimmed.to_uppercase().starts_with("WITH")
        || trimmed.to_uppercase().starts_with("PRAGMA");

    if !is_select {
        return Ok(Json(json!({
            "success": false,
            "output": "",
            "error": "Only SELECT/WITH/PRAGMA queries are allowed for safety."
        })));
    }

    match sqlx::query(trimmed).fetch_all(pool).await {
        Ok(rows) => {
            if rows.is_empty() {
                return Ok(Json(json!({
                    "success": true,
                    "output": "Query executed successfully. No rows returned.",
                    "error": ""
                })));
            }

            let mut headers: Vec<String> = vec![];
            if let Some(first_row) = rows.first() {
                for col in first_row.columns() {
                    headers.push(col.name().to_string());
                }
            }

            let mut csv_output = headers.join(" | ") + "\n";
            let separator: String = headers.iter().map(|_| "---").collect::<Vec<_>>().join(" | ");
            csv_output += &separator;
            csv_output += "\n";

            for row in &rows {
                let mut values: Vec<String> = vec![];
                for (i, _col) in row.columns().iter().enumerate() {
                    let val: Option<String> = row.try_get_unchecked(i).unwrap_or(None);
                    values.push(val.unwrap_or_else(|| "NULL".to_string()));
                }
                csv_output += &values.join(" | ");
                csv_output += "\n";
            }

            csv_output += &format!("\n({} rows)", rows.len());

            Ok(Json(json!({
                "success": true,
                "output": csv_output,
                "error": ""
            })))
        }
        Err(e) => Ok(Json(json!({
            "success": false,
            "output": "",
            "error": format!("SQL error: {}", e)
        }))),
    }
}

struct ScriptRunner {
    code: String,
    interpreter: String,
    suffix: String,
    extra_args: Vec<String>,
}

impl ScriptRunner {
    fn new(code: &str, interpreter: &str, suffix: &str) -> Self {
        Self {
            code: code.to_string(),
            interpreter: interpreter.to_string(),
            suffix: suffix.to_string(),
            extra_args: vec![],
        }
    }

    fn with_args(mut self, args: &[&str]) -> Self {
        self.extra_args = args.iter().map(|s| s.to_string()).collect();
        self
    }

    async fn run(self) -> AppResult<Json<Value>> {
        let output = tokio::task::spawn_blocking(move || {
            let tmp = tempfile::NamedTempFile::with_suffix(&self.suffix)
                .map_err(|e| format!("Failed to create temp file: {}", e))?;
            std::fs::write(tmp.path(), &self.code)
                .map_err(|e| format!("Failed to write temp file: {}", e))?;

            let mut cmd = std::process::Command::new(&self.interpreter);
            for arg in &self.extra_args {
                cmd.arg(arg);
            }
            cmd.arg(tmp.path());

            let output = cmd.output()
                .map_err(|e| format!("Failed to execute {}: {}", self.interpreter, e))?;

            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();

            if output.status.success() {
                Ok::<String, String>(stdout)
            } else {
                Err(stderr)
            }
        })
        .await
        .unwrap_or_else(|e| Err(format!("Task error: {}", e)));

        match output {
            Ok(stdout) => Ok(Json(json!({
                "success": true,
                "output": stdout,
                "error": ""
            }))),
            Err(stderr) => Ok(Json(json!({
                "success": false,
                "output": "",
                "error": stderr
            }))),
        }
    }
}

async fn run_script(code: &str, interpreter: &str, suffix: &str) -> AppResult<Json<Value>> {
    ScriptRunner::new(code, interpreter, suffix).run().await
}

async fn run_script_with_args(code: &str, interpreter: &str, suffix: &str, args: &[&str]) -> AppResult<Json<Value>> {
    ScriptRunner::new(code, interpreter, suffix).with_args(args).run().await
}

async fn execute_java(code: &str) -> AppResult<Json<Value>> {
    let code_owned = code.to_string();
    let output = tokio::task::spawn_blocking(move || {
        let class_match = regex_lazy_match(&code_owned, r"public\s+class\s+(\w+)");
        let class_name = class_match.unwrap_or_else(|| "Main".to_string());

        let tmp_dir = tempfile::tempdir()
            .map_err(|e| format!("Failed to create temp dir: {}", e))?;
        let file_path = tmp_dir.path().join(format!("{}.java", class_name));
        std::fs::write(&file_path, &code_owned)
            .map_err(|e| format!("Failed to write temp file: {}", e))?;

        let compile = std::process::Command::new("javac")
            .arg(&file_path)
            .current_dir(tmp_dir.path())
            .output()
            .map_err(|e| format!("Failed to execute javac: {}. Is JDK installed?", e))?;

        if !compile.status.success() {
            let stderr = String::from_utf8_lossy(&compile.stderr).to_string();
            return Err(format!("Compilation error:\n{}", stderr));
        }

        let run = std::process::Command::new("java")
            .arg(&class_name)
            .current_dir(tmp_dir.path())
            .output()
            .map_err(|e| format!("Failed to execute java: {}", e))?;

        let stdout = String::from_utf8_lossy(&run.stdout).to_string();
        let stderr = String::from_utf8_lossy(&run.stderr).to_string();

        if run.status.success() {
            Ok::<String, String>(stdout)
        } else {
            Err(stderr)
        }
    })
    .await
    .unwrap_or_else(|e| Err(format!("Task error: {}", e)));

    match output {
        Ok(stdout) => Ok(Json(json!({
            "success": true,
            "output": stdout,
            "error": ""
        }))),
        Err(stderr) => Ok(Json(json!({
            "success": false,
            "output": "",
            "error": stderr
        }))),
    }
}

async fn execute_go(code: &str) -> AppResult<Json<Value>> {
    let code_owned = code.to_string();
    let output = tokio::task::spawn_blocking(move || {
        let tmp_dir = tempfile::tempdir()
            .map_err(|e| format!("Failed to create temp dir: {}", e))?;
        let file_path = tmp_dir.path().join("main.go");
        std::fs::write(&file_path, &code_owned)
            .map_err(|e| format!("Failed to write temp file: {}", e))?;

        let run = std::process::Command::new("go")
            .args(["run", "main.go"])
            .current_dir(tmp_dir.path())
            .output()
            .map_err(|e| format!("Failed to execute go: {}. Is Go installed?", e))?;

        let stdout = String::from_utf8_lossy(&run.stdout).to_string();
        let stderr = String::from_utf8_lossy(&run.stderr).to_string();

        if run.status.success() {
            Ok::<String, String>(stdout)
        } else {
            Err(stderr)
        }
    })
    .await
    .unwrap_or_else(|e| Err(format!("Task error: {}", e)));

    match output {
        Ok(stdout) => Ok(Json(json!({
            "success": true,
            "output": stdout,
            "error": ""
        }))),
        Err(stderr) => Ok(Json(json!({
            "success": false,
            "output": "",
            "error": stderr
        }))),
    }
}

async fn execute_rust(code: &str) -> AppResult<Json<Value>> {
    let code_owned = code.to_string();
    let output = tokio::task::spawn_blocking(move || {
        let tmp_dir = tempfile::tempdir()
            .map_err(|e| format!("Failed to create temp dir: {}", e))?;
        let src_dir = tmp_dir.path().join("src");
        std::fs::create_dir_all(&src_dir)
            .map_err(|e| format!("Failed to create src dir: {}", e))?;

        let cargo_toml = tmp_dir.path().join("Cargo.toml");
        std::fs::write(&cargo_toml, "[package]\nname = \"temp_run\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
            .map_err(|e| format!("Failed to write Cargo.toml: {}", e))?;

        let main_rs = src_dir.join("main.rs");
        std::fs::write(&main_rs, &code_owned)
            .map_err(|e| format!("Failed to write main.rs: {}", e))?;

        let build = std::process::Command::new("cargo")
            .args(["build", "--release"])
            .current_dir(tmp_dir.path())
            .env("CARGO_HOME", tmp_dir.path().join(".cargo"))
            .env("RUSTUP_HOME", std::env::var("RUSTUP_HOME").unwrap_or_default())
            .output()
            .map_err(|e| format!("Failed to execute cargo: {}. Is Rust installed?", e))?;

        if !build.status.success() {
            let stderr = String::from_utf8_lossy(&build.stderr).to_string();
            return Err(format!("Compilation error:\n{}", stderr));
        }

        let bin_path = tmp_dir.path().join("target/release/temp_run");
        let run = std::process::Command::new(&bin_path)
            .output()
            .map_err(|e| format!("Failed to execute binary: {}", e))?;

        let stdout = String::from_utf8_lossy(&run.stdout).to_string();
        let stderr = String::from_utf8_lossy(&run.stderr).to_string();

        if run.status.success() {
            Ok::<String, String>(stdout)
        } else {
            Err(stderr)
        }
    })
    .await
    .unwrap_or_else(|e| Err(format!("Task error: {}", e)));

    match output {
        Ok(stdout) => Ok(Json(json!({
            "success": true,
            "output": stdout,
            "error": ""
        }))),
        Err(stderr) => Ok(Json(json!({
            "success": false,
            "output": "",
            "error": stderr
        }))),
    }
}

async fn execute_kotlin(code: &str) -> AppResult<Json<Value>> {
    let code_owned = code.to_string();
    let output = tokio::task::spawn_blocking(move || {
        let tmp = tempfile::NamedTempFile::with_suffix(".kt")
            .map_err(|e| format!("Failed to create temp file: {}", e))?;
        std::fs::write(tmp.path(), &code_owned)
            .map_err(|e| format!("Failed to write temp file: {}", e))?;

        let run = std::process::Command::new("kotlinc")
            .args(["-script", tmp.path().to_str().unwrap_or("")])
            .output()
            .map_err(|e| format!("Failed to execute kotlinc: {}. Is Kotlin installed?", e))?;

        let stdout = String::from_utf8_lossy(&run.stdout).to_string();
        let stderr = String::from_utf8_lossy(&run.stderr).to_string();

        if run.status.success() {
            Ok::<String, String>(stdout)
        } else {
            Err(stderr)
        }
    })
    .await
    .unwrap_or_else(|e| Err(format!("Task error: {}", e)));

    match output {
        Ok(stdout) => Ok(Json(json!({
            "success": true,
            "output": stdout,
            "error": ""
        }))),
        Err(stderr) => Ok(Json(json!({
            "success": false,
            "output": "",
            "error": stderr
        }))),
    }
}

async fn execute_c_cpp(code: &str, language: &str) -> AppResult<Json<Value>> {
    let code_owned = code.to_string();
    let lang_owned = language.to_string();
    let output = tokio::task::spawn_blocking(move || {
        let is_cpp = lang_owned == "cpp" || lang_owned == "c++" || lang_owned == "cc";
        let (compiler, suffix, extra_flag): (&str, &str, Option<&str>) = if is_cpp {
            ("g++", ".cpp", Some("-std=c++17"))
        } else {
            ("gcc", ".c", Some("-std=c11"))
        };

        let tmp_dir = tempfile::tempdir()
            .map_err(|e| format!("Failed to create temp dir: {}", e))?;
        let src_path = tmp_dir.path().join(format!("main{}", suffix));
        let bin_path = tmp_dir.path().join("main");

        std::fs::write(&src_path, &code_owned)
            .map_err(|e| format!("Failed to write temp file: {}", e))?;

        let mut compile_cmd = std::process::Command::new(compiler);
        compile_cmd.arg(&src_path).arg("-o").arg(&bin_path);
        if let Some(flag) = extra_flag {
            compile_cmd.arg(flag);
        }
        compile_cmd.arg("-lm");

        let compile = compile_cmd.output()
            .map_err(|e| format!("Failed to execute {}: {}. Is it installed?", compiler, e))?;

        if !compile.status.success() {
            let stderr = String::from_utf8_lossy(&compile.stderr).to_string();
            return Err(format!("Compilation error:\n{}", stderr));
        }

        let run = std::process::Command::new(&bin_path)
            .output()
            .map_err(|e| format!("Failed to execute binary: {}", e))?;

        let stdout = String::from_utf8_lossy(&run.stdout).to_string();
        let stderr = String::from_utf8_lossy(&run.stderr).to_string();

        if run.status.success() {
            Ok::<String, String>(stdout)
        } else {
            Err(stderr)
        }
    })
    .await
    .unwrap_or_else(|e| Err(format!("Task error: {}", e)));

    match output {
        Ok(stdout) => Ok(Json(json!({
            "success": true,
            "output": stdout,
            "error": ""
        }))),
        Err(stderr) => Ok(Json(json!({
            "success": false,
            "output": "",
            "error": stderr
        }))),
    }
}

fn regex_lazy_match(text: &str, pattern: &str) -> Option<String> {
    let re = regex::Regex::new(pattern).ok()?;
    let cap = re.captures(text)?;
    Some(cap[1].to_string())
}
