use crate::errors::{AppError, AppResult};
use crate::models::video_record::VideoInfo;
use crate::services::video_parser::url_extractor::{
    detect_platform, extract_douyin_aweme_id, is_douyin_homepage, resolve_redirect, Platform,
};
use crate::services::video_parser::VideoParser;
use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, COOKIE, REFERER, USER_AGENT};
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::RwLock;

static DESKTOP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
static MOBILE_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";
static CRAWLER_UA: &str = "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html) facebookexternalhit/1.1";
static APP_UA: &str = "com.ss.android.ugc.aweme/110801 (Linux; U; Android 13; zh_CN; Pixel 7; Build/TD1A.220804.031; Cronet/TTNetVersion:b4d74d15 2020-04-23 QuicVersion:0144d358 2020-03-24)";

static COOKIES: std::sync::OnceLock<Arc<RwLock<String>>> = std::sync::OnceLock::new();
static COOKIES_FROM_BROWSER: std::sync::OnceLock<Arc<RwLock<String>>> = std::sync::OnceLock::new();

fn get_cookies_store() -> Arc<RwLock<String>> {
    COOKIES.get_or_init(|| Arc::new(RwLock::new(String::new()))).clone()
}

fn get_browser_cookies_store() -> Arc<RwLock<String>> {
    COOKIES_FROM_BROWSER
        .get_or_init(|| Arc::new(RwLock::new(String::new())))
        .clone()
}

pub async fn set_douyin_cookies(cookies: &str) {
    let store = get_cookies_store();
    *store.write().await = cookies.to_string();
}

pub async fn get_douyin_cookies() -> String {
    let store = get_cookies_store();
    let x = store.read().await.clone();
    x
}

pub async fn set_cookies_from_browser(browser: &str) {
    let store = get_browser_cookies_store();
    *store.write().await = browser.to_string();
}

pub async fn get_cookies_from_browser() -> String {
    let store = get_browser_cookies_store();
    let x = store.read().await.clone();
    x
}

pub struct DouyinParser {
    client: reqwest::Client,
}

