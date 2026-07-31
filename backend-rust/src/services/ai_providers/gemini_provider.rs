use crate::errors::{AppError, AppResult};
use crate::services::ai_providers::base::*;
use crate::services::ai_providers::http_client;
use async_trait::async_trait;
use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use serde_json::{json, Value};

pub struct GeminiProvider {
    base_url: String,
}

impl GeminiProvider {
    pub fn new() -> Self {
        Self {
            base_url: "https://generativelanguage.googleapis.com".to_string(),
        }
    }
}

#[async_trait]
impl AIProvider for GeminiProvider {
    fn name(&self) -> &str {
        "gemini"
    }

    async fn list_models(&self, api_key: &str) -> AppResult<Vec<ModelInfo>> {
        let client = http_client::shared_client();
        let url = format!("{}/v1beta/models?key={}", self.base_url, api_key);

        let resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| AppError::AIProvider(format!("Gemini list models failed: {}", e)))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::AIProvider(format!(
                "Gemini list models failed ({}): {}",
                status, body
            )));
        }

        let json: Value = resp
            .json()
            .await
            .map_err(|e| AppError::AIProvider(format!("Gemini parse failed: {}", e)))?;

        let models = json
            .get("models")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let result: Vec<ModelInfo> = models
            .iter()
            .filter_map(|m| {
                let name = m.get("name")?.as_str()?.to_string();
                let id = name.strip_prefix("models/").unwrap_or(&name).to_string();
                let display_name = m
                    .get("displayName")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&id)
                    .to_string();

                let supported_methods = m
                    .get("supportedGenerationMethods")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();

                if !supported_methods.contains(&"generateContent".to_string())
                    && !supported_methods.contains(&"generateAnswer".to_string())
                {
                    return None;
                }

                let model_type = classify_model(&id, "gemini");
                let multimodal = model_type == ModelType::Video;

                Some(ModelInfo {
                    id,
                    name: display_name,
                    model_type,
                    provider: "gemini".to_string(),
                    multimodal,
                })
            })
            .collect();

        Ok(result)
    }

    async fn test_connection(&self, api_key: &str, model_id: &str) -> AppResult<bool> {
        let client = http_client::shared_client();
        let url = format!(
            "{}/v1beta/models/{}:generateContent?key={}",
            self.base_url, model_id, api_key
        );

        let body = json!({
            "contents": [{"parts": [{"text": "Hi"}]}],
            "generationConfig": {"maxOutputTokens": 5}
        });

        let resp = client
            .post(&url)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::AIProvider(format!("Gemini test failed: {}", e)))?;

        Ok(resp.status().is_success())
    }

    async fn chat(&self, api_key: &str, model_id: &str, messages: &[ChatMessage]) -> AppResult<String> {
        let client = http_client::shared_client();
        let url = format!(
            "{}/v1beta/models/{}:generateContent?key={}",
            self.base_url, model_id, api_key
        );

        let mut system_instruction: Option<Value> = None;
        let mut contents: Vec<Value> = Vec::new();

        for msg in messages {
            match msg.role.as_str() {
                "system" => {
                    system_instruction = Some(json!({"parts": [{"text": msg.content}]}));
                }
                "user" => {
                    contents.push(json!({
                        "role": "user",
                        "parts": [{"text": msg.content}]
                    }));
                }
                "assistant" => {
                    contents.push(json!({
                        "role": "model",
                        "parts": [{"text": msg.content}]
                    }));
                }
                _ => {}
            }
        }

        let mut body = json!({"contents": contents});
        if let Some(si) = system_instruction {
            body["systemInstruction"] = si;
        }

        let resp = client
            .post(&url)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::AIProvider(format!("Gemini chat failed: {}", e)))?;

        let json: Value = resp
            .json()
            .await
            .map_err(|e| AppError::AIProvider(format!("Gemini response parse failed: {}", e)))?;

        let content = json
            .pointer("/candidates/0/content/parts/0/text")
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
        let url = format!(
            "{}/v1beta/models/{}:streamGenerateContent?alt=sse&key={}",
            self.base_url, model_id, api_key
        );

        let mut system_instruction: Option<Value> = None;
        let mut contents: Vec<Value> = Vec::new();

        for msg in messages {
            match msg.role.as_str() {
                "system" => {
                    system_instruction = Some(json!({"parts": [{"text": msg.content}]}));
                }
                "user" => {
                    contents.push(json!({
                        "role": "user",
                        "parts": [{"text": msg.content}]
                    }));
                }
                "assistant" => {
                    contents.push(json!({
                        "role": "model",
                        "parts": [{"text": msg.content}]
                    }));
                }
                _ => {}
            }
        }

        let mut body = json!({"contents": contents});
        if let Some(si) = system_instruction {
            body["systemInstruction"] = si;
        }

        let resp = client
            .post(&url)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                tracing::error!("Gemini stream request to {} failed: {}", url, e);
                AppError::AIProvider(format!("Gemini stream failed: {}", e))
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body_text = resp.text().await.unwrap_or_default();
            return Err(AppError::AIProvider(format!(
                "Gemini stream failed ({}): {}",
                status, body_text
            )));
        }

        let stream = resp.bytes_stream().eventsource();
        tokio::pin!(stream);

        while let Some(event) = stream.next().await {
            match event {
                Ok(event) => {
                    if let Ok(json) = serde_json::from_str::<Value>(&event.data) {
                        let text = json
                            .pointer("/candidates/0/content/parts/0/text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");

                        if !text.is_empty() {
                            let _ = sender.send(StreamChunk {
                                delta: text.to_string(),
                                done: false,
                            });
                        }

                        let finish_reason = json
                            .pointer("/candidates/0/finishReason")
                            .and_then(|v| v.as_str());

                        if finish_reason == Some("STOP") {
                            let _ = sender.send(StreamChunk {
                                delta: String::new(),
                                done: true,
                            });
                            break;
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("Gemini SSE error: {:?}", e);
                    break;
                }
            }
        }

        Ok(())
    }
}
