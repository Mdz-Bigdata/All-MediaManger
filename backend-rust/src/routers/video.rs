use crate::errors::{AppError, AppResult};
use crate::models::video_record::*;
use crate::services::asr::asr_service::AsrService;
use crate::services::asr::embedding_service::EmbeddingService;
use crate::services::video_parser::douyin_parser::{get_cookies_from_browser, get_douyin_cookies, set_cookies_from_browser, set_douyin_cookies, DouyinParser};
use crate::services::video_parser::url_extractor::{detect_platform, extract_url};
use crate::services::video_parser::ytdlp_parser::YtdlpParser;
use crate::services::video_parser::VideoParser;
use axum::extract::{Path, Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::Json;
use futures::stream::Stream;
use futures::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;

pub fn router() -> axum::Router<SqlitePool> {
    axum::Router::new()
        .route("/parse", axum::routing::post(parse_video))
        .route("/download", axum::routing::post(download_video))
        .route("/formats", axum::routing::post(get_formats))
        .route("/downloads", axum::routing::get(list_downloads))
        .route("/download-file/:filename", axum::routing::get(download_file))
        .route("/delete-file/:filename", axum::routing::delete(delete_download_file))
        .route("/transcribe", axum::routing::post(transcribe))
        .route("/transcribe-stream", axum::routing::post(transcribe_stream))
        .route("/cookies", axum::routing::get(get_cookies))
        .route("/cookies", axum::routing::post(save_cookies))
        .route("/cookies-from-browser", axum::routing::get(get_cookies_from_browser_handler))
        .route("/cookies-from-browser", axum::routing::post(save_cookies_from_browser))
        .route("/asr-models", axum::routing::get(get_asr_models))
        .route("/asr-health", axum::routing::get(get_asr_health))
        .route("/embedding-models", axum::routing::get(get_embedding_models))
        .route("/embed", axum::routing::post(compute_and_store_embedding))
        .route("/semantic-search", axum::routing::post(semantic_search))
        .route("/embedding/:id", axum::routing::delete(delete_embedding))
        .route("/embeddings/by-video/:video_id", axum::routing::delete(delete_embeddings_by_video))
}

fn get_parser_for_url(_url: &str, cookies: &str, cookies_from_browser: &str) -> (Arc<dyn VideoParser>, Arc<dyn VideoParser>) {
    let douyin = Arc::new(DouyinParser::new()) as Arc<dyn VideoParser>;
    let ytdlp = Arc::new(
        YtdlpParser::new()
            .with_cookies(cookies)
            .with_cookies_from_browser(cookies_from_browser)
    ) as Arc<dyn VideoParser>;
    (douyin, ytdlp)
}

async fn parse_video(
    State(pool): State<SqlitePool>,
    Json(req): Json<ParseRequest>,
) -> AppResult<Json<Value>> {
    let url = extract_url(&req.url).unwrap_or(req.url.clone());
    let _platform = detect_platform(&url);

    let cookies = get_douyin_cookies().await;
    let browser = get_cookies_from_browser().await;
    let (douyin, ytdlp) = get_parser_for_url(&url, &cookies, &browser);

    let info = if douyin.can_parse(&url) {
        match douyin.parse(&url).await {
            Ok(info) => info,
            Err(AppError::VideoParse(msg)) if msg.contains("无效的抖音链接") => {
                tracing::warn!("Douyin parser reports invalid link: {}, trying yt-dlp fallback", msg);
                let updated_cookies = get_douyin_cookies().await;
                let fresh_ytdlp = YtdlpParser::new()
                    .with_cookies(&updated_cookies)
                    .with_cookies_from_browser(&browser);
                match fresh_ytdlp.parse(&url).await {
                    Ok(info) => info,
                    Err(_) => return Err(AppError::VideoParse(msg)),
                }
            }
            Err(e) => {
                tracing::warn!("Douyin parser failed: {:?}, falling back to yt-dlp", e);
                let updated_cookies = get_douyin_cookies().await;
                let fresh_ytdlp = YtdlpParser::new()
                    .with_cookies(&updated_cookies)
                    .with_cookies_from_browser(&browser);
                fresh_ytdlp.parse(&url).await?
            }
        }
    } else {
        ytdlp.parse(&url).await?
    };

    let existing: Option<(String, Option<String>)> = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT id, transcription_text FROM video_parse_records WHERE url = ? ORDER BY created_at DESC LIMIT 1",
    )
    .bind(&info.url)
    .fetch_optional(&pool)
    .await
    .ok()
    .flatten();

    let (id, transcription_text) = if let Some((existing_id, existing_text)) = existing {
        (existing_id, existing_text)
    } else {
        let new_id = uuid::Uuid::new_v4().to_string();
        let tags_json = serde_json::to_string(&info.tags).unwrap_or_else(|_| "[]".to_string());

        sqlx::query(
            "INSERT INTO video_parse_records (id, url, platform, title, author, description, video_url, audio_url, cover_url, duration, view_count, like_count, comment_count, share_count, tags, subtitles, danmaku, local_path) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, '')",
        )
        .bind(&new_id)
        .bind(&info.url)
        .bind(&info.platform)
        .bind(&info.title)
        .bind(&info.author)
        .bind(&info.description)
        .bind(&info.video_url)
        .bind(&info.audio_url)
        .bind(&info.cover_url)
        .bind(info.duration)
        .bind(info.view_count)
        .bind(info.like_count)
        .bind(info.comment_count)
        .bind(info.share_count)
        .bind(&tags_json)
        .bind(&info.subtitles.clone().unwrap_or_default())
        .bind(&info.danmaku.clone().unwrap_or_default())
        .execute(&pool)
        .await?;

        (new_id, None)
    };

    Ok(Json(json!({
        "id": id,
        "info": info,
        "transcription_text": transcription_text,
    })))
}

