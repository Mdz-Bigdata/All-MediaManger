use crate::errors::{AppError, AppResult};
use crate::models::video_record::{FormatInfo, VideoInfo};
use crate::services::video_parser::url_extractor::detect_platform;
use crate::services::video_parser::VideoParser;
use async_trait::async_trait;
use serde_json::Value;
use std::process::Stdio;
use tokio::process::Command;

pub struct YtdlpParser {
    cookies: Option<String>,
    cookies_from_browser: Option<String>,
}

impl YtdlpParser {
    pub fn new() -> Self {
        Self {
            cookies: None,
            cookies_from_browser: None,
        }
    }

    pub fn with_cookies(mut self, cookies: &str) -> Self {
        if !cookies.is_empty() {
            self.cookies = Some(cookies.to_string());
        }
        self
    }

    pub fn with_cookies_from_browser(mut self, browser: &str) -> Self {
        if !browser.is_empty() {
            self.cookies_from_browser = Some(browser.to_string());
        }
        self
    }

    async fn write_cookies_file(&self) -> AppResult<Option<tempfile::NamedTempFile>> {
        let cookies = match &self.cookies {
            Some(c) if !c.is_empty() => c,
            _ => return Ok(None),
        };

        let mut file = tempfile::NamedTempFile::new()
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Failed to create cookies file: {}", e)))?;

        let netscape_cookies = format_netscape_cookies(cookies);
        use std::io::Write;
        file.write_all(netscape_cookies.as_bytes())
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Failed to write cookies file: {}", e)))?;

        Ok(Some(file))
    }

    async fn run_ytdlp(&self, args: &[&str]) -> AppResult<String> {
        let cookies_file = self.write_cookies_file().await?;

        let mut cmd = Command::new("yt-dlp");

        if let Some(ref browser) = self.cookies_from_browser {
            tracing::info!("Using --cookies-from-browser {}", browser);
            cmd.arg("--cookies-from-browser").arg(browser);
        } else if let Some(ref cf) = cookies_file {
            tracing::info!("Using --cookies file: {:?}", cf.path());
            cmd.arg("--cookies").arg(cf.path());
        }

        cmd.args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let output = cmd
            .output()
            .await
            .map_err(|e| AppError::VideoParse(format!("yt-dlp execution failed: {}", e)))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            tracing::error!("yt-dlp failed. stderr: {}", stderr);
            tracing::error!("yt-dlp stdout: {}", stdout);
            return Err(AppError::VideoParse(format!("yt-dlp error: {}", stderr)));
        }

        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    pub async fn get_formats(&self, url: &str) -> AppResult<Vec<FormatInfo>> {
        let output = self.run_ytdlp(&["-J", "--no-download", url]).await?;
        let json: Value = serde_json::from_str(&output)
            .map_err(|e| AppError::VideoParse(format!("yt-dlp JSON parse failed: {}", e)))?;

        let formats = json
            .get("formats")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let result: Vec<FormatInfo> = formats
            .iter()
            .filter_map(|f| {
                let format_id = f.get("format_id")?.as_str()?.to_string();
                let ext = f.get("ext")?.as_str()?.to_string();
                let resolution = f.get("resolution").and_then(|v| v.as_str()).map(|s| s.to_string());
                let fps = f.get("fps").and_then(|v| v.as_f64());
                let vcodec = f.get("vcodec").and_then(|v| v.as_str()).map(|s| s.to_string());
                let acodec = f.get("acodec").and_then(|v| v.as_str()).map(|s| s.to_string());
                let filesize = f.get("filesize").and_then(|v| v.as_i64());
                let tbr = f.get("tbr").and_then(|v| v.as_f64());
                let note = f.get("format_note").and_then(|v| v.as_str()).map(|s| s.to_string());

                Some(FormatInfo {
                    format_id,
                    ext,
                    resolution,
                    fps,
                    vcodec,
                    acodec,
                    filesize,
                    tbr,
                    note,
                })
            })
            .collect();

        Ok(result)
    }
}

fn format_netscape_cookies(raw_cookies: &str) -> String {
    let mut result = String::from("# Netscape HTTP Cookie File\n");
    result.push_str("# This is a generated file!  Do not edit.\n\n");

    if raw_cookies.contains('\n') {
        for line in raw_cookies.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.contains('\t') {
                result.push_str(line);
                result.push('\n');
            } else {
                let parts: Vec<&str> = line.split(';').collect();
                for part in parts {
                    let part = part.trim();
                    if let Some((name, value)) = part.split_once('=') {
                        result.push_str(&format!(
                            ".{}\tTRUE\t/\tTRUE\t0\t{}\t{}\n",
                            "douyin.com",
                            name.trim(),
                            value.trim()
                        ));
                    }
                }
            }
        }
    } else {
        let parts: Vec<&str> = raw_cookies.split(';').collect();
        for part in parts {
            let part = part.trim();
            if let Some((name, value)) = part.split_once('=') {
                result.push_str(&format!(
                    ".{}\tTRUE\t/\tTRUE\t0\t{}\t{}\n",
                    "douyin.com",
                    name.trim(),
                    value.trim()
                ));
            }
        }
    }

    result
}

#[async_trait]
impl VideoParser for YtdlpParser {
    fn name(&self) -> &str {
        "ytdlp"
    }

    async fn parse(&self, url: &str) -> AppResult<VideoInfo> {
        let output = self.run_ytdlp(&["-J", "--no-download", url]).await?;
        let json: Value = serde_json::from_str(&output)
            .map_err(|e| AppError::VideoParse(format!("yt-dlp JSON parse failed: {}", e)))?;

        let platform = detect_platform(url).to_string();
        let tags: Vec<String> = json
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        let subtitles = json
            .get("subtitles")
            .and_then(|v| serde_json::to_string(v).ok());

        Ok(VideoInfo {
            url: url.to_string(),
            platform,
            title: json.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            author: json
                .get("uploader")
                .or_else(|| json.get("channel"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            description: json.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            video_url: json.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            audio_url: String::new(),
            cover_url: json
                .get("thumbnail")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            duration: json.get("duration").and_then(|v| v.as_f64()),
            view_count: json.get("view_count").and_then(|v| v.as_i64()),
            like_count: json.get("like_count").and_then(|v| v.as_i64()),
            comment_count: json.get("comment_count").and_then(|v| v.as_i64()),
            share_count: None,
            tags,
            subtitles,
            danmaku: None,
        })
    }

    async fn download(&self, url: &str, output_dir: &str, format_id: Option<&str>) -> AppResult<String> {
        let output_template = format!("{}/%(title)s.%(ext)s", output_dir);

        let mut args = vec!["--no-playlist", "--merge-output-format", "mp4"];

        if let Some(fid) = format_id {
            args.extend_from_slice(&["-f", fid]);
        } else {
            args.extend_from_slice(&["-f", "bestvideo[ext=mp4]+bestaudio[ext=m4a]/best[ext=mp4]/best"]);
        }

        args.extend_from_slice(&[
            "--write-sub",
            "--write-auto-sub",
            "--sub-lang",
            "zh,en",
            "--write-thumbnail",
            "--write-description",
            "--write-info-json",
            "-o",
            &output_template,
            url,
        ]);

        let output = self.run_ytdlp(&args).await?;

        let filename = output
            .lines()
            .filter_map(|line| {
                if line.contains("Destination:") || line.contains("Merging") {
                    Some(line.to_string())
                } else {
                    None
                }
            })
            .last()
            .unwrap_or_else(|| format!("Downloaded to {}", output_dir));

        Ok(filename)
    }

    fn can_parse(&self, _url: &str) -> bool {
        true
    }
}
