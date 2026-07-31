use crate::services::ai_providers::anthropic_provider::AnthropicProvider;
use crate::services::ai_providers::base::AIProvider;
use crate::services::ai_providers::gemini_provider::GeminiProvider;
use crate::services::ai_providers::openai_provider::OpenAIProvider;
use std::sync::Arc;

pub struct ProviderInfo {
    pub name: String,
    pub display_name: String,
    pub base_url: String,
}

pub fn get_providers() -> Vec<ProviderInfo> {
    vec![
        ProviderInfo {
            name: "builtin".to_string(),
            display_name: "内置模型".to_string(),
            base_url: "http://localhost:8765".to_string(),
        },
        ProviderInfo {
            name: "openai".to_string(),
            display_name: "OpenAI".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
        },
        ProviderInfo {
            name: "anthropic".to_string(),
            display_name: "Anthropic".to_string(),
            base_url: "https://api.anthropic.com".to_string(),
        },
        ProviderInfo {
            name: "deepseek".to_string(),
            display_name: "DeepSeek".to_string(),
            base_url: "https://api.deepseek.com/v1".to_string(),
        },
        ProviderInfo {
            name: "zhipu".to_string(),
            display_name: "智谱AI".to_string(),
            base_url: "https://open.bigmodel.cn/api/paas/v1".to_string(),
        },
        ProviderInfo {
            name: "moonshot".to_string(),
            display_name: "Moonshot".to_string(),
            base_url: "https://api.moonshot.cn/v1".to_string(),
        },
        ProviderInfo {
            name: "qwen".to_string(),
            display_name: "通义千问".to_string(),
            base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1".to_string(),
        },
        ProviderInfo {
            name: "volcengine".to_string(),
            display_name: "火山引擎".to_string(),
            base_url: "https://ark.cn-beijing.volces.com/api/v3".to_string(),
        },
        ProviderInfo {
            name: "siliconflow".to_string(),
            display_name: "SiliconFlow".to_string(),
            base_url: "https://api.siliconflow.cn/v1".to_string(),
        },
        ProviderInfo {
            name: "groq".to_string(),
            display_name: "Groq".to_string(),
            base_url: "https://api.groq.com/openai/v1".to_string(),
        },
        ProviderInfo {
            name: "together".to_string(),
            display_name: "Together AI".to_string(),
            base_url: "https://api.together.xyz/v1".to_string(),
        },
        ProviderInfo {
            name: "ollama".to_string(),
            display_name: "Ollama".to_string(),
            base_url: "http://localhost:11434/v1".to_string(),
        },
        ProviderInfo {
            name: "gemini".to_string(),
            display_name: "Google Gemini".to_string(),
            base_url: "https://generativelanguage.googleapis.com".to_string(),
        },
    ]
}

pub fn create_provider(provider_name: &str) -> Arc<dyn AIProvider> {
    match provider_name {
        "builtin" => {
            let info = ProviderInfo {
                name: "builtin".to_string(),
                display_name: "内置模型".to_string(),
                base_url: "http://localhost:8765".to_string(),
            };
            Arc::new(OpenAIProvider::new(&info.name, &info.base_url))
        }
        "anthropic" => Arc::new(AnthropicProvider::new()),
        "gemini" => Arc::new(GeminiProvider::new()),
        _ => {
            let providers = get_providers();
            let default_info = ProviderInfo {
                name: provider_name.to_string(),
                display_name: provider_name.to_string(),
                base_url: "https://api.openai.com/v1".to_string(),
            };
            let info = providers
                .iter()
                .find(|p| p.name == provider_name)
                .unwrap_or(&default_info);
            Arc::new(OpenAIProvider::new(&info.name, &info.base_url))
        }
    }
}

pub fn get_provider_base_url(provider_name: &str) -> String {
    get_providers()
        .iter()
        .find(|p| p.name == provider_name)
        .map(|p| p.base_url.clone())
        .unwrap_or_else(|| "https://api.openai.com/v1".to_string())
}
