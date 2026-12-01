use crate::error::{AppError, Result};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub database_path: String,
    pub crawl_interval: Duration,
    pub http_timeout: Duration,
    pub user_agent: String,
    pub telegram_bot_token: Option<String>,
    pub telegram_chat_id: Option<String>,
    /// Google Apps Script Web App URL that appends rows to a Google Sheet.
    pub google_sheet_webhook_url: Option<String>,
    /// Optional shared secret checked by the Apps Script sink.
    pub google_sheet_secret: Option<String>,
}

impl AppConfig {
    pub fn from_env() -> Result<Self> {
        let _ = dotenvy::dotenv();

        let database_path =
            std::env::var("DATABASE_PATH").unwrap_or_else(|_| "tech_news.db".to_string());

        let crawl_interval_secs: u64 = std::env::var("CRAWL_INTERVAL_SECS")
            .unwrap_or_else(|_| "1800".to_string())
            .parse()
            .map_err(|e| AppError::Config(format!("Invalid CRAWL_INTERVAL_SECS: {}", e)))?;

        let http_timeout_secs: u64 = std::env::var("HTTP_TIMEOUT_SECS")
            .unwrap_or_else(|_| "30".to_string())
            .parse()
            .map_err(|e| AppError::Config(format!("Invalid HTTP_TIMEOUT_SECS: {}", e)))?;

        let user_agent = std::env::var("HTTP_USER_AGENT").unwrap_or_else(|_| {
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36 TechNewsScraper/1.0".to_string()
        });

        let telegram_bot_token = std::env::var("TELEGRAM_BOT_TOKEN").ok();
        let telegram_chat_id = std::env::var("TELEGRAM_CHAT_ID").ok();

        // Blank values (common when a Render env var is declared with `sync: false`)
        // are treated as "not configured" rather than as an empty URL.
        let google_sheet_webhook_url = std::env::var("GOOGLE_SHEET_WEBHOOK_URL")
            .ok()
            .filter(|value| !value.trim().is_empty());
        let google_sheet_secret = std::env::var("GOOGLE_SHEET_SECRET")
            .ok()
            .filter(|value| !value.trim().is_empty());

        Ok(Self {
            database_path,
            crawl_interval: Duration::from_secs(crawl_interval_secs),
            http_timeout: Duration::from_secs(http_timeout_secs),
            user_agent,
            telegram_bot_token,
            telegram_chat_id,
            google_sheet_webhook_url,
            google_sheet_secret,
        })
    }
}