impl DouyinParser {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(10))
            .cookie_store(true)
            .build()
            .expect("Failed to build HTTP client");
        Self { client }
    }

    fn build_headers(referer: &str, mobile: bool) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static(if mobile { MOBILE_UA } else { DESKTOP_UA }),
        );
        headers.insert(
            REFERER,
            HeaderValue::from_str(referer)
                .unwrap_or_else(|_| HeaderValue::from_static("https://www.douyin.com/")),
        );
        headers.insert(
            ACCEPT,
            HeaderValue::from_static(
                "text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,*/*;q=0.8",
            ),
        );
        headers.insert(
            ACCEPT_LANGUAGE,
            HeaderValue::from_static("zh-CN,zh;q=0.9,en;q=0.8"),
        );
        headers
    }

    async fn try_local_sidecar_api(&self, link: &str) -> AppResult<VideoInfo> {
        let sidecar_url = std::env::var("SIDECAR_URL")
            .unwrap_or_else(|_| "http://localhost:8765".to_string());
        let sidecar_token = std::env::var("SIDECAR_TOKEN")
            .unwrap_or_else(|_| "transcribe-sidecar-token".to_string());

        let encoded_link: String = link.chars().map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' || c == '~' {
                c.to_string()
            } else {
                let bytes = c.to_string().into_bytes();
                bytes.iter().map(|b| format!("%{:02X}", b)).collect()
            }
        }).collect();
        let api_url = format!(
            "{}/parse?link={}",
            sidecar_url,
            encoded_link
        );

        tracing::info!("Trying Sidecar parse: {}", api_url);

        let client = reqwest::Client::new();
        let resp = client
            .get(&api_url)
            .header("X-Sidecar-Token", &sidecar_token)
            .timeout(std::time::Duration::from_secs(45))
            .send()
            .await
            .map_err(|e| {
                tracing::debug!("Sidecar parse connection failed: {}", e);
                AppError::VideoParse(format!("Sidecar parse failed: {}", e))
            })?;

        let body = resp.text().await.map_err(|e| {
            AppError::VideoParse(format!("Sidecar parse read failed: {}", e))
        })?;

        let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| {
            AppError::VideoParse(format!("Sidecar parse JSON failed: {}", e))
        })?;

        if json["status"].as_str() != Some("success") {
            let error = json["error"].as_str().unwrap_or("Unknown error");
            return Err(AppError::VideoParse(format!(
                "Sidecar parse error: {}",
                error
            )));
        }

        let data = &json["data"];
        let title = data["title"].as_str().unwrap_or("").to_string();
        let video_url = data["download_url"].as_str().unwrap_or("").to_string();
        let cover_url = data["cover"].as_str().unwrap_or("").to_string();
        let author = data["author"].as_str().unwrap_or("未知").to_string();
        let _aweme_id = data["video_id"].as_str().unwrap_or("").to_string();
        let likes = data["likes"].as_u64().unwrap_or(0) as i64;
        let comments = data["comments"].as_u64().unwrap_or(0) as i64;
        let shares = data["shares"].as_u64().unwrap_or(0) as i64;
        let duration = data["duration"].as_u64().unwrap_or(0) as i64;

        if video_url.is_empty() {
            return Err(AppError::VideoParse(
                "Sidecar parse returned empty video URL".to_string(),
            ));
        }

        tracing::info!("Sidecar parse succeeded: {} by {}", title, author);

        Ok(VideoInfo {
            url: link.to_string(),
            platform: "douyin".to_string(),
            title: title.clone(),
            author: author.clone(),
            description: title,
            video_url: video_url.clone(),
            audio_url: String::new(),
            cover_url,
            duration: if duration > 0 { Some(duration as f64 / 1000.0) } else { None },
            view_count: None,
            like_count: Some(likes),
            comment_count: Some(comments),
            share_count: Some(shares),
            tags: vec![],
            subtitles: None,
            danmaku: None,
        })
    }

    async fn get_cookies_from_homepage(&self) -> AppResult<String> {
        tracing::info!("Attempting to fetch cookies from Douyin homepage...");

        let resp = self
            .client
            .get("https://www.douyin.com/")
            .headers(Self::build_headers("https://www.douyin.com/", false))
            .send()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("Homepage request failed: {}", e))
            })?;

        let status = resp.status();
        tracing::info!("Homepage response status: {}", status);

        let mut cookies: Vec<String> = resp
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .filter_map(|v| v.split(';').next())
            .map(|s| s.trim().to_string())
            .collect();

        if cookies.is_empty() {
            tracing::warn!("No cookies received from Douyin homepage, trying mobile page...");
            let mobile_resp = self
                .client
                .get("https://www.douyin.com/")
                .headers(Self::build_headers("https://www.douyin.com/", true))
                .send()
                .await;

            if let Ok(m_resp) = mobile_resp {
                cookies = m_resp
                    .headers()
                    .get_all("set-cookie")
                    .iter()
                    .filter_map(|v| v.to_str().ok())
                    .filter_map(|v| v.split(';').next())
                    .map(|s| s.trim().to_string())
                    .collect();
            }
        }

        let cookie_str = cookies.join("; ");
        if cookie_str.is_empty() {
            tracing::warn!("Failed to obtain any cookies from Douyin homepage");
        } else {
            tracing::info!(
                "Obtained {} cookie entries from homepage (length: {})",
                cookies.len(),
                cookie_str.len()
            );
        }

        Ok(cookie_str)
    }

    async fn extract_browser_cookies(&self) -> AppResult<String> {
        let browser = get_cookies_from_browser().await;
        if browser.is_empty() {
            return Ok(String::new());
        }

        tracing::info!("Extracting cookies from browser: {} via yt-dlp...", browser);

        let tmp_dir = std::env::temp_dir();
        let cookie_file = tmp_dir.join(format!("douyin_{}_cookies.txt", browser));
        let cookie_path = cookie_file.to_string_lossy().to_string();

        let _ = std::fs::remove_file(&cookie_file);

        let output = tokio::process::Command::new("yt-dlp")
            .args([
                "--cookies-from-browser", &browser,
                "--cookies", &cookie_path,
                "--skip-download",
                "https://www.douyin.com/",
            ])
            .output()
            .await;

        if let Err(e) = output {
            tracing::warn!("yt-dlp cookie extraction command failed: {}", e);
            return Ok(String::new());
        }

        if !cookie_file.exists() {
            tracing::warn!("yt-dlp did not create cookie file for {}", browser);
            return Ok(String::new());
        }

        let cookie_text = match std::fs::read_to_string(&cookie_file) {
            Ok(text) => text,
            Err(e) => {
                tracing::warn!("Failed to read cookie file: {}", e);
                let _ = std::fs::remove_file(&cookie_file);
                return Ok(String::new());
            }
        };

        let _ = std::fs::remove_file(&cookie_file);

        let cookies: Vec<String> = cookie_text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|line| {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() >= 7 {
                    let domain = parts[0].trim();
                    if domain.contains("douyin") {
                        Some(format!("{}={}", parts[5].trim(), parts[6].trim()))
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .collect();

        if cookies.is_empty() {
            tracing::warn!("yt-dlp extracted 0 cookies from {}", browser);
            Ok(String::new())
        } else {
            let cookie_str = cookies.join("; ");
            tracing::info!("yt-dlp extracted {} cookies from {}", cookies.len(), browser);
            Ok(cookie_str)
        }
    }

    async fn ensure_cookies(&self) -> AppResult<String> {
        let stored = get_douyin_cookies().await;
        if !stored.is_empty() {
            tracing::debug!("Using user-configured cookies (length: {})", stored.len());
            return Ok(stored);
        }

        let browser_cookies = self.extract_browser_cookies().await?;
        if !browser_cookies.is_empty() {
            tracing::info!("Using browser-extracted cookies (length: {})", browser_cookies.len());
            set_douyin_cookies(&browser_cookies).await;
            return Ok(browser_cookies);
        }

        tracing::info!("No user/browser cookies, attempting auto-fetch from homepage...");
        let fresh = self.get_cookies_from_homepage().await?;
        if !fresh.is_empty() {
            set_douyin_cookies(&fresh).await;
        }
        Ok(fresh)
    }

    async fn try_ssr_page(&self, url: &str, cookies: &str) -> AppResult<VideoInfo> {
        tracing::info!("Trying SSR page strategy for: {}", url);

        let mut headers = Self::build_headers("https://www.douyin.com/", false);
        if !cookies.is_empty() {
            headers.insert(
                COOKIE,
                HeaderValue::from_str(cookies)
                    .unwrap_or_else(|_| HeaderValue::from_static("")),
            );
        }

        let resp = self
            .client
            .get(url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("SSR page request failed: {}", e))
            })?;

        let status = resp.status();
        let final_url = resp.url().to_string();
        let html = resp
            .text()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("SSR page read failed: {}", e))
            })?;

        tracing::info!(
            "SSR page response: status={}, final_url={}, html_length={}",
            status,
            final_url,
            html.len()
        );

        if html.len() < 500 {
            tracing::warn!(
                "SSR page returned very short content ({} bytes), likely blocked",
                html.len()
            );
        }

        match self.extract_from_html(&html) {
            Ok(info) => return Ok(info),
            Err(e) => {
                tracing::warn!("SSR page HTML extraction failed: {:?}", e);

                if let Some(aweme_id) = extract_douyin_aweme_id(&final_url) {
                    tracing::info!("Extracted aweme_id from SSR redirect URL: {}, trying API strategies...", aweme_id);

                    if let Ok(info) = self.try_detail_api(&aweme_id, cookies).await {
                        return Ok(info);
                    }
                    if let Ok(info) = self.try_mobile_api(&aweme_id).await {
                        return Ok(info);
                    }
                }
            }
        }

        Err(AppError::VideoParse(
            "Cannot find video data in page".to_string(),
        ))
    }

    async fn try_share_page(&self, original_url: &str, cookies: &str) -> AppResult<VideoInfo> {
        tracing::info!("Trying Share page strategy with original URL: {}", original_url);

        let mut headers = Self::build_headers("https://www.douyin.com/", true);
        if !cookies.is_empty() {
            headers.insert(
                COOKIE,
                HeaderValue::from_str(cookies)
                    .unwrap_or_else(|_| HeaderValue::from_static("")),
            );
        }

        let resp = self
            .client
            .get(original_url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("Share page request failed: {}", e))
            })?;

        let final_url = resp.url().to_string();
        let html = resp
            .text()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("Share page read failed: {}", e))
            })?;

        tracing::info!(
            "Share page response: final_url={}, html_length={}",
            final_url,
            html.len()
        );

        if let Ok(info) = self.extract_from_html(&html) {
            return Ok(info);
        }

        if let Some(aweme_id) = extract_douyin_aweme_id(&final_url) {
            tracing::info!("Extracted aweme_id from share page redirect URL: {}", aweme_id);
            return self.fetch_by_aweme_id(&aweme_id).await;
        }

        let re = Regex::new(r#"aweme_id["\s:]+["']?(\d{15,25})["']?"#).unwrap();
        if let Some(caps) = re.captures(&html) {
            if let Some(m) = caps.get(1) {
                tracing::info!("Extracted aweme_id from share page HTML: {}", m.as_str());
                return self.fetch_by_aweme_id(m.as_str()).await;
            }
        }

        Err(AppError::VideoParse(
            "Cannot extract video from share page".to_string(),
        ))
    }

    fn extract_from_html(&self, html: &str) -> AppResult<VideoInfo> {
        let patterns = [
            r#"<script\s+id="RENDER_DATA"\s+type="application/json">(.+?)</script>"#,
            r#"<script\s+id="RENDER_DATA"\s+type="application/json"\s*>(.+?)</script>"#,
            r#"window\._ROUTER_DATA\s*=\s*(\{.+?\})\s*;?\s*</script>"#,
            r#"window\.__INITIAL_STATE__\s*=\s*(\{.+?\})\s*;?\s*</script>"#,
            r#"self\.__pace_f\.push\(\[1,".*?data":(\{.+?\})\]"#,
        ];

        for (i, pattern) in patterns.iter().enumerate() {
            if let Ok(re) = Regex::new(pattern) {
                if let Some(caps) = re.captures(html) {
                    if let Some(json_match) = caps.get(1) {
                        let raw = json_match.as_str();
                        tracing::info!(
                            "Pattern {} matched, raw JSON length: {}",
                            i,
                            raw.len()
                        );
                        let decoded = urldecode(raw);

                        match serde_json::from_str::<Value>(&decoded) {
                            Ok(json) => {
                                tracing::info!("Pattern {} JSON parsed successfully", i);
                                if let Ok(info) = self.extract_video_from_json(&json) {
                                    return Ok(info);
                                } else {
                                    tracing::warn!(
                                        "Pattern {} JSON parsed but video extraction failed",
                                        i
                                    );
                                }
                            }
                            Err(e) => {
                                tracing::warn!("Pattern {} JSON parse failed: {}", i, e);
                            }
                        }
                    }
                } else {
                    tracing::debug!("Pattern {} did not match", i);
                }
            }
        }

        let re = Regex::new(r#"aweme_id["\s:]+["']?(\d{15,25})["']?"#)
            .map_err(|e| AppError::VideoParse(format!("Regex error: {}", e)))?;
        if let Some(caps) = re.captures(html) {
            if let Some(m) = caps.get(1) {
                let aweme_id = m.as_str();
                tracing::info!("Extracted aweme_id from HTML: {}", aweme_id);
                return Err(AppError::VideoParse(format!(
                    "Found aweme_id {} but could not extract video data, need valid cookies",
                    aweme_id
                )));
            }
        }

        tracing::warn!(
            "No video data patterns found in HTML (length: {})",
            html.len()
        );
        Err(AppError::VideoParse(
            "Cannot find video data in page".to_string(),
        ))
    }

    fn extract_video_from_json(&self, json: &Value) -> AppResult<VideoInfo> {
        let aweme = self.find_aweme_in_json(json)?;
        self.parse_aweme_value(&aweme)
    }

    fn find_aweme_in_json(&self, json: &Value) -> AppResult<Value> {
        let pointers = [
            "/app/videoDetail/data",
            "/app/videoDetail",
            "/videoDetail/data",
            "/videoDetail",
            "/aweme/detail",
            "/awemeDetail",
            "/aweme_detail",
        ];

        for ptr in &pointers {
            if let Some(v) = json.pointer(ptr) {
                if v.is_object() && (v.get("aweme_id").is_some() || v.get("video").is_some()) {
                    tracing::info!("Found aweme data at JSON pointer: {}", ptr);
                    return Ok(v.clone());
                }
            }
        }

        if let Some(obj) = json.as_object() {
            for (_key, val) in obj {
                if val.is_object() {
                    if val.get("aweme_id").is_some() && val.get("video").is_some() {
                        tracing::info!("Found aweme data at key: {}", _key);
                        return Ok(val.clone());
                    }
                    if let Ok(found) = self.find_aweme_in_json(val) {
                        return Ok(found);
                    }
                }
                if val.is_array() {
                    if let Some(arr) = val.as_array() {
                        for item in arr {
                            if item.is_object() {
                                if item.get("aweme_id").is_some()
                                    && item.get("video").is_some()
                                {
                                    return Ok(item.clone());
                                }
                                if let Ok(found) = self.find_aweme_in_json(item) {
                                    return Ok(found);
                                }
                            }
                        }
                    }
                }
            }
        }

        Err(AppError::VideoParse(
            "Cannot find aweme detail in JSON data".to_string(),
        ))
    }

    async fn try_detail_api(&self, aweme_id: &str, cookies: &str) -> AppResult<VideoInfo> {
        tracing::info!("Trying Detail API for aweme_id: {}", aweme_id);

        let api_url = format!(
            "https://www.douyin.com/aweme/v1/web/aweme/detail/?aweme_id={}&aid=6383&cookie_enabled=true&platform=PC&downlink=10",
            aweme_id
        );

        let mut headers = Self::build_headers("https://www.douyin.com/", false);
        if !cookies.is_empty() {
            headers.insert(
                COOKIE,
                HeaderValue::from_str(cookies)
                    .unwrap_or_else(|_| HeaderValue::from_static("")),
            );
        }

        let resp = self
            .client
            .get(&api_url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("Detail API request failed: {}", e))
            })?;

        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("Detail API read failed: {}", e))
            })?;

        tracing::info!(
            "Detail API response: status={}, body_length={}",
            status,
            text.len()
        );

        if text.is_empty() {
            return Err(AppError::VideoParse(
                "Detail API returned empty response".to_string(),
            ));
        }

        if text.starts_with('<') {
            tracing::warn!(
                "Detail API returned HTML instead of JSON (first 200 chars): {}",
                &text[..text.len().min(200)]
            );
            return Err(AppError::VideoParse(format!(
                "Detail API returned non-JSON (status {}), cookies may be invalid",
                status
            )));
        }

        let json: Value = serde_json::from_str(&text).map_err(|e| {
            AppError::VideoParse(format!("Detail API parse failed: {}", e))
        })?;

        if let Some(status_code) = json.get("status_code").and_then(|v| v.as_i64()) {
            if status_code != 0 {
                let msg = json
                    .get("status_msg")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown error");
                tracing::warn!("Detail API error: status_code={}, msg={}", status_code, msg);
                return Err(AppError::VideoParse(format!(
                    "Detail API returned error: {} - {}",
                    status_code, msg
                )));
            }
        }

        let aweme = json
            .get("aweme_detail")
            .or_else(|| json.get("data"))
            .ok_or_else(|| {
                AppError::VideoParse("No aweme_detail in API response".to_string())
            })?;

        self.parse_aweme_value(aweme)
    }

    async fn try_mobile_api(&self, aweme_id: &str) -> AppResult<VideoInfo> {
        tracing::info!("Trying Mobile API for aweme_id: {}", aweme_id);

        let api_url = format!(
            "https://api.douyin.com/aweme/v1/aweme/detail/?aweme_id={}&aid=1128",
            aweme_id
        );

        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(APP_UA));
        headers.insert(
            REFERER,
            HeaderValue::from_static("https://www.douyin.com/"),
        );

        let resp = self
            .client
            .get(&api_url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("Mobile API request failed: {}", e))
            })?;

        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("Mobile API read failed: {}", e))
            })?;

        tracing::info!(
            "Mobile API response: status={}, body_length={}",
            status,
            text.len()
        );

        if text.is_empty() || text.starts_with('<') {
            return Err(AppError::VideoParse(
                "Mobile API returned non-JSON".to_string(),
            ));
        }

        let json: Value = serde_json::from_str(&text).map_err(|e| {
            AppError::VideoParse(format!("Mobile API JSON parse failed: {}", e))
        })?;

        if let Some(status_code) = json.get("status_code").and_then(|v| v.as_i64()) {
            if status_code != 0 {
                tracing::warn!("Mobile API error: status_code={}", status_code);
                return Err(AppError::VideoParse(format!(
                    "Mobile API returned error code: {}",
                    status_code
                )));
            }
        }

        let aweme = json
            .get("aweme_detail")
            .ok_or_else(|| {
                AppError::VideoParse(
                    "No aweme_detail in mobile API response".to_string(),
                )
            })?;

        self.parse_aweme_value(aweme)
    }

    async fn try_iteminfo_api(&self, aweme_id: &str) -> AppResult<VideoInfo> {
        tracing::info!("Trying ItemInfo API (iesdouyin, no cookies) for aweme_id: {}", aweme_id);

        let api_url = format!(
            "https://www.iesdouyin.com/web/api/v2/aweme/iteminfo/?item_ids={}",
            aweme_id
        );

        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(MOBILE_UA));
        headers.insert(
            REFERER,
            HeaderValue::from_static("https://www.douyin.com/"),
        );

        let resp = self
            .client
            .get(&api_url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("ItemInfo API request failed: {}", e))
            })?;

        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("ItemInfo API read failed: {}", e))
            })?;

        tracing::info!(
            "ItemInfo API response: status={}, body_length={}",
            status,
            text.len()
        );

        if text.is_empty() || text.starts_with('<') {
            return Err(AppError::VideoParse(
                "ItemInfo API returned non-JSON".to_string(),
            ));
        }

        let json: Value = serde_json::from_str(&text).map_err(|e| {
            AppError::VideoParse(format!("ItemInfo API JSON parse failed: {}", e))
        })?;

        let items = json
            .get("item_list")
            .and_then(|v| v.as_array());

        match items {
            Some(arr) if !arr.is_empty() => {
                let aweme = &arr[0];
                tracing::info!("ItemInfo API succeeded for {}", aweme_id);
                self.parse_aweme_value(aweme)
            }
            _ => {
                if let Some(status_code) = json.get("status_code").and_then(|v| v.as_i64()) {
                    tracing::warn!("ItemInfo API error: status_code={}", status_code);
                }
                Err(AppError::VideoParse(
                    "No item_list in ItemInfo API response".to_string(),
                ))
            }
        }
    }

    async fn try_iesdouyin_share_page(&self, aweme_id: &str) -> AppResult<VideoInfo> {
        tracing::info!("Trying iesdouyin share page (crawler UA, no cookies) for aweme_id: {}", aweme_id);

        let share_url = format!("https://www.iesdouyin.com/share/video/{}/", aweme_id);

        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(CRAWLER_UA));
        headers.insert(
            ACCEPT,
            HeaderValue::from_static(
                "text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,*/*;q=0.8",
            ),
        );
        headers.insert(
            ACCEPT_LANGUAGE,
            HeaderValue::from_static("zh-CN,zh;q=0.9,en;q=0.8"),
        );

        let resp = self
            .client
            .get(&share_url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("iesdouyin share page request failed: {}", e))
            })?;

        let html = resp
            .text()
            .await
            .map_err(|e| {
                AppError::VideoParse(format!("iesdouyin share page read failed: {}", e))
            })?;

        tracing::info!(
            "iesdouyin share page response: html_length={}",
            html.len()
        );

        if html.len() < 500 {
            tracing::warn!(
                "iesdouyin share page returned very short content ({} bytes)",
                html.len()
            );
        }

        match self.extract_from_html(&html) {
            Ok(info) => {
                tracing::info!("iesdouyin share page succeeded for {}", aweme_id);
                Ok(info)
            }
            Err(e) => {
                tracing::warn!("iesdouyin share page extraction failed: {:?}", e);
                Err(e)
            }
        }
    }

    async fn fetch_by_aweme_id(&self, aweme_id: &str) -> AppResult<VideoInfo> {
        tracing::info!("Fetching aweme_id: {} (trying no-cookie strategies first)", aweme_id);

        match self.try_iteminfo_api(aweme_id).await {
            Ok(info) => {
                tracing::info!("ItemInfo API (no cookies) strategy succeeded for {}", aweme_id);
                return Ok(info);
            }
            Err(e) => tracing::warn!("ItemInfo API strategy failed for {}: {:?}", aweme_id, e),
        }

        match self.try_iesdouyin_share_page(aweme_id).await {
            Ok(info) => {
                tracing::info!("iesdouyin share page (no cookies) strategy succeeded for {}", aweme_id);
                return Ok(info);
            }
            Err(e) => tracing::warn!("iesdouyin share page strategy failed for {}: {:?}", aweme_id, e),
        }

        match self.try_mobile_api(aweme_id).await {
            Ok(info) => {
                tracing::info!("Mobile API (no cookies) strategy succeeded for {}", aweme_id);
                return Ok(info);
            }
            Err(e) => tracing::warn!("Mobile API strategy failed for {}: {:?}", aweme_id, e),
        }

        let cookies = self.ensure_cookies().await?;
        tracing::info!(
            "No-cookie strategies all failed, trying cookie-required strategies with cookies length: {}",
            cookies.len()
        );

        match self.try_detail_api(aweme_id, &cookies).await {
            Ok(info) => {
                tracing::info!("Detail API strategy succeeded for {}", aweme_id);
                return Ok(info);
            }
            Err(e) => tracing::warn!("Detail API strategy failed for {}: {:?}", aweme_id, e),
        }

        let video_url = format!("https://www.douyin.com/video/{}", aweme_id);
        match self.try_ssr_page(&video_url, &cookies).await {
            Ok(info) => {
                tracing::info!("SSR page strategy succeeded for {}", aweme_id);
                return Ok(info);
            }
            Err(e) => tracing::warn!("SSR page strategy failed for {}: {:?}", aweme_id, e),
        }

        Err(AppError::VideoParse(format!(
            "All strategies failed for aweme_id: {}. Tried: ItemInfo API, iesdouyin share page, Mobile API, Detail API, SSR page. Please configure valid cookies or enable 'cookies from browser' in settings.",
            aweme_id
        )))
    }

    fn parse_aweme_value(&self, aweme: &Value) -> AppResult<VideoInfo> {
        let video_url = self.extract_video_url(aweme)?;
        let cover_url = aweme
            .pointer("/video/cover/url_list/0")
            .or_else(|| aweme.pointer("/video/origin_cover/url_list/0"))
            .or_else(|| aweme.pointer("/video/cover"))
            .and_then(|v| {
                if v.is_string() {
                    v.as_str().map(|s| s.to_string())
                } else {
                    v.pointer("/url_list/0")
                        .and_then(|u| u.as_str())
                        .map(|s| s.to_string())
                }
            })
            .unwrap_or_default();

        let duration = aweme
            .get("video")
            .and_then(|v| v.get("duration"))
            .and_then(|v| v.as_f64())
            .map(|d| d / 1000.0);

        let stats = aweme.get("statistics").cloned().unwrap_or(Value::Null);

        let tags: Vec<String> = aweme
            .get("text_extra")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        item.get("hashtag_name")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .or_else(|| {
                                item.get("has_name")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string())
                            })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let desc = aweme
            .get("desc")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let author_nickname = aweme
            .get("author")
            .and_then(|v| v.get("nickname"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let audio_url = aweme
            .get("music")
            .and_then(|m| m.pointer("/play_url/url_list/0"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let subtitles = self.extract_subtitles(aweme);

        let danmaku = aweme
            .get("danmaku")
            .and_then(|v| {
                if v.is_string() {
                    v.as_str().map(|s| s.to_string())
                } else if v.is_array() {
                    let items: Vec<String> = v
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(|item| item.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
                        .collect();
                    if items.is_empty() { None } else { Some(items.join("\n")) }
                } else {
                    None
                }
            });

        Ok(VideoInfo {
            url: String::new(),
            platform: "douyin".to_string(),
            title: desc.clone(),
            author: author_nickname,
            description: desc,
            video_url,
            audio_url,
            cover_url,
            duration,
            view_count: stats.get("play_count").and_then(|v| v.as_i64()),
            like_count: stats.get("digg_count").and_then(|v| v.as_i64()),
            comment_count: stats.get("comment_count").and_then(|v| v.as_i64()),
            share_count: stats.get("share_count").and_then(|v| v.as_i64()),
            tags,
            subtitles,
            danmaku,
        })
    }

    fn extract_subtitles(&self, aweme: &Value) -> Option<String> {
        if let Some(subtitle_list) = aweme.pointer("/video/subtitle/url_list") {
            if let Some(urls) = subtitle_list.as_array() {
                let urls_text: Vec<String> = urls
                    .iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect();
                if !urls_text.is_empty() {
                    return Some(urls_text.join("\n"));
                }
            }
        }

        if let Some(caption) = aweme.get("caption") {
            if let Some(text) = caption.as_str() {
                if !text.is_empty() {
                    return Some(text.to_string());
                }
            }
            if let Some(text) = caption.get("text").and_then(|v| v.as_str()) {
                if !text.is_empty() {
                    return Some(text.to_string());
                }
            }
        }

        if let Some(subs) = aweme.get("subtitle_infos").and_then(|v| v.as_array()) {
            let texts: Vec<String> = subs
                .iter()
                .filter_map(|item| {
                    item.get("text")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .or_else(|| {
                            item.get("url")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string())
                        })
                })
                .collect();
            if !texts.is_empty() {
                return Some(texts.join("\n"));
            }
        }

        if let Some(text_extra) = aweme.get("text_extra").and_then(|v| v.as_array()) {
            let texts: Vec<String> = text_extra
                .iter()
                .filter_map(|item| {
                    item.get("hashtag_name")
                        .or_else(|| item.get("has_name"))
                        .and_then(|v| v.as_str())
                        .map(|s| format!("#{}", s))
                })
                .collect();
            if !texts.is_empty() {
                return Some(texts.join(" "));
            }
        }

        None
    }

    fn extract_video_url(&self, aweme: &Value) -> AppResult<String> {
        let video = aweme
            .get("video")
            .ok_or_else(|| AppError::VideoParse("No video field in aweme".to_string()))?;

        if let Some(url) = video
            .pointer("/play_addr/url_list/0")
            .and_then(|v| v.as_str())
        {
            return Ok(self.fix_video_url(url));
        }

        if let Some(url) = video
            .pointer("/play_addr_265/url_list/0")
            .and_then(|v| v.as_str())
        {
            return Ok(self.fix_video_url(url));
        }

        if let Some(url) = video
            .pointer("/play_addr_h264/url_list/0")
            .and_then(|v| v.as_str())
        {
            return Ok(self.fix_video_url(url));
        }

        if let Some(bitrate) = video.get("bit_rate").and_then(|v| v.as_array()) {
            let mut best: Option<(i64, String)> = None;
            for item in bitrate {
                if let Some(url) = item
                    .pointer("/play_addr/url_list/0")
                    .and_then(|v| v.as_str())
                {
                    let quality = item
                        .get("gear_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let priority = match quality {
                        "normal_1080_0" => 50,
                        "normal_720_0" => 40,
                        "normal_540_0" => 30,
                        "lower_540_0" => 20,
                        _ => 10,
                    };
                    match &best {
                        Some((curr_p, _)) if priority <= *curr_p => {}
                        _ => best = Some((priority, self.fix_video_url(url))),
                    }
                }
            }
            if let Some((_, url)) = best {
                return Ok(url);
            }
        }

        if let Some(url) = video.get("play_addr").and_then(|v| v.as_str()) {
            return Ok(self.fix_video_url(url));
        }

        Err(AppError::VideoParse(
            "Cannot extract video URL from aweme data".to_string(),
        ))
    }

    fn fix_video_url(&self, url: &str) -> String {
        let mut fixed = url.to_string();
        if fixed.contains("douyin.com") && !fixed.contains("https://") {
            fixed = format!("https://{}", fixed);
        }
        if fixed.starts_with("http://") {
            fixed = fixed.replace("http://", "https://");
        }
        if fixed.contains("playwm") {
            fixed = fixed.replace("playwm", "play");
        }
        fixed
    }
}

fn urldecode(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            let hex: String = chars.by_ref().take(2).collect();
            if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                result.push(byte as char);
            } else {
                result.push('%');
                result.push_str(&hex);
            }
        } else if c == '+' {
            result.push(' ');
        } else {
            result.push(c);
        }
    }
    result
}

