use crate::errors::{AppError, AppResult};
use crate::services::ai_providers::base::*;
use crate::services::ai_providers::http_client;
use async_trait::async_trait;
use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use serde_json::{json, Value};

pub struct OpenAIProvider {
    base_url: String,
    name: String,
}

impl OpenAIProvider {
    pub fn new(name: &str, base_url: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            name: name.to_string(),
        }
    }
}

#[async_trait]
impl AIProvider for OpenAIProvider {
    fn name(&self) -> &str {
        &self.name
    }

    async fn list_models(&self, api_key: &str) -> AppResult<Vec<ModelInfo>> {
        let client = http_client::shared_client();
        let url = format!("{}/models", self.base_url);

        let resp = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", api_key))
            .send()
            .await
            .map_err(|e| AppError::AIProvider(format!("List models request failed: {}", e)))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::AIProvider(format!(
                "List models failed ({}): {}",
                status, body
            )));
        }

        let json: Value = resp
            .json()
            .await
            .map_err(|e| AppError::AIProvider(format!("List models parse failed: {}", e)))?;

        let models = json
            .get("data")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let result: Vec<ModelInfo> = models
            .iter()
            .filter_map(|m| {
                let id = m.get("id")?.as_str()?.to_string();
                let model_type = classify_model(&id, &self.name);
                let multimodal = model_type == ModelType::Video;
                Some(ModelInfo {
                    name: id.clone(),
                    id,
                    model_type,
                    provider: self.name.clone(),
                    multimodal,
                })
            })
            .collect();

        Ok(result)
    }

    async fn test_connection(&self, api_key: &str, model_id: &str) -> AppResult<bool> {
        let client = http_client::shared_client();
        let url = format!("{}/chat/completions", self.base_url);

        let body = json!({
            "model": model_id,
            "messages": [{"role": "user", "content": "Hi"}],
            "max_tokens": 5,
            "stream": false,
        });

        let resp = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", api_key))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::AIProvider(format!("Test connection failed: {}", e)))?;

        Ok(resp.status().is_success())
    }

    async fn chat(&self, api_key: &str, model_id: &str, messages: &[ChatMessage]) -> AppResult<String> {
        let client = http_client::shared_client();
        let url = format!("{}/chat/completions", self.base_url);

        let msgs: Vec<Value> = messages
            .iter()
            .map(|m| json!({"role": m.role, "content": m.content}))
            .collect();

        let body = json!({
            "model": model_id,
            "messages": msgs,
            "stream": false,
        });

        let resp = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", api_key))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::AIProvider(format!("Chat request failed: {}", e)))?;

        let json: Value = resp
            .json()
            .await
            .map_err(|e| AppError::AIProvider(format!("Chat response parse failed: {}", e)))?;

        let content = json
            .pointer("/choices/0/message/content")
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
        let url = format!("{}/chat/completions", self.base_url);

        let msgs: Vec<Value> = messages
            .iter()
            .map(|m| json!({"role": m.role, "content": m.content}))
            .collect();

        let body = json!({
            "model": model_id,
            "messages": msgs,
            "stream": true,
        });

        let resp = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", api_key))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                tracing::error!("Stream request to {} failed: {}", url, e);
                AppError::AIProvider(format!("Stream request failed: {}", e))
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body_text = resp.text().await.unwrap_or_default();
            return Err(AppError::AIProvider(format!(
                "Stream request failed ({}): {}",
                status, body_text
            )));
        }

        let stream = resp.bytes_stream().eventsource();

        tokio::pin!(stream);

        while let Some(event) = stream.next().await {
            match event {
                Ok(event) => {
                    if event.data == "[DONE]" {
                        let _ = sender.send(StreamChunk {
                            delta: String::new(),
                            done: true,
                        });
                        break;
                    }

                    if let Ok(json) = serde_json::from_str::<Value>(&event.data) {
                        let delta = json
                            .pointer("/choices/0/delta/content")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");

                        let finish_reason = json
                            .pointer("/choices/0/finish_reason")
                            .and_then(|v| v.as_str());

                        if !delta.is_empty() {
                            let _ = sender.send(StreamChunk {
                                delta: delta.to_string(),
                                done: false,
                            });
                        }

                        if finish_reason == Some("stop") {
                            let _ = sender.send(StreamChunk {
                                delta: String::new(),
                                done: true,
                            });
                            break;
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("SSE parse error: {:?}", e);
                    break;
                }
            }
        }

        Ok(())
    }
}
