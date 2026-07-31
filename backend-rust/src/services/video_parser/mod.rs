pub mod douyin_parser;
pub mod url_extractor;
pub mod ytdlp_parser;

use crate::errors::AppResult;
use crate::models::video_record::VideoInfo;
use async_trait::async_trait;

#[async_trait]
pub trait VideoParser: Send + Sync {
    fn name(&self) -> &str;
    async fn parse(&self, url: &str) -> AppResult<VideoInfo>;
    async fn download(&self, url: &str, output_dir: &str, format_id: Option<&str>) -> AppResult<String>;
    fn can_parse(&self, url: &str) -> bool;
}
