use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub app_name: String,
    pub version: String,
    pub database_url: String,
    pub data_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub skills_dir: PathBuf,
    pub uploads_dir: PathBuf,
    pub host: String,
    pub port: u16,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let data_dir = PathBuf::from(
            std::env::var("DATA_DIR").unwrap_or_else(|_| "./data".to_string()),
        );
        let database_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| format!("sqlite:{}/app.db", data_dir.display()));

        Self {
            app_name: std::env::var("APP_NAME").unwrap_or_else(|_| "All-MediaManager".to_string()),
            version: std::env::var("APP_VERSION").unwrap_or_else(|_| "1.0.0".to_string()),
            database_url,
            downloads_dir: data_dir.join("downloads"),
            skills_dir: data_dir.join("skills"),
            uploads_dir: data_dir.join("uploads"),
            data_dir,
            host: std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
            port: std::env::var("PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(8000),
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.data_dir)?;
        std::fs::create_dir_all(&self.downloads_dir)?;
        std::fs::create_dir_all(&self.skills_dir)?;
        std::fs::create_dir_all(&self.uploads_dir)?;
        Ok(())
    }
}