async fn download_video(
    State(_pool): State<SqlitePool>,
    Json(req): Json<DownloadRequest>,
) -> AppResult<Json<Value>> {
    let url = extract_url(&req.url).unwrap_or(req.url.clone());
    let downloads_dir = std::env::var("DOWNLOADS_DIR").unwrap_or_else(|_| "./data/downloads".to_string());
    let output_dir = req.output_dir.unwrap_or_else(|| downloads_dir.clone());

    std::fs::create_dir_all(&output_dir)?;

    let cookies = get_douyin_cookies().await;
    let browser = get_cookies_from_browser().await;
    let (douyin, ytdlp) = get_parser_for_url(&url, &cookies, &browser);

    let result = if douyin.can_parse(&url) {
        match douyin.download(&url, &output_dir, req.format_id.as_deref()).await {
            Ok(path) => path,
            Err(AppError::VideoParse(msg)) if msg.contains("无效的抖音链接") => {
                tracing::warn!("Invalid Douyin link detected, skipping yt-dlp fallback: {}", msg);
                return Err(AppError::VideoParse(msg));
            }
            Err(e) => {
                tracing::warn!("Douyin download failed: {:?}, falling back to yt-dlp", e);
                let updated_cookies = get_douyin_cookies().await;
                let fresh_ytdlp = YtdlpParser::new()
                    .with_cookies(&updated_cookies)
                    .with_cookies_from_browser(&browser);
                fresh_ytdlp.download(&url, &output_dir, req.format_id.as_deref()).await?
            }
        }
    } else {
        ytdlp.download(&url, &output_dir, req.format_id.as_deref()).await?
    };

    Ok(Json(json!({
        "message": "Download completed",
        "path": result,
    })))
}

async fn get_formats(Json(req): Json<ParseRequest>) -> AppResult<Json<Value>> {
    let url = extract_url(&req.url).unwrap_or(req.url.clone());
    let cookies = get_douyin_cookies().await;
    let browser = get_cookies_from_browser().await;
    let ytdlp = YtdlpParser::new().with_cookies(&cookies).with_cookies_from_browser(&browser);
    let formats = ytdlp.get_formats(&url).await?;
    Ok(Json(json!({"formats": formats})))
}

#[derive(Deserialize)]
struct ListDownloadsQuery {
    dir: Option<String>,
}

async fn list_downloads(Query(query): Query<ListDownloadsQuery>) -> AppResult<Json<Value>> {
    let dir = query
        .dir
        .unwrap_or_else(|| std::env::var("DOWNLOADS_DIR").unwrap_or_else(|_| "./data/downloads".to_string()));

    let path = PathBuf::from(&dir);
    if !path.exists() {
        return Ok(Json(json!({"files": []})));
    }

    let mut files = Vec::new();
    let entries = std::fs::read_dir(&path).map_err(|e| AppError::Internal(anyhow::anyhow!("{}", e)))?;

    for entry in entries.flatten() {
        let metadata = entry.metadata().ok();
        files.push(json!({
            "name": entry.file_name().to_string_lossy(),
            "size": metadata.as_ref().map(|m| m.len()).unwrap_or(0),
            "is_dir": metadata.as_ref().map(|m| m.is_dir()).unwrap_or(false),
        }));
    }

    Ok(Json(json!({"files": files})))
}

async fn download_file(
    Path(filename): Path<String>,
) -> AppResult<axum::body::Body> {
    let downloads_dir =
        std::env::var("DOWNLOADS_DIR").unwrap_or_else(|_| "./data/downloads".to_string());
    let file_path = PathBuf::from(&downloads_dir).join(&filename);

    if !file_path.exists() {
        return Err(AppError::NotFound(format!("File not found: {}", filename)));
    }

    let file = tokio::fs::File::open(&file_path).await.map_err(|e| AppError::Internal(anyhow::anyhow!("{}", e)))?;
    let stream = tokio_util::io::ReaderStream::new(file);
    let body = axum::body::Body::from_stream(stream);

    Ok(body)
}

async fn delete_download_file(
    Path(filename): Path<String>,
) -> AppResult<Json<Value>> {
    let downloads_dir =
        std::env::var("DOWNLOADS_DIR").unwrap_or_else(|_| "./data/downloads".to_string());
    let file_path = PathBuf::from(&downloads_dir).join(&filename);

    if !file_path.exists() {
        return Err(AppError::NotFound(format!("File not found: {}", filename)));
    }

    if file_path.is_dir() {
        tokio::fs::remove_dir_all(&file_path)
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("删除文件夹失败: {}", e)))?;
    } else {
        tokio::fs::remove_file(&file_path)
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("删除文件失败: {}", e)))?;
    }

    Ok(Json(json!({"message": "Deleted", "filename": filename})))
}

