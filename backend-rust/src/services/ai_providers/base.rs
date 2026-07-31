use crate::errors::AppResult;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum ModelType {
    Text,
    Image,
    Video,
}

impl std::fmt::Display for ModelType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModelType::Text => write!(f, "text"),
            ModelType::Image => write!(f, "image"),
            ModelType::Video => write!(f, "video"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub model_type: ModelType,
    pub provider: String,
    pub multimodal: bool,
}

pub fn classify_model(model_id: &str, _provider: &str) -> ModelType {
    let id_lower = model_id.to_lowercase();

    let video_keywords = [
        "video", "vision", "vl", "qwen-vl", "glm-4v", "gemini-1.5", "gemini-2",
        "gpt-4o", "gpt-4-turbo", "claude-3", "claude-4", "gemini-pro-vision",
        "internvl", "cogvlm", "llava", "yi-vision", "minicpm-v",
        "step-1v", "hunyuan-vision", "doubao-vision", "doubao-pro-vision",
        "omni", "multimodal","veo","ltx",
        "seedance","happyhorse","happyOyster"
    ];

    let image_keywords = [
        "dall-e", "dall", "stable-diffusion", "sd", "midjourney", "flux",
        "imagen", "cogview", "ernie-vilg", "t2i", "text2img",
        "paint", "draw", "image-gen", "image-generation",
        "seedream",
    ];

    for kw in &image_keywords {
        if id_lower.contains(kw) {
            return ModelType::Image;
        }
    }

    for kw in &video_keywords {
        if id_lower.contains(kw) {
            return ModelType::Video;
        }
    }

    ModelType::Text
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamChunk {
    pub delta: String,
    pub done: bool,
}

#[async_trait]
pub trait AIProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn list_models(&self, api_key: &str) -> AppResult<Vec<ModelInfo>>;
    async fn test_connection(&self, api_key: &str, model_id: &str) -> AppResult<bool>;
    async fn chat(&self, api_key: &str, model_id: &str, messages: &[ChatMessage]) -> AppResult<String>;
    async fn chat_stream(
        &self,
        api_key: &str,
        model_id: &str,
        messages: &[ChatMessage],
        sender: flume::Sender<StreamChunk>,
    ) -> AppResult<()>;
}
