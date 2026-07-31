use crate::errors::{AppError, AppResult};

pub struct TextRefineService;

const REFINE_SYSTEM_PROMPT: &str = r#"你是一位专业的中文文字校对专家。你的任务是修正语音识别（ASR）转录文本中的标点符号错误，并根据语义和上下文添加正确的段落分隔。

规则：
1. 修正标点符号：确保逗号（，）、句号（。）、问号（？）、感叹号（！）、顿号（、）、分号（；）、冒号（：）、引号（""""''）、书名号（《》）、括号（（））等标点使用正确
2. 根据语义分段：当话题转换、场景变化、论述层次变化时，用空行（两个换行符）分隔段落
3. 保持原文内容不变：不要增删任何文字内容，只修正标点和添加段落分隔
4. 保持原文顺序不变
5. 如果原文标点已经正确，不要修改
6. 输出格式：直接输出修正后的文本，不要添加任何前缀、说明或解释"#;

const REFINE_USER_PROMPT_TEMPLATE: &str = r#"请修正以下语音识别转录文本的标点符号，并根据语义添加段落分隔。保持原文内容不变，只修正标点和分段。

转录文本：
{text}"#;

impl TextRefineService {
    pub async fn refine_transcription(
        api_key: &str,
        base_url: &str,
        model_id: &str,
        raw_text: &str,
    ) -> AppResult<String> {
        if raw_text.trim().is_empty() {
            return Ok(raw_text.to_string());
        }

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Failed to build HTTP client: {}", e)))?;

        let url = format!("{}/v1/chat/completions", base_url);

        let user_prompt = REFINE_USER_PROMPT_TEMPLATE.replace("{text}", raw_text);

        let body = serde_json::json!({
            "model": model_id,
            "messages": [
                {"role": "system", "content": REFINE_SYSTEM_PROMPT},
                {"role": "user", "content": user_prompt}
            ],
            "temperature": 0.1,
            "max_tokens": raw_text.len() * 2 + 1000,
        });

        tracing::info!(
            "Sending text refinement request to LLM: model={}, text_len={}",
            model_id,
            raw_text.len()
        );

        let resp = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", api_key))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Text refinement request failed: {}", e)))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let error_body = resp.text().await.unwrap_or_default();
            tracing::warn!("Text refinement API failed ({}): {}", status, error_body);
            return Err(AppError::Internal(anyhow::anyhow!(
                "Text refinement API failed ({}): {}",
                status,
                error_body
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Text refinement response parse failed: {}", e)))?;

        let refined = json
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .unwrap_or(raw_text)
            .to_string();

        tracing::info!(
            "Text refinement completed: raw_len={}, refined_len={}",
            raw_text.len(),
            refined.len()
        );

        Ok(refined)
    }

    pub async fn refine_transcription_with_config(pool: &sqlx::SqlitePool, raw_text: &str) -> Option<String> {
        if raw_text.trim().is_empty() {
            return None;
        }

        let config = sqlx::query_as::<_, (String, String, String)>(
            "SELECT model_id, provider, api_key FROM ai_model_configs WHERE model_type = 'text' AND is_active = 1 LIMIT 1",
        )
        .fetch_optional(pool)
        .await
        .ok()
        .flatten();

        let (model_id, provider, api_key) = match config {
            Some(c) => c,
            None => {
                tracing::info!("No active text model configured, skipping text refinement");
                return None;
            }
        };

        let base_url = crate::routers::video::get_base_url_for_provider(&provider);

        match Self::refine_transcription(&api_key, &base_url, &model_id, raw_text).await {
            Ok(refined) => {
                if refined.trim().is_empty() {
                    tracing::warn!("LLM refinement returned empty text, using original");
                    None
                } else {
                    Some(refined)
                }
            }
            Err(e) => {
                tracing::warn!("LLM text refinement failed: {}, using original text", e);
                None
            }
        }
    }
}