async fn transcribe(
    State(pool): State<SqlitePool>,
    Json(req): Json<TranscribeRequest>,
) -> AppResult<Json<Value>> {
    let sidecar_url =
        std::env::var("SIDECAR_URL").unwrap_or_else(|_| "http://localhost:8765".to_string());

    if !AsrService::check_sidecar_health(&sidecar_url).await {
        return Err(AppError::Internal(anyhow::anyhow!(
            "Transcription sidecar is not available"
        )));
    }

    let audio_path = match (&req.url, &req.file_path) {
        (Some(url), _) => {
            let downloads_dir = std::env::var("DOWNLOADS_DIR")
                .unwrap_or_else(|_| "./data/downloads".to_string());
            let temp_dir = std::env::var("UPLOADS_DIR")
                .unwrap_or_else(|_| "./data/uploads".to_string());
            std::fs::create_dir_all(&temp_dir)?;

            let cookies = get_douyin_cookies().await;
            let browser = get_cookies_from_browser().await;
            let (douyin, ytdlp) = get_parser_for_url(url, &cookies, &browser);
            let video_path = if douyin.can_parse(url) {
                match douyin.download(url, &downloads_dir, None).await {
                    Ok(p) => p,
                    Err(_) => ytdlp.download(url, &downloads_dir, None).await?,
                }
            } else {
                ytdlp.download(url, &downloads_dir, None).await?
            };

            let audio_output = format!(
                "{}/audio_{}.wav",
                temp_dir,
                chrono::Local::now().format("%Y%m%d_%H%M%S")
            );
            AsrService::extract_audio(&video_path, &audio_output).await?;

            let abs_audio_path = std::path::Path::new(&audio_output)
                .canonicalize()
                .unwrap_or_else(|_| std::path::PathBuf::from(&audio_output));
            tracing::info!("Transcribe: audio_path={}", abs_audio_path.display());
            abs_audio_path.to_string_lossy().to_string()
        }
        (None, Some(path)) => {
            let abs_path = std::path::Path::new(&path)
                .canonicalize()
                .unwrap_or_else(|_| std::path::PathBuf::from(&path));
            abs_path.to_string_lossy().to_string()
        }
        _ => {
            return Err(AppError::BadRequest(
                "Either url or file_path is required".to_string(),
            ))
        }
    };

    let result = AsrService::transcribe_with_sidecar(
        &sidecar_url,
        &audio_path,
        req.model.as_deref(),
    )
    .await?;

    let mut final_text = result.text.clone();
    if !final_text.is_empty() {
        if let Some(refined) = crate::services::asr::text_refine_service::TextRefineService::refine_transcription_with_config(&pool, &final_text).await {
            tracing::info!("LLM text refinement applied: original_len={}, refined_len={}", final_text.len(), refined.len());
            final_text = refined;
        }
    }

    let record_id = req.video_record_id
        .as_deref()
        .or(req.url.as_deref())
        .or(req.file_path.as_deref())
        .unwrap_or("");

    if !final_text.is_empty() {
        let pool_clone = pool.clone();
        let text = final_text.clone();
        let video_id = record_id.to_string();

        let actual_uuid = if video_id.contains('-') && video_id.len() == 36 {
            video_id.clone()
        } else {
            let url_pattern = format!("%{}%", video_id.trim_end_matches('/'));
            sqlx::query_scalar::<_, String>(
                "SELECT id FROM video_parse_records WHERE url LIKE ? ORDER BY created_at DESC LIMIT 1",
            )
            .bind(&url_pattern)
            .fetch_optional(&pool)
            .await
            .ok()
            .flatten()
            .unwrap_or(video_id.clone())
        };

        let update_result = if video_id.contains('-') && video_id.len() == 36 {
            sqlx::query(
                "UPDATE video_parse_records SET transcription_text = ? WHERE id = ?",
            )
            .bind(&text)
            .bind(&video_id)
            .execute(&pool)
            .await
        } else {
            let url_pattern = format!("%{}%", video_id.trim_end_matches('/'));
            let record_uuid = sqlx::query_scalar::<_, String>(
                "SELECT id FROM video_parse_records WHERE url LIKE ? ORDER BY created_at DESC LIMIT 1",
            )
            .bind(&url_pattern)
            .fetch_optional(&pool)
            .await
            .ok()
            .flatten();
            if let Some(uuid) = record_uuid {
                sqlx::query(
                    "UPDATE video_parse_records SET transcription_text = ? WHERE id = ?",
                )
                .bind(&text)
                .bind(&uuid)
                .execute(&pool)
                .await
            } else {
                tracing::warn!("No matching video record found for URL pattern: {}", url_pattern);
                Ok(sqlx::sqlite::SqliteQueryResult::default())
            }
        };
        if let Err(e) = update_result {
            tracing::warn!("Failed to save transcription text for {}: {}", video_id, e);
        }

        let embed_video_id = actual_uuid;
        tokio::spawn(async move {
            if let Ok(embed_configs) = sqlx::query_as::<_, (String, String, String)>(
                "SELECT model_id, provider, api_key FROM ai_model_configs WHERE model_type = 'embedding' AND is_active = 1",
            )
            .fetch_all(&pool_clone)
            .await
            {
                if let Some((model_id, provider, api_key)) = embed_configs.first() {
                    let _ = sqlx::query("DELETE FROM transcription_embeddings WHERE video_record_id = ? AND model_name = ?")
                        .bind(&embed_video_id)
                        .bind(model_id)
                        .execute(&pool_clone)
                        .await;

                    let chunk_size = 512;
                    let chunks = split_text_into_chunks(&text, chunk_size);

                    for (idx, chunk) in chunks.iter().enumerate() {
                        if chunk.trim().is_empty() {
                            continue;
                        }

                        let emb_result = if provider == "builtin" {
                            EmbeddingService::compute_embedding_builtin(model_id, chunk).await
                        } else {
                            let base_url = get_base_url_for_provider(provider);
                            EmbeddingService::compute_embedding(&api_key, &base_url, model_id, chunk).await
                        };

                        match emb_result {
                            Ok(emb_result) => {
                                let id = uuid::Uuid::new_v4().to_string();
                                let embedding_bytes: Vec<u8> = emb_result
                                    .embedding
                                    .iter()
                                    .flat_map(|f| f.to_le_bytes())
                                    .collect();

                                let _ = sqlx::query(
                                    "INSERT INTO transcription_embeddings (id, video_record_id, text_chunk, chunk_index, embedding, model_name, dimension) VALUES (?, ?, ?, ?, ?, ?, ?)",
                                )
                                .bind(&id)
                                .bind(&embed_video_id)
                                .bind(chunk)
                                .bind(idx as i32)
                                .bind(&embedding_bytes)
                                .bind(&emb_result.model)
                                .bind(emb_result.dimension as i32)
                                .execute(&pool_clone)
                                .await;

                                tracing::info!("Auto-embedded chunk {} for video {}", idx, embed_video_id);
                            }
                            Err(e) => {
                                tracing::warn!("Auto-embedding chunk {} failed: {}", idx, e);
                            }
                        }
                    }
                }
            }
        });
    }

    Ok(Json(json!({
        "text": result.text,
        "segments": result.segments,
        "language": result.language,
    })))
}

