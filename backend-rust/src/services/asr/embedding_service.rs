use crate::errors::{AppError, AppResult};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingModelConfig {
    pub model_name: String,
    pub model_type: EmbeddingModelType,
    pub model_dir: String,
    pub dimension: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum EmbeddingModelType {
    BgeBaseZh,
    Qwen3Embedding,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingResult {
    pub embedding: Vec<f32>,
    pub model: String,
    pub dimension: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltinModelInfo {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sidecar_id: String,
    pub model_type: String,
    pub dimension: usize,
    pub description: String,
    pub hf_repo: String,
    pub ms_repo: String,
    pub loaded: bool,
    pub installed: bool,
}

pub struct EmbeddingService;

impl EmbeddingService {
    pub fn get_supported_models() -> Vec<EmbeddingModelConfig> {
        vec![
            EmbeddingModelConfig {
                model_name: "bge-base-zh-v1.5".to_string(),
                model_type: EmbeddingModelType::BgeBaseZh,
                model_dir: "models/bge-base-zh-v1.5".to_string(),
                dimension: 768,
            },
            EmbeddingModelConfig {
                model_name: "Qwen3-Embedding-0.6B".to_string(),
                model_type: EmbeddingModelType::Qwen3Embedding,
                model_dir: "models/Qwen3-Embedding-0.6B".to_string(),
                dimension: 1024,
            },
        ]
    }

    pub fn get_builtin_models() -> Vec<BuiltinModelInfo> {
        vec![
            BuiltinModelInfo {
                name: "bge-base-zh-v1.5".to_string(),
                sidecar_id: "bge-base-zh-v1.5".to_string(),
                model_type: "embedding".to_string(),
                dimension: 768,
                description: "BGE 中文基础嵌入模型 (768维)".to_string(),
                hf_repo: "BAAI/bge-base-zh-v1.5".to_string(),
                ms_repo: "Xorbits/bge-base-zh-v1.5".to_string(),
                loaded: false,
                installed: false,
            },
            BuiltinModelInfo {
                name: "Qwen3-Embedding-0.6B".to_string(),
                sidecar_id: "Qwen3-Embedding-0.6B".to_string(),
                model_type: "embedding".to_string(),
                dimension: 1024,
                description: "Qwen3 嵌入模型 (1024维)".to_string(),
                hf_repo: "Qwen/Qwen3-Embedding-0.6B".to_string(),
                ms_repo: "Qwen/Qwen3-Embedding-0.6B".to_string(),
                loaded: false,
                installed: false,
            },
        ]
    }

    pub fn get_builtin_asr_models() -> Vec<BuiltinModelInfo> {
        vec![
            BuiltinModelInfo {
                name: "SenseVoice".to_string(),
                sidecar_id: "sensevoice".to_string(),
                model_type: "asr".to_string(),
                dimension: 0,
                description: "阿里 SenseVoice 语音识别模型".to_string(),
                hf_repo: "csukuangfj/sherpa-onnx-sensevoice-zh".to_string(),
                ms_repo: "xiaowangge/sherpa-onnx-sense-voice-small".to_string(),
                loaded: false,
                installed: false,
            },
            BuiltinModelInfo {
                name: "Paraformer-zh".to_string(),
                sidecar_id: "paraformer".to_string(),
                model_type: "asr".to_string(),
                dimension: 0,
                description: "阿里 Paraformer 中文语音识别模型".to_string(),
                hf_repo: "csukuangfj/sherpa-onnx-paraformer-zh-2023-09-14".to_string(),
                ms_repo: "pengzhendong/sherpa-onnx-paraformer-zh".to_string(),
                loaded: false,
                installed: false,
            },
            BuiltinModelInfo {
                name: "Qwen3-ASR-1.7B".to_string(),
                sidecar_id: "qwen3_asr".to_string(),
                model_type: "asr".to_string(),
                dimension: 0,
                description: "Qwen3 语音识别模型 (1.7B)".to_string(),
                hf_repo: "csukuangfj/sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25".to_string(),
                ms_repo: "Qwen/Qwen3-ASR-1.7B".to_string(),
                loaded: false,
                installed: false,
            },
        ]
    }

    fn get_sidecar_url() -> String {
        std::env::var("SIDECAR_URL").unwrap_or_else(|_| "http://localhost:8765".to_string())
    }

    fn get_sidecar_token() -> String {
        std::env::var("SIDECAR_TOKEN").unwrap_or_else(|_| "transcribe-sidecar-token".to_string())
    }

    fn resolve_sidecar_id(model_name: &str) -> String {
        let all_models: Vec<BuiltinModelInfo> = {
            let mut m = Self::get_builtin_models();
            m.extend(Self::get_builtin_asr_models());
            m
        };
        if let Some(info) = all_models.iter().find(|m| m.name == model_name) {
            if !info.sidecar_id.is_empty() {
                return info.sidecar_id.clone();
            }
        }
        model_name.to_string()
    }

    pub async fn compute_embedding_builtin(
        model: &str,
        text: &str,
    ) -> AppResult<EmbeddingResult> {
        let sidecar_url = Self::get_sidecar_url();
        let client = reqwest::Client::new();
        let url = format!("{}/embed", sidecar_url);

        let body = serde_json::json!({
            "text": text,
            "model": model,
        });

        let resp = client
            .post(&url)
            .header("Content-Type", "application/json")
            .header("X-Sidecar-Token", Self::get_sidecar_token())
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Sidecar embed request failed: {}", e)))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::AIProvider(format!(
                "Sidecar embed failed ({}): {}",
                status, body
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Sidecar embed response parse failed: {}", e)))?;

        let data = json.get("data").unwrap_or(&json);

        let embedding = data
            .get("embedding")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_f64().map(|f| f as f32))
                    .collect::<Vec<f32>>()
            })
            .unwrap_or_default();

        let model_name = data
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or(model)
            .to_string();

        let dimension = data
            .get("dimension")
            .and_then(|v| v.as_u64())
            .unwrap_or(embedding.len() as u64) as usize;

        Ok(EmbeddingResult {
            dimension,
            embedding,
            model: model_name,
        })
    }

    pub async fn compute_embedding(
        api_key: &str,
        base_url: &str,
        model: &str,
        text: &str,
    ) -> AppResult<EmbeddingResult> {
        let client = reqwest::Client::new();
        let url = format!("{}/v1/embeddings", base_url);

        let body = serde_json::json!({
            "model": model,
            "input": text,
        });

        let resp = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", api_key))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Embedding request failed: {}", e)))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::Internal(anyhow::anyhow!(
                "Embedding API failed ({}): {}",
                status,
                body
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Embedding response parse failed: {}", e)))?;

        let embedding = json
            .pointer("/data/0/embedding")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_f64().map(|f| f as f32))
                    .collect::<Vec<f32>>()
            })
            .unwrap_or_default();

        Ok(EmbeddingResult {
            dimension: embedding.len(),
            embedding,
            model: model.to_string(),
        })
    }

    pub async fn load_builtin_model(model_name: &str) -> AppResult<serde_json::Value> {
        let sidecar_id = Self::resolve_sidecar_id(model_name);
        let sidecar_url = Self::get_sidecar_url();
        let client = reqwest::Client::new();
        let url = format!("{}/load-model", sidecar_url);

        let body = serde_json::json!({
            "model_name": sidecar_id,
        });

        let resp = client
            .post(&url)
            .header("Content-Type", "application/json")
            .header("X-Sidecar-Token", Self::get_sidecar_token())
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Load model request failed: {}", e)))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::AIProvider(format!(
                "Load model failed ({}): {}",
                status, body
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Load model response parse failed: {}", e)))?;

        Ok(json)
    }

    pub async fn get_sidecar_builtin_models() -> AppResult<Vec<BuiltinModelInfo>> {
        let sidecar_url = Self::get_sidecar_url();
        let client = reqwest::Client::new();
        let url = format!("{}/builtin-models", sidecar_url);

        let resp = client
            .get(&url)
            .header("X-Sidecar-Token", Self::get_sidecar_token())
            .send()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Failed to fetch builtin models: {}", e)))?;

        if !resp.status().is_success() {
            return Ok(Self::get_builtin_models());
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|_| AppError::Internal(anyhow::anyhow!("Failed to parse builtin models response")))?;

        if let Some(models_arr) = json.get("models").and_then(|v| v.as_array()) {
            let models: Vec<BuiltinModelInfo> = models_arr
                .iter()
                .filter_map(|v| serde_json::from_value(v.clone()).ok())
                .collect();
            if !models.is_empty() {
                return Ok(models);
            }
        }

        let mut all_models = Vec::new();

        if let Some(asr_arr) = json.get("asr").and_then(|v| v.as_array()) {
            for m in asr_arr {
                let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let name = m.get("name").and_then(|v| v.as_str()).unwrap_or(id);
                let loaded = m.get("loaded").and_then(|v| v.as_bool()).unwrap_or(false);
                let installed = m.get("installed").and_then(|v| v.as_bool()).unwrap_or(false);
                let sidecar_hf = m.get("hf_repo").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let sidecar_ms = m.get("ms_repo").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let local = Self::get_builtin_asr_models();
                let info = local.iter().find(|l| l.name == id || l.name == name);
                all_models.push(BuiltinModelInfo {
                    name: name.to_string(),
                    sidecar_id: id.to_string(),
                    model_type: "asr".to_string(),
                    dimension: info.map(|i| i.dimension).unwrap_or(0),
                    description: info.map(|i| i.description.clone()).unwrap_or_else(|| name.to_string()),
                    hf_repo: if sidecar_hf.is_empty() { info.map(|i| i.hf_repo.clone()).unwrap_or_default() } else { sidecar_hf },
                    ms_repo: if sidecar_ms.is_empty() { info.map(|i| i.ms_repo.clone()).unwrap_or_default() } else { sidecar_ms },
                    loaded,
                    installed,
                });
            }
        }

        if let Some(emb_arr) = json.get("embedding").and_then(|v| v.as_array()) {
            for m in emb_arr {
                let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let name = m.get("name").and_then(|v| v.as_str()).unwrap_or(id);
                let dimension = m.get("dimension").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let loaded = m.get("loaded").and_then(|v| v.as_bool()).unwrap_or(false);
                let installed = m.get("installed").and_then(|v| v.as_bool()).unwrap_or(false);
                let hf_repo = m.get("hf_repo").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let ms_repo = m.get("ms_repo").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let local = Self::get_builtin_models();
                let info = local.iter().find(|l| l.name == id || l.name == name);
                all_models.push(BuiltinModelInfo {
                    name: name.to_string(),
                    sidecar_id: id.to_string(),
                    model_type: "embedding".to_string(),
                    dimension,
                    description: info.map(|i| i.description.clone()).unwrap_or_else(|| name.to_string()),
                    hf_repo: if hf_repo.is_empty() { info.map(|i| i.hf_repo.clone()).unwrap_or_default() } else { hf_repo },
                    ms_repo: if ms_repo.is_empty() { info.map(|i| i.ms_repo.clone()).unwrap_or_default() } else { ms_repo },
                    loaded,
                    installed,
                });
            }
        }

        if all_models.is_empty() {
            let mut emb = Self::get_builtin_models();
            let asr = Self::get_builtin_asr_models();
            all_models.append(&mut emb);
            all_models.extend(asr);
        }

        Ok(all_models)
    }

    pub async fn download_builtin_model(
        model_name: &str,
        source: &str,
    ) -> AppResult<serde_json::Value> {
        let sidecar_id = Self::resolve_sidecar_id(model_name);
        let sidecar_url = Self::get_sidecar_url();
        let client = reqwest::Client::new();
        let url = format!("{}/download-model", sidecar_url);

        let body = serde_json::json!({
            "model_name": sidecar_id,
            "source": source,
        });

        let resp = client
            .post(&url)
            .header("Content-Type", "application/json")
            .header("X-Sidecar-Token", Self::get_sidecar_token())
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Download request failed: {}", e)))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::AIProvider(format!(
                "Download failed ({}): {}",
                status, body
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Download response parse failed: {}", e)))?;

        Ok(json)
    }

    pub async fn get_download_status(task_id: &str) -> AppResult<serde_json::Value> {
        let sidecar_url = Self::get_sidecar_url();
        let client = reqwest::Client::new();
        let url = format!("{}/download-status/{}", sidecar_url, task_id);

        let resp = client
            .get(&url)
            .header("X-Sidecar-Token", Self::get_sidecar_token())
            .send()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Download status request failed: {}", e)))?;

        if !resp.status().is_success() {
            let status = resp.status();
            return Err(AppError::AIProvider(format!(
                "Download status failed ({})",
                status
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Download status parse failed: {}", e)))?;

        Ok(json)
    }
}
