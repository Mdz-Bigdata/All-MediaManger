use crate::errors::{AppError, AppResult};
use crate::services::ai_providers::base::*;
use crate::services::ai_providers::http_client;
use async_trait::async_trait;
use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use serde_json::{json, Value};

pub struct AnthropicProvider {
    base_url: String,
}

impl AnthropicProvider {
    pub fn new() -> Self {
        Self {
            base_url: "https://api.anthropic.com".to_string(),
        }
    }
}

#[async_trait]
impl AIProvider for AnthropicProvider {
    fn name(&self) -> &str {
        "anthropic"
    }

    async fn list_models(&self, api_key: &str) -> AppResult<Vec<ModelInfo>> {
        let client = http_client::shared_client();
        let url = format!("{}/v1/models", self.base_url);

        let resp = client
            .get(&url)
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .send()
            .await
            .map_err(|e| AppError::AIProvider(format!("Anthropic list models failed: {}", e)))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::AIProvider(format!(
                "Anthropic list models failed ({}): {}",
                status, body
            )));
        }

        let json: Value = resp
            .json()
            .await
            .map_err(|e| AppError::AIProvider(format!("Anthropic parse failed: {}", e)))?;

        let models = json
            .get("data")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let result: Vec<ModelInfo> = models
            .iter()
            .filter_map(|m| {
                let id = m.get("id")?.as_str()?.to_string();
                let model_type = classify_model(&id, "anthropic");
                Some(ModelInfo {
                    name: id.clone(),
                    id,
                    model_type,
                    provider: "anthropic".to_string(),
                    multimodal: model_type == ModelType::Video,
                })
            })
            .collect();

        Ok(result)
    }

    async fn test_connection(&self, api_key: &str, model_id: &str) -> AppResult<bool> {
        let client = http_client::shared_client();
        let url = format!("{}/v1/messages", self.base_url);

        let body = json!({
            "model": model_id,
            "max_tokens": 5,
            "messages": [{"role": "user", "content": "Hi"}],
        });

        let resp = client
            .post(&url)
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::AIProvider(format!("Anthropic test failed: {}", e)))?;

        Ok(resp.status().is_success())
    }

    async fn chat(&self, api_key: &str, model_id: &str, messages: &[ChatMessage]) -> AppResult<String> {
        let client = http_client::shared_client();
        let url = format!("{}/v1/messages", self.base_url);

        let mut system_msg = String::new();
        let mut api_messages: Vec<Value> = Vec::new();

        for msg in messages {
            if msg.role == "system" {
                system_msg = msg.content.clone();
            } else {
                api_messages.push(json!({
                    "role": msg.role,
                    "content": msg.content,
                }));
            }
        }

        let mut body = json!({
            "model": model_id,
            "max_tokens": 4096,
            "messages": api_messages,
        });

        if !system_msg.is_empty() {
            body["system"] = json!(system_msg);
        }

        let resp = client
            .post(&url)
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::AIProvider(format!("Anthropic chat failed: {}", e)))?;

        let json: Value = resp
            .json()
            .await
            .map_err(|e| AppError::AIProvider(format!("Anthropic response parse failed: {}", e)))?;

        let content = json
            .get("content")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .and_then(|block| block.get("text"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        Ok(content)
    }

    async fn chat_stream(
        &self,
        api_key: &str,
        model_id: &str,
        messages: &[ChatMessage],
        sender: flume::Sender<StreamChunk>,
    ) -> AppResult<()> {
        let client = http_client::stream_client();
        let url = format!("{}/v1/messages", self.base_url);

        let mut system_msg = String::new();
        let mut api_messages: Vec<Value> = Vec::new();

        for msg in messages {
            if msg.role == "system" {
                system_msg = msg.content.clone();
            } else {
                api_messages.push(json!({
                    "role": msg.role,
                    "content": msg.content,
                }));
            }
        }

        let mut body = json!({
            "model": model_id,
            "max_tokens": 4096,
            "messages": api_messages,
            "stream": true,
        });

        if !system_msg.is_empty() {
            body["system"] = json!(system_msg);
        }

        let resp = client
            .post(&url)
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                tracing::error!("Anthropic stream request to {} failed: {}", url, e);
                AppError::AIProvider(format!("Anthropic stream failed: {}", e))
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body_text = resp.text().await.unwrap_or_default();
            return Err(AppError::AIProvider(format!(
                "Anthropic stream failed ({}): {}",
                status, body_text
            )));
        }

        let stream = resp.bytes_stream().eventsource();

        tokio::pin!(stream);

        while let Some(event) = stream.next().await {
            match event {
                Ok(event) => {
                    if let Ok(json) = serde_json::from_str::<Value>(&event.data) {
                        let event_type = json
                            .get("type")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");

                        match event_type {
                            "content_block_delta" => {
                                let delta = json
                                    .pointer("/delta/text")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");

                                if !delta.is_empty() {
                                    let _ = sender.send(StreamChunk {
                                        delta: delta.to_string(),
                                        done: false,
                                    });
                                }
                            }
                            "message_stop" => {
                                let _ = sender.send(StreamChunk {
                                    delta: String::new(),
                                    done: true,
                                });
                                break;
                            }
                            _ => {}
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("Anthropic SSE error: {:?}", e);
                    break;
                }
            }
        }

        Ok(())
    }
}