async fn transcribe_stream(
    State(pool): State<SqlitePool>,
    Json(req): Json<TranscribeRequest>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let sidecar_url =
        std::env::var("SIDECAR_URL").unwrap_or_else(|_| "http://localhost:8765".to_string());

    let (tx, rx) = flume::unbounded::<String>();

    let pool_clone = pool.clone();
    let video_record_id = req.video_record_id
        .clone()
        .or(req.url.clone())
        .or(req.file_path.clone())
        .unwrap_or_default();

    tokio::spawn(async move {
        if !AsrService::check_sidecar_health(&sidecar_url).await {
            let _ = tx.send("data: {\"error\": \"Sidecar not available\"}\n\n".to_string());
            return;
        }

        let audio_path = match (&req.url, &req.file_path) {
            (Some(url), _) => {
                let downloads_dir = std::env::var("DOWNLOADS_DIR")
                    .unwrap_or_else(|_| "./data/downloads".to_string());
                let temp_dir = std::env::var("UPLOADS_DIR")
                    .unwrap_or_else(|_| "./data/uploads".to_string());
                let _ = std::fs::create_dir_all(&temp_dir);

                let cookies = get_douyin_cookies().await;
                let browser = get_cookies_from_browser().await;
                let (douyin, ytdlp) = get_parser_for_url(url, &cookies, &browser);
                let video_path = match douyin.download(url, &downloads_dir, None).await {
                    Ok(p) => p,
                    Err(douyin_err) => {
                        tracing::warn!("Douyin download failed: {}, trying yt-dlp fallback", douyin_err);
                        match ytdlp.download(url, &downloads_dir, None).await {
                            Ok(p) => p,
                            Err(ytdlp_err) => {
                                tracing::error!("Both downloaders failed. Douyin: {}, yt-dlp: {}", douyin_err, ytdlp_err);
                                let _ = tx.send(format!("data: {{\"type\": \"error\", \"message\": \"视频下载失败: {}\"}}\n\n", ytdlp_err));
                                return;
                            }
                        }
                    }
                };

                let audio_output = format!(
                    "{}/audio_{}.wav",
                    temp_dir,
                    chrono::Local::now().format("%Y%m%d_%H%M%S")
                );
                match AsrService::extract_audio(&video_path, &audio_output).await {
                    Ok(_) => {
                        let abs_path = std::path::Path::new(&audio_output)
                            .canonicalize()
                            .unwrap_or_else(|_| std::path::PathBuf::from(&audio_output));
                        tracing::info!("Transcribe-stream: audio_path={}", abs_path.display());
                        abs_path.to_string_lossy().to_string()
                    }
                    Err(e) => {
                        let _ = tx.send(format!("data: {{\"type\": \"error\", \"message\": \"音频提取失败: {}\"}}\n\n", e));
                        return;
                    }
                }
            }
            (None, Some(path)) => {
                let abs_path = std::path::Path::new(&path)
                    .canonicalize()
                    .unwrap_or_else(|_| std::path::PathBuf::from(&path));
                abs_path.to_string_lossy().to_string()
            }
            _ => {
                let _ = tx.send("data: {\"type\": \"error\", \"message\": \"url or file_path required\"}\n\n".to_string());
                return;
            }
        };

        let sidecar_token = std::env::var("SIDECAR_TOKEN").unwrap_or_else(|_| "transcribe-sidecar-token".to_string());
        let client = reqwest::Client::new();
        let url = format!("{}/transcribe-stream", sidecar_url);

        let mut body = serde_json::json!({"audio_path": audio_path});
        if let Some(m) = &req.model {
            body["model"] = serde_json::json!(m);
        }

        let mut full_text = String::new();

        match client
            .post(&url)
            .header("Content-Type", "application/json")
            .header("X-Sidecar-Token", &sidecar_token)
            .json(&body)
            .send()
            .await
        {
            Ok(resp) => {
                let stream = resp.bytes_stream();
                use futures_util::StreamExt;
                tokio::pin!(stream);
                while let Some(chunk) = stream.next().await {
                    if let Ok(bytes) = chunk {
                        let text = String::from_utf8_lossy(&bytes);
                        for line in text.lines() {
                            if line.starts_with("data:") {
                                let payload = if let Some(stripped) = line.strip_prefix("data: ") {
                                    stripped.trim()
                                } else {
                                    line.strip_prefix("data:").unwrap_or(line).trim()
                                };
                                let _ = tx.send(payload.to_string());
                                if let Ok(evt) = serde_json::from_str::<serde_json::Value>(payload) {
                                    let evt_type = evt.get("type").and_then(|v| v.as_str()).unwrap_or("");
                                    if evt_type == "done" {
                                        if let Some(t) = evt.get("text").and_then(|v| v.as_str()) {
                                            full_text = t.to_string();
                                        }
                                    } else if let Some(t) = evt.get("text").and_then(|v| v.as_str()) {
                                        full_text.push_str(t);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Err(e) => {
                let _ = tx.send(format!("data: {{\"type\": \"error\", \"message\": \"转录请求失败: {}\"}}\n\n", e));
            }
        }

        tracing::info!("Stream loop ended, full_text length: {}, video_record_id: {}", full_text.len(), video_record_id);

        if !full_text.trim().is_empty() {
            tracing::info!("Stream transcription completed, full_text length: {}, video_record_id: {}", full_text.len(), video_record_id);

            let mut final_text = full_text.clone();
            if let Some(refined) = crate::services::asr::text_refine_service::TextRefineService::refine_transcription_with_config(&pool_clone, &full_text).await {
                tracing::info!("LLM text refinement applied (stream): original_len={}, refined_len={}", full_text.len(), refined.len());
                final_text = refined;
                let _ = tx.send(format!("data: {{\"type\": \"refined\", \"text\": {}}}", serde_json::to_string(&final_text).unwrap_or_default()));
            }

            let pool = pool_clone;
            let vid = video_record_id;
            let text = final_text;

            let actual_uuid = if vid.contains('-') && vid.len() == 36 {
                vid.clone()
            } else {
                let url_pattern = format!("%{}%", vid.trim_end_matches('/'));
                sqlx::query_scalar::<_, String>(
                    "SELECT id FROM video_parse_records WHERE url LIKE ? ORDER BY created_at DESC LIMIT 1",
                )
                .bind(&url_pattern)
                .fetch_optional(&pool)
                .await
                .ok()
                .flatten()
                .unwrap_or(vid.clone())
            };

            let update_result = if vid.contains('-') && vid.len() == 36 {
                sqlx::query(
                    "UPDATE video_parse_records SET transcription_text = ? WHERE id = ?",
                )
                .bind(&text)
                .bind(&vid)
                .execute(&pool)
                .await
            } else {
                let url_pattern = format!("%{}%", vid.trim_end_matches('/'));
                let record_uuid = sqlx::query_scalar::<_, String>(
                    "SELECT id FROM video_parse_records WHERE url LIKE ? ORDER BY created_at DESC LIMIT 1",
                )
                .bind(&url_pattern)
                .fetch_optional(&pool)
                .await
                .ok()
                .flatten();
                if let Some(uuid) = record_uuid {
                    sqlx::query(
                        "UPDATE video_parse_records SET transcription_text = ? WHERE id = ?",
                    )
                    .bind(&text)
                    .bind(&uuid)
                    .execute(&pool)
                    .await
                } else {
                    tracing::warn!("No matching video record found for URL pattern: {}", url_pattern);
                    Ok(sqlx::sqlite::SqliteQueryResult::default())
                }
            };
            if let Err(e) = update_result {
                tracing::warn!("Failed to save stream transcription text for {}: {}", vid, e);
            }

            let embed_vid = actual_uuid;
            tokio::spawn(async move {
                if let Ok(embed_configs) = sqlx::query_as::<_, (String, String, String)>(
                    "SELECT model_id, provider, api_key FROM ai_model_configs WHERE model_type = 'embedding' AND is_active = 1",
                )
                .fetch_all(&pool)
                .await
                {
                    if let Some((model_id, provider, api_key)) = embed_configs.first() {
                        let _ = sqlx::query("DELETE FROM transcription_embeddings WHERE video_record_id = ? AND model_name = ?")
                            .bind(&embed_vid)
                            .bind(model_id)
                            .execute(&pool)
                            .await;

                        let chunk_size = 512;
                        let chunks = split_text_into_chunks(&text, chunk_size);

                        for (idx, chunk) in chunks.iter().enumerate() {
                            if chunk.trim().is_empty() {
                                continue;
                            }

                            let emb_result = if provider == "builtin" {
                                EmbeddingService::compute_embedding_builtin(model_id, chunk).await
                            } else {
                                let base_url = get_base_url_for_provider(provider);
                                EmbeddingService::compute_embedding(&api_key, &base_url, model_id, chunk).await
                            };

                            match emb_result {
                                Ok(emb_result) => {
                                    let id = uuid::Uuid::new_v4().to_string();
                                    let embedding_bytes: Vec<u8> = emb_result
                                        .embedding
                                        .iter()
                                        .flat_map(|f| f.to_le_bytes())
                                        .collect();

                                    let _ = sqlx::query(
                                        "INSERT INTO transcription_embeddings (id, video_record_id, text_chunk, chunk_index, embedding, model_name, dimension) VALUES (?, ?, ?, ?, ?, ?, ?)",
                                    )
                                    .bind(&id)
                                    .bind(&embed_vid)
                                    .bind(chunk)
                                    .bind(idx as i32)
                                    .bind(&embedding_bytes)
                                    .bind(&emb_result.model)
                                    .bind(emb_result.dimension as i32)
                                    .execute(&pool)
                                    .await;

                                    tracing::info!("Auto-embedded chunk {} for video {} (stream)", idx, embed_vid);
                                }
                                Err(e) => {
                                    tracing::warn!("Auto-embedding chunk {} failed (stream): {}", idx, e);
                                }
                            }
                        }
                    }
                }
            });
        } else {
            tracing::warn!("Stream transcription completed but full_text is empty, video_record_id: {}", video_record_id);
        }
    });

    let stream = rx.into_stream();

    let mapped = stream.map(|data| Ok(Event::default().data(data)));

    Sse::new(mapped).keep_alive(KeepAlive::default())
}

#[derive(Deserialize)]
struct SaveCookiesRequest {
    cookies: String,
}

async fn save_cookies(
    State(pool): State<SqlitePool>,
    Json(req): Json<SaveCookiesRequest>,
) -> AppResult<Json<Value>> {
    set_douyin_cookies(&req.cookies).await;

    sqlx::query(
        "INSERT INTO app_settings (key, value) VALUES ('douyin_cookies', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(&req.cookies)
    .execute(&pool)
    .await?;

    Ok(Json(json!({"message": "Cookies saved successfully"})))
}

async fn get_cookies(
    State(pool): State<SqlitePool>,
) -> AppResult<Json<Value>> {
    let cookies = get_douyin_cookies().await;

    if cookies.is_empty() {
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT value FROM app_settings WHERE key = 'douyin_cookies'",
        )
        .fetch_optional(&pool)
        .await
        .ok()
        .flatten();

        if let Some((stored_cookies,)) = row {
            if !stored_cookies.is_empty() {
                set_douyin_cookies(&stored_cookies).await;
                return Ok(Json(json!({"cookies": stored_cookies})));
            }
        }
    }

    Ok(Json(json!({"cookies": cookies})))
}

#[derive(Deserialize)]
struct SaveCookiesFromBrowserRequest {
    browser: String,
}

async fn save_cookies_from_browser(
    State(pool): State<SqlitePool>,
    Json(req): Json<SaveCookiesFromBrowserRequest>,
) -> AppResult<Json<Value>> {
    set_cookies_from_browser(&req.browser).await;

    sqlx::query(
        "INSERT INTO app_settings (key, value) VALUES ('cookies_from_browser', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(&req.browser)
    .execute(&pool)
    .await?;

    tracing::info!("Cookies from browser set to: {}", req.browser);
    Ok(Json(json!({"message": "Browser cookies source saved successfully", "browser": req.browser})))
}

async fn get_cookies_from_browser_handler(
    State(pool): State<SqlitePool>,
) -> AppResult<Json<Value>> {
    let browser = get_cookies_from_browser().await;

    if browser.is_empty() {
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT value FROM app_settings WHERE key = 'cookies_from_browser'",
        )
        .fetch_optional(&pool)
        .await
        .ok()
        .flatten();

        if let Some((stored_browser,)) = row {
            if !stored_browser.is_empty() {
                set_cookies_from_browser(&stored_browser).await;
                return Ok(Json(json!({"browser": stored_browser})));
            }
        }
    }

    Ok(Json(json!({"browser": browser})))
}

async fn get_asr_models() -> AppResult<Json<Value>> {
    let sidecar_url =
        std::env::var("SIDECAR_URL").unwrap_or_else(|_| "http://localhost:8765".to_string());

    match AsrService::get_sidecar_models(&sidecar_url).await {
        Ok(models_json) => Ok(Json(models_json)),
        Err(_) => Ok(Json(json!({
            "models": AsrService::get_supported_models().iter().map(|m| json!({
                "id": m.model_name.to_lowercase().replace(" ", "_").replace("-", "_"),
                "name": m.model_name,
                "loaded": false,
            })).collect::<Vec<_>>()
        }))),
    }
}

async fn get_asr_health() -> AppResult<Json<Value>> {
    let sidecar_url =
        std::env::var("SIDECAR_URL").unwrap_or_else(|_| "http://localhost:8765".to_string());

    let healthy = AsrService::check_sidecar_health(&sidecar_url).await;

    if healthy {
        let client = reqwest::Client::new();
        let url = format!("{}/health", sidecar_url);
        match client.get(&url).send().await {
            Ok(resp) => {
                if let Ok(json) = resp.json::<Value>().await {
                    Ok(Json(json!({
                        "available": true,
                        "sidecar": json,
                    })))
                } else {
                    Ok(Json(json!({"available": true})))
                }
            }
            Err(_) => Ok(Json(json!({"available": true}))),
        }
    } else {
        Ok(Json(json!({
            "available": false,
            "models": AsrService::get_supported_models().iter().map(|m| json!({
                "id": m.model_name.to_lowercase().replace(" ", "_").replace("-", "_"),
                "name": m.model_name,
                "loaded": false,
            })).collect::<Vec<_>>()
        })))
    }
}

async fn get_embedding_models(State(pool): State<SqlitePool>) -> AppResult<Json<Value>> {
    let configs: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT model_id, provider, api_key FROM ai_model_configs WHERE model_type = 'embedding' AND is_active = 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap_or_default();

    let active_model_id = configs.first().map(|(id, _, _)| id.clone());
    let active_provider = configs.first().map(|(_, p, _)| p.clone());

    let builtin_models = EmbeddingService::get_sidecar_builtin_models().await.unwrap_or_default();
    let embedding_builtins: Vec<&crate::services::asr::embedding_service::BuiltinModelInfo> = builtin_models.iter().filter(|m| m.model_type == "embedding").collect();

    let models_json: Vec<Value> = if !embedding_builtins.is_empty() {
        embedding_builtins.iter().map(|m| {
            let is_active = active_model_id.as_deref() == Some(m.name.as_str());
            json!({
                "id": m.sidecar_id,
                "name": m.name,
                "dimension": m.dimension,
                "active": is_active,
                "loaded": m.loaded,
                "installed": m.installed,
            })
        }).collect()
    } else {
        let models = EmbeddingService::get_supported_models();
        models.iter().map(|m| {
            let is_active = active_model_id.as_deref() == Some(m.model_name.as_str());
            json!({
                "id": m.model_name.to_lowercase().replace(" ", "_").replace("-", "_"),
                "name": m.model_name,
                "dimension": m.dimension,
                "active": is_active,
                "loaded": false,
                "installed": false,
            })
        }).collect()
    };

    Ok(Json(json!({
        "models": models_json,
        "active_model": active_model_id,
        "active_provider": active_provider,
    })))
}

#[derive(Deserialize)]
struct EmbedRequest {
    text: String,
    video_record_id: Option<String>,
    model: Option<String>,
    chunk_size: Option<usize>,
}

async fn compute_and_store_embedding(
    State(pool): State<SqlitePool>,
    Json(req): Json<EmbedRequest>,
) -> AppResult<Json<Value>> {
    let configs: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT model_id, provider, api_key FROM ai_model_configs WHERE model_type = 'embedding' AND is_active = 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap_or_default();

    let (model_id, provider, api_key) = configs
        .first()
        .ok_or_else(|| AppError::BadRequest("No active embedding model configured. Please configure an embedding model in AI Model settings.".to_string()))?;

    let model_name = req.model.unwrap_or_else(|| model_id.clone());

    let chunk_size = req.chunk_size.unwrap_or(512);
    let chunks = split_text_into_chunks(&req.text, chunk_size);

    let video_id = req.video_record_id.as_deref().unwrap_or("");

    if !video_id.is_empty() {
        sqlx::query("DELETE FROM transcription_embeddings WHERE video_record_id = ? AND model_name = ?")
            .bind(video_id)
            .bind(&model_name)
            .execute(&pool)
            .await
            .ok();
    }

    let mut stored_count = 0u32;

    for (idx, chunk) in chunks.iter().enumerate() {
        if chunk.trim().is_empty() {
            continue;
        }

        let result = if provider == "builtin" {
            EmbeddingService::compute_embedding_builtin(&model_name, chunk).await?
        } else {
            let base_url = get_base_url_for_provider(provider);
            EmbeddingService::compute_embedding(&api_key, &base_url, &model_name, chunk).await?
        };

        let id = uuid::Uuid::new_v4().to_string();
        let embedding_bytes: Vec<u8> = result
            .embedding
            .iter()
            .flat_map(|f| f.to_le_bytes())
            .collect();

        sqlx::query(
            "INSERT INTO transcription_embeddings (id, video_record_id, text_chunk, chunk_index, embedding, model_name, dimension) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(video_id)
        .bind(chunk)
        .bind(idx as i32)
        .bind(&embedding_bytes)
        .bind(&result.model)
        .bind(result.dimension as i32)
        .execute(&pool)
        .await?;

        stored_count += 1;
    }

    Ok(Json(json!({
        "message": "Embedding computed and stored successfully",
        "chunks": stored_count,
        "model": model_name,
    })))
}

#[derive(Deserialize)]
struct SemanticSearchRequest {
    query: String,
    model: Option<String>,
    limit: Option<i32>,
}

async fn semantic_search(
    State(pool): State<SqlitePool>,
    Json(req): Json<SemanticSearchRequest>,
) -> AppResult<Json<Value>> {
    let configs: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT model_id, provider, api_key FROM ai_model_configs WHERE model_type = 'embedding' AND is_active = 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap_or_default();

    let (model_id, provider, api_key) = configs
        .first()
        .ok_or_else(|| AppError::BadRequest("No active embedding model configured".to_string()))?;

    let model_name = req.model.unwrap_or_else(|| model_id.clone());
    let limit = req.limit.unwrap_or(10);

    let result = if provider == "builtin" {
        EmbeddingService::compute_embedding_builtin(&model_name, &req.query).await?
    } else {
        let base_url = get_base_url_for_provider(provider);
        EmbeddingService::compute_embedding(&api_key, &base_url, &model_name, &req.query).await?
    };

    let _query_bytes: Vec<u8> = result
        .embedding
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect();

    let rows: Vec<(String, String, String, i32, Vec<u8>, String, i32)> = sqlx::query_as(
        "SELECT id, text_chunk, video_record_id, chunk_index, embedding, model_name, dimension FROM transcription_embeddings WHERE model_name = ? ORDER BY chunk_index",
    )
    .bind(&result.model)
    .fetch_all(&pool)
    .await
    .unwrap_or_default();

    let query_vec = &result.embedding;
    tracing::info!("Semantic search: query_model={}, query_vec_len={}, query_vec_norm={:.4}", result.model, query_vec.len(), query_vec.iter().map(|x| (*x as f64).powi(2)).sum::<f64>().sqrt());

    let mut scored: Vec<Value> = rows
        .iter()
        .map(|(id, text_chunk, video_record_id, chunk_idx, embedding_blob, model, dim)| {
            let stored_vec: Vec<f32> = embedding_blob
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect();

            let stored_norm: f64 = stored_vec.iter().map(|x| (*x as f64).powi(2)).sum::<f64>().sqrt();
            let similarity = cosine_similarity(query_vec, &stored_vec);
            tracing::info!("  candidate: model={}, dim={}, stored_len={}, stored_norm={:.4}, similarity={:.6}", model, dim, stored_vec.len(), stored_norm, similarity);

            json!({
                "id": id,
                "video_record_id": video_record_id,
                "text_chunk": text_chunk,
                "chunk_index": chunk_idx,
                "model_name": model,
                "dimension": dim,
                "similarity": similarity,
            })
        })
        .filter(|v| v["similarity"].as_f64().unwrap_or(0.0) > 0.0)
        .collect();

    scored.sort_by(|a, b| {
        b["similarity"]
            .as_f64()
            .unwrap_or(0.0)
            .partial_cmp(&a["similarity"].as_f64().unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut seen_text = std::collections::HashSet::new();
    scored.retain(|v| {
        let text = v["text_chunk"].as_str().unwrap_or("");
        seen_text.insert(text.to_string())
    });

    scored.truncate(limit as usize);

    Ok(Json(json!({
        "results": scored,
        "query_model": result.model,
        "total_candidates": rows.len(),
    })))
}

pub fn get_base_url_for_provider(provider: &str) -> String {
    match provider.to_lowercase().as_str() {
        "builtin" => std::env::var("SIDECAR_URL").unwrap_or_else(|_| "http://localhost:8765".to_string()),
        "openai" => "https://api.openai.com".to_string(),
        "zhipu" => "https://open.bigmodel.cn/api/paas".to_string(),
        "dashscope" | "aliyun" => "https://dashscope.aliyuncs.com/compatible-mode".to_string(),
        "siliconflow" => "https://api.siliconflow.cn".to_string(),
        "deepseek" => "https://api.deepseek.com".to_string(),
        "ollama" => "http://localhost:11434".to_string(),
        "lmstudio" => "http://localhost:1234".to_string(),
        other if other.starts_with("http") => other.to_string(),
        _ => "https://api.openai.com".to_string(),
    }
}

fn split_text_into_chunks(text: &str, chunk_size: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut chunks = Vec::new();
    let mut start = 0;

    while start < chars.len() {
        let end = std::cmp::min(start + chunk_size, chars.len());
        let chunk: String = chars[start..end].iter().collect();
        chunks.push(chunk);
        start = end;
    }

    if chunks.is_empty() {
        chunks.push(text.to_string());
    }

    chunks
}

fn cosine_similarity(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }

    let dot: f64 = a.iter().zip(b.iter()).map(|(x, y)| (*x as f64) * (*y as f64)).sum();
    let norm_a: f64 = a.iter().map(|x| (*x as f64).powi(2)).sum::<f64>().sqrt();
    let norm_b: f64 = b.iter().map(|x| (*x as f64).powi(2)).sum::<f64>().sqrt();

    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }

    dot / (norm_a * norm_b)
}

async fn delete_embedding(
    State(pool): State<SqlitePool>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let result = sqlx::query("DELETE FROM transcription_embeddings WHERE id = ?")
        .bind(&id)
        .execute(&pool)
        .await
        .map_err(|e| anyhow::anyhow!("Failed to delete embedding: {}", e))?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Embedding record {} not found", id)));
    }

    tracing::info!("Deleted embedding record: {}", id);
    Ok(Json(json!({"success": true, "id": id})))
}

async fn delete_embeddings_by_video(
    State(pool): State<SqlitePool>,
    Path(video_id): Path<String>,
) -> AppResult<Json<Value>> {
    let result = sqlx::query("DELETE FROM transcription_embeddings WHERE video_record_id = ?")
        .bind(&video_id)
        .execute(&pool)
        .await
        .map_err(|e| anyhow::anyhow!("Failed to delete embeddings: {}", e))?;

    tracing::info!("Deleted {} embedding records for video {}", result.rows_affected(), video_id);
    Ok(Json(json!({"success": true, "deleted_count": result.rows_affected(), "video_id": video_id})))
}
