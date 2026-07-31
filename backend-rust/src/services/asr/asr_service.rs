use crate::errors::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AsrModelConfig {
    pub model_name: String,
    pub model_type: AsrModelType,
    pub model_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AsrModelType {
    SenseVoice,
    Paraformer,
    Qwen3Asr,
    SherpaOnnx,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptionResult {
    pub text: String,
    pub segments: Vec<TranscriptionSegment>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptionSegment {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

pub struct AsrService;

impl AsrService {
    pub async fn extract_audio(video_path: &str, output_path: &str) -> AppResult<String> {
        let output = Command::new("ffmpeg")
            .args([
                "-i", video_path,
                "-vn",
                "-acodec", "pcm_s16le",
                "-ar", "16000",
                "-ac", "1",
                "-y",
                output_path,
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("ffmpeg execution failed: {}", e)))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AppError::Internal(anyhow::anyhow!(
                "ffmpeg audio extraction failed: {}",
                stderr
            )));
        }

        Ok(output_path.to_string())
    }

    pub async fn transcribe_with_sidecar(
        sidecar_url: &str,
        audio_path: &str,
        model: Option<&str>,
    ) -> AppResult<TranscriptionResult> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(600))
            .build()
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Failed to build reqwest client: {}", e)))?;
        let url = format!("{}/transcribe", sidecar_url);

        let mut body = serde_json::json!({
            "audio_path": audio_path,
        });

        if let Some(m) = model {
            body["model"] = serde_json::json!(m);
        }

        tracing::info!("Sending transcription request to sidecar: url={}, audio_path={}, model={:?}", url, audio_path, model);

        let sidecar_token = std::env::var("SIDECAR_TOKEN").unwrap_or_else(|_| "transcribe-sidecar-token".to_string());
        let resp = client
            .post(&url)
            .header("Content-Type", "application/json")
            .header("X-Sidecar-Token", &sidecar_token)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Sidecar request failed: {}", e)))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let error_body = resp.text().await.unwrap_or_default();
            tracing::error!("Sidecar returned error status {}: {}", status, error_body);
            return Err(AppError::Internal(anyhow::anyhow!(
                "Sidecar returned status {}: {}",
                status,
                error_body
            )));
        }

        let raw_text = resp.text().await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Sidecar response read failed: {}", e)))?;
        tracing::info!("Sidecar raw response length: {} bytes", raw_text.len());

        let json: serde_json::Value = serde_json::from_str(&raw_text)
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Sidecar response parse failed: {} (raw: {})", e, &raw_text[..raw_text.len().min(500)])))?;

        let status = json.get("status").and_then(|v| v.as_str()).unwrap_or("");
        if status == "error" {
            let error_msg = json.get("error").and_then(|v| v.as_str()).unwrap_or("Unknown error");
            tracing::error!("Sidecar returned error in JSON: {}", error_msg);
            return Err(AppError::Internal(anyhow::anyhow!("Sidecar error: {}", error_msg)));
        }

        let data = json
            .get("data")
            .ok_or_else(|| AppError::Internal(anyhow::anyhow!("Missing 'data' field in sidecar response, raw keys: {:?}", json.as_object().map(|o| o.keys().collect::<Vec<_>>()))))?
            .clone();

        let text = data
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        tracing::info!("Sidecar transcription result: text length={}, segments count={}", text.len(), data.get("segments").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0));

        let segments = data
            .get("segments")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let start = item.get("start").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let end = item.get("end").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let seg_text = item.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        if seg_text.is_empty() {
                            None
                        } else {
                            Some(TranscriptionSegment { start, end, text: seg_text })
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let language = data
            .get("language")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        Ok(TranscriptionResult {
            text,
            segments,
            language,
        })
    }

    pub async fn get_sidecar_models(sidecar_url: &str) -> AppResult<serde_json::Value> {
        let sidecar_token = std::env::var("SIDECAR_TOKEN").unwrap_or_else(|_| "transcribe-sidecar-token".to_string());
        let client = reqwest::Client::new();
        let url = format!("{}/models", sidecar_url);

        let resp = client
            .get(&url)
            .header("X-Sidecar-Token", &sidecar_token)
            .send()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Sidecar models request failed: {}", e)))?;

        if !resp.status().is_success() {
            return Err(AppError::Internal(anyhow::anyhow!(
                "Sidecar models returned status: {}",
                resp.status()
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Sidecar models parse failed: {}", e)))?;

        Ok(json)
    }

    pub async fn check_sidecar_health(sidecar_url: &str) -> bool {
        let client = reqwest::Client::new();
        let url = format!("{}/health", sidecar_url);

        match client.get(&url).send().await {
            Ok(resp) => resp.status().is_success(),
            Err(_) => false,
        }
    }

    pub fn get_supported_models() -> Vec<AsrModelConfig> {
        vec![
            AsrModelConfig {
                model_name: "SenseVoice".to_string(),
                model_type: AsrModelType::SenseVoice,
                model_dir: "models/SenseVoice".to_string(),
            },
            AsrModelConfig {
                model_name: "Paraformer-zh".to_string(),
                model_type: AsrModelType::Paraformer,
                model_dir: "models/paraformer-zh".to_string(),
            },
            AsrModelConfig {
                model_name: "Qwen3-ASR-1.7B".to_string(),
                model_type: AsrModelType::Qwen3Asr,
                model_dir: "models/Qwen3-ASR-1.7B".to_string(),
            },
            AsrModelConfig {
                model_name: "sherpa-onnx (SenseVoice)".to_string(),
                model_type: AsrModelType::SherpaOnnx,
                model_dir: "models/sherpa-onnx-sensevoice".to_string(),
            },
        ]
    }
}