#[async_trait]
impl VideoParser for DouyinParser {
    fn name(&self) -> &str {
        "douyin"
    }

    async fn parse(&self, url: &str) -> AppResult<VideoInfo> {
        tracing::info!("DouyinParser starting parse for: {}", url);

        tracing::info!("Trying Sidecar API as first strategy...");
        match self.try_local_sidecar_api(url).await {
            Ok(mut info) => {
                info.url = url.to_string();
                tracing::info!("Sidecar API strategy succeeded");
                return Ok(info);
            }
            Err(e) => {
                tracing::warn!("Sidecar API strategy failed: {:?}", e);
            }
        }

        let is_short_url = url.contains("v.douyin.com");

        let resolved_url = if is_short_url {
            tracing::info!("Detected short URL, resolving redirect...");
            let resolved = resolve_redirect(url).await;
            tracing::info!("Resolved to: {}", resolved);

            if is_douyin_homepage(&resolved) {
                tracing::warn!(
                    "Short URL resolved to Douyin homepage, link is invalid or expired: {} -> {}",
                    url,
                    resolved
                );
                return Err(AppError::VideoParse(
                    "无效的抖音链接：该短链接已过期或不是视频链接，请检查后重试。请确保输入的是完整的视频分享链接（如 https://v.douyin.com/xxxxxxx 格式）".to_string(),
                ));
            }

            resolved
        } else {
            url.to_string()
        };

        if is_short_url {
            tracing::info!("Trying iesdouyin share page with crawler UA (no cookies)...");
            if let Some(aweme_id) = extract_douyin_aweme_id(&resolved_url) {
                match self.try_iesdouyin_share_page(&aweme_id).await {
                    Ok(mut info) => {
                        info.url = url.to_string();
                        tracing::info!("iesdouyin share page strategy succeeded with short URL");
                        return Ok(info);
                    }
                    Err(e) => {
                        tracing::warn!("iesdouyin share page with short URL failed: {:?}", e);
                    }
                }
            }

            let cookies = self.ensure_cookies().await?;
            tracing::info!("Trying share page with original short URL (with cookies)...");
            match self.try_share_page(url, &cookies).await {
                Ok(mut info) => {
                    info.url = url.to_string();
                    tracing::info!("Share page strategy succeeded with original URL");
                    return Ok(info);
                }
                Err(e) => {
                    tracing::warn!("Share page with original URL failed: {:?}", e);
                }
            }
        }

        if let Some(aweme_id) = extract_douyin_aweme_id(&resolved_url) {
            tracing::info!("Extracted aweme_id: {}", aweme_id);
            match self.fetch_by_aweme_id(&aweme_id).await {
                Ok(mut info) => {
                    info.url = url.to_string();
                    return Ok(info);
                }
                Err(e) => {
                    tracing::warn!("Aweme ID strategy failed: {:?}", e);
                }
            }
        } else {
            tracing::warn!("Could not extract aweme_id from URL: {}", resolved_url);
        }

        {
            let cookies = self.ensure_cookies().await?;
            match self.try_ssr_page(&resolved_url, &cookies).await {
                Ok(mut info) => {
                    info.url = url.to_string();
                    return Ok(info);
                }
                Err(e) => {
                    tracing::warn!("SSR page strategy failed: {:?}", e);
                }
            }
        }

        Err(AppError::VideoParse(format!(
            "All Douyin parsing strategies failed for: {}. Please configure valid cookies or enable 'cookies from browser' in settings.",
            url
        )))
    }

    async fn download(
        &self,
        url: &str,
        output_dir: &str,
        _format_id: Option<&str>,
    ) -> AppResult<String> {
        let info = self.parse(url).await?;
        let filename = format!(
            "{}/douyin_{}.mp4",
            output_dir,
            chrono::Local::now().format("%Y%m%d_%H%M%S")
        );

        let cookies = get_douyin_cookies().await;
        let mut headers = Self::build_headers("https://www.douyin.com/", false);
        if !cookies.is_empty() {
            headers.insert(
                COOKIE,
                HeaderValue::from_str(&cookies)
                    .unwrap_or_else(|_| HeaderValue::from_static("")),
            );
        }

        let resp = self
            .client
            .get(&info.video_url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| AppError::VideoParse(format!("Download failed: {}", e)))?;

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| AppError::VideoParse(format!("Download read failed: {}", e)))?;

        std::fs::write(&filename, &bytes)
            .map_err(|e| AppError::VideoParse(format!("Write file failed: {}", e)))?;

        Ok(filename)
    }

    fn can_parse(&self, url: &str) -> bool {
        matches!(detect_platform(url), Platform::Douyin)
    }
}
