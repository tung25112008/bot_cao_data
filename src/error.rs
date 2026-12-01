use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization / Deserialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("Feed XML parsing error: {0}")]
    FeedParse(String),

    #[error("Scraper error ({scraper}): {message}")]
    Scraper { scraper: String, message: String },

    #[error("Storage error: {0}")]
    Storage(String),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Telegram bot error: {0}")]
    Bot(String),

    #[error("Output sink error: {0}")]
    Sink(String),

    #[error("General error: {0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, AppError>;
