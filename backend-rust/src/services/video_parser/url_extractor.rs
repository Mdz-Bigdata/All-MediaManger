use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Platform {
    Douyin,
    Xiaohongshu,
    Kuaishou,
    Bilibili,
    YouTube,
    Twitter,
    Instagram,
    TikTok,
    Unknown,
}

impl std::fmt::Display for Platform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Platform::Douyin => write!(f, "douyin"),
            Platform::Xiaohongshu => write!(f, "xiaohongshu"),
            Platform::Kuaishou => write!(f, "kuaishou"),
            Platform::Bilibili => write!(f, "bilibili"),
            Platform::YouTube => write!(f, "youtube"),
            Platform::Twitter => write!(f, "twitter"),
            Platform::Instagram => write!(f, "instagram"),
            Platform::TikTok => write!(f, "tiktok"),
            Platform::Unknown => write!(f, "unknown"),
        }
    }
}

struct PlatformPattern {
    platform: Platform,
    regex: Regex,
}

static PATTERNS: Lazy<Vec<PlatformPattern>> = Lazy::new(|| {
    vec![
        PlatformPattern {
            platform: Platform::Douyin,
            regex: Regex::new(r"(?i)(douyin\.com|iesdouyin\.com|v\.douyin\.com)").unwrap(),
        },
        PlatformPattern {
            platform: Platform::Xiaohongshu,
            regex: Regex::new(r"(?i)(xiaohongshu\.com|xhslink\.com)").unwrap(),
        },
        PlatformPattern {
            platform: Platform::Kuaishou,
            regex: Regex::new(r"(?i)(kuaishou\.com|v\.kuaishou\.com|gifshow\.com|chenzhongtech\.com)").unwrap(),
        },
        PlatformPattern {
            platform: Platform::Bilibili,
            regex: Regex::new(r"(?i)(bilibili\.com|b23\.tv)").unwrap(),
        },
        PlatformPattern {
            platform: Platform::YouTube,
            regex: Regex::new(r"(?i)(youtube\.com|youtu\.be)").unwrap(),
        },
        PlatformPattern {
            platform: Platform::Twitter,
            regex: Regex::new(r"(?i)(twitter\.com|x\.com)").unwrap(),
        },
        PlatformPattern {
            platform: Platform::Instagram,
            regex: Regex::new(r"(?i)(instagram\.com|instagr\.am)").unwrap(),
        },
        PlatformPattern {
            platform: Platform::TikTok,
            regex: Regex::new(r"(?i)(tiktok\.com|vt\.tiktok\.com)").unwrap(),
        },
    ]
});

static URL_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"https?://[^\s<>"{}|\\^`\[\]]+"#).unwrap()
});

static SHORT_URL_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"https?://(v\.douyin\.com|b23\.tv|xhslink\.com|vt\.tiktok\.com|v\.kuaishou\.com)/[A-Za-z0-9_-]+"#).unwrap()
});

pub fn detect_platform(url: &str) -> Platform {
    for pattern in PATTERNS.iter() {
        if pattern.regex.is_match(url) {
            return pattern.platform.clone();
        }
    }
    Platform::Unknown
}

pub fn extract_url(text: &str) -> Option<String> {
    if let Some(caps) = SHORT_URL_REGEX.find(text) {
        return Some(caps.as_str().to_string());
    }
    URL_REGEX.find(text).map(|m| m.as_str().to_string())
}

pub async fn resolve_redirect(url: &str) -> String {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let target = attempt.url().to_string();
            if target.contains("/video/") || target.contains("modal_id=") {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .user_agent("Mozilla/5.0 (iPhone; CPU iPhone OS 16_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/16.0 Mobile/15E148 Safari/604.1")
        .build()
        .unwrap();

    match client.get(url).send().await {
        Ok(resp) => {
            let status = resp.status();
            if status.is_redirection() {
                if let Some(location) = resp.headers().get("location") {
                    if let Ok(loc_str) = location.to_str() {
                        let loc = loc_str.strip_suffix('/').unwrap_or(loc_str).to_string();
                        tracing::info!("resolve_redirect: {} -> {} (stopped at redirect)", url, loc);
                        return loc;
                    }
                }
            }
            let final_url = resp.url().to_string();
            let final_url = final_url.strip_suffix('/').unwrap_or(&final_url).to_string();
            tracing::info!("resolve_redirect: {} -> {} (status: {})", url, final_url, status);
            final_url
        }
        Err(e) => {
            tracing::warn!("resolve_redirect failed for {}: {}", url, e);
            url.to_string()
        }
    }
}

pub fn extract_douyin_aweme_id(url: &str) -> Option<String> {
    let re = Regex::new(r"/video/(\d+)").ok()?;
    if let Some(caps) = re.captures(url) {
        if let Some(m) = caps.get(1) {
            return Some(m.as_str().to_string());
        }
    }

    let modal_re = Regex::new(r"modal_id=(\d+)").ok()?;
    if let Some(caps) = modal_re.captures(url) {
        if let Some(m) = caps.get(1) {
            return Some(m.as_str().to_string());
        }
    }

    None
}

pub fn is_douyin_homepage(url: &str) -> bool {
    let normalized = url.trim_end_matches('/');
    normalized == "https://www.douyin.com"
        || normalized == "http://www.douyin.com"
        || normalized == "https://douyin.com"
        || normalized == "http://douyin.com"
}
