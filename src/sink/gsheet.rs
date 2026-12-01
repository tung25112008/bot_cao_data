//! Google Sheets sink.
//!
//! Pushes newly scraped items into a Google Sheet through a small Google Apps
//! Script Web App (see `scripts/GoogleSheetSink.gs`). The script lives inside
//! the spreadsheet, so this side needs **no** Google Cloud project, OAuth client
//! or service-account JSON — only the Web App URL plus an optional shared
//! secret.
//!
//! The script deduplicates on the `id` column, which makes the sheet the durable
//! record of what has already been delivered. That matters on hosts with
//! ephemeral disks (Render Free Tier): even after a redeploy wipes the local
//! SQLite database, the sheet still refuses duplicate rows and the daemon skips
//! duplicate Telegram notifications.

use crate::config::AppConfig;
use crate::error::{AppError, Result};
use crate::models::NewsItem;
use serde::{Deserialize, Serialize};

/// Maximum number of rows sent to Apps Script in a single HTTP request.
const MAX_ROWS_PER_REQUEST: usize = 200;

/// One spreadsheet row, in the exact column order used by the Apps Script sink.
#[derive(Debug, Clone, Serialize)]
pub struct SheetRow {
    pub id: String,
    pub title: String,
    pub url: String,
    pub source: String,
    pub author: String,
    pub score: Option<i64>,
    pub comments: Option<i64>,
    pub published_at: String,
    pub summary: String,
    pub category: String,
    pub scraped_at: String,
}

impl From<&NewsItem> for SheetRow {
    fn from(item: &NewsItem) -> Self {
        Self {
            id: item.id.clone(),
            title: item.title.clone(),
            url: item.url.clone(),
            source: item.source.as_str().to_string(),
            author: item.author.clone().unwrap_or_default(),
            score: item.score,
            comments: item.comments,
            published_at: item
                .published_at
                .map(|dt| dt.to_rfc3339())
                .unwrap_or_default(),
            summary: item.summary.clone().unwrap_or_default(),
            category: item.category_or_lang.clone().unwrap_or_default(),
            scraped_at: item.scraped_at.to_rfc3339(),
        }
    }
}

/// Result of one `append` call, aggregated over all request chunks.
#[derive(Debug, Default, Clone)]
pub struct SheetAppendResult {
    /// IDs the spreadsheet actually appended (rows that already existed are skipped).
    pub appended_ids: Vec<String>,
    /// Rows the spreadsheet recognised as already present.
    pub skipped: usize,
    /// Rows that were submitted in total.
    pub total: usize,
}

impl SheetAppendResult {
    pub fn is_empty(&self) -> bool {
        self.appended_ids.is_empty()
    }
}

#[derive(Debug, Deserialize)]
struct WebhookResponse {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    appended: Vec<String>,
    #[serde(default)]
    skipped: usize,
    #[serde(default)]
    total: usize,
}

/// Client for the Apps Script Web App that appends rows to a Google Sheet.
#[derive(Clone)]
pub struct GoogleSheetSink {
    endpoint: String,
    secret: Option<String>,
    client: reqwest::Client,
}

impl GoogleSheetSink {
    pub fn new(
        endpoint: impl Into<String>,
        secret: Option<String>,
        timeout: std::time::Duration,
    ) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .user_agent(concat!("tech-news-scraper/", env!("CARGO_PKG_VERSION")))
            .build()?;

        Ok(Self {
            endpoint: endpoint.into(),
            secret,
            client,
        })
    }

    /// Build the sink from configuration, or `None` when `GOOGLE_SHEET_WEBHOOK_URL` is unset.
    pub fn from_config(config: &AppConfig) -> Option<Self> {
        let endpoint = config.google_sheet_webhook_url.clone()?;

        if config.google_sheet_secret.is_none() {
            tracing::warn!(
                "GOOGLE_SHEET_SECRET chưa được đặt: Web App URL đang là bí mật duy nhất bảo vệ trang tính."
            );
        }

        match Self::new(
            endpoint,
            config.google_sheet_secret.clone(),
            config.http_timeout,
        ) {
            Ok(sink) => Some(sink),
            Err(err) => {
                tracing::error!("Không khởi tạo được Google Sheet sink: {}", err);
                None
            }
        }
    }

    /// Append items to the spreadsheet, skipping rows that are already present.
    pub async fn append(&self, items: &[NewsItem]) -> Result<SheetAppendResult> {
        let mut result = SheetAppendResult::default();
        if items.is_empty() {
            return Ok(result);
        }

        for chunk in items.chunks(MAX_ROWS_PER_REQUEST) {
            let rows: Vec<SheetRow> = chunk.iter().map(SheetRow::from).collect();

            let mut payload = serde_json::Map::new();
            if let Some(secret) = &self.secret {
                payload.insert(
                    "secret".to_string(),
                    serde_json::Value::String(secret.clone()),
                );
            }
            payload.insert("rows".to_string(), serde_json::to_value(&rows)?);

            let response = self
                .client
                .post(&self.endpoint)
                .json(&payload)
                .send()
                .await?;
            let status = response.status();
            let body = response.text().await?;

            if !status.is_success() {
                return Err(AppError::Sink(format!(
                    "Google Sheet webhook trả về HTTP {}: {}",
                    status,
                    truncate(&body, 300)
                )));
            }

            let parsed: WebhookResponse = serde_json::from_str(&body).map_err(|_| {
                AppError::Sink(format!(
                    "Google Sheet webhook không trả về JSON hợp lệ (kiểm tra Web App đã deploy với quyền \"Anyone\" chưa). Body: {}",
                    truncate(&body, 300)
                ))
            })?;

            if !parsed.ok {
                return Err(AppError::Sink(parsed.error.unwrap_or_else(|| {
                    "Google Sheet webhook báo lỗi không rõ nguyên nhân".to_string()
                })));
            }

            result.appended_ids.extend(parsed.appended);
            result.skipped += parsed.skipped;
            result.total += parsed.total;
        }

        Ok(result)
    }

    /// Keep only the items the spreadsheet actually accepted.
    pub fn filter_appended<'a>(
        items: &'a [NewsItem],
        appended_ids: &[String],
    ) -> Vec<&'a NewsItem> {
        items
            .iter()
            .filter(|item| appended_ids.iter().any(|id| id == &item.id))
            .collect()
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    let cleaned = text.trim();
    if cleaned.chars().count() <= max_chars {
        return cleaned.to_string();
    }
    let head: String = cleaned.chars().take(max_chars).collect();
    format!("{}…", head)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::NewsSource;

    fn sample() -> NewsItem {
        let mut item = NewsItem::new(
            "Rust 1.80 Released",
            "https://blog.rust-lang.org/2024/07/25/Rust-1.80.0.html",
            NewsSource::HackerNews,
        )
        .with_author("rustacean")
        .with_score(450)
        .with_comments(120)
        .with_summary("LazyLock stabilised")
        .with_category_or_lang("Rust");
        item.published_at = Some(chrono::Utc::now());
        item
    }

    #[test]
    fn test_sheet_row_maps_every_column() {
        let item = sample();
        let row = SheetRow::from(&item);

        assert_eq!(row.id, item.id);
        assert_eq!(row.source, "Hacker News");
        assert_eq!(row.author, "rustacean");
        assert_eq!(row.score, Some(450));
        assert_eq!(row.comments, Some(120));
        assert_eq!(row.category, "Rust");
        assert!(row.published_at.starts_with("20"));
    }

    #[test]
    fn test_sheet_row_serialises_optional_fields_as_null() {
        let item = NewsItem::new("Bare", "https://example.com/bare", NewsSource::DevTo);
        let value = serde_json::to_value(SheetRow::from(&item)).expect("serialise row");

        assert_eq!(value["score"], serde_json::Value::Null);
        assert_eq!(value["comments"], serde_json::Value::Null);
        assert_eq!(value["author"], "");
        assert_eq!(value["published_at"], "");
    }

    #[test]
    fn test_filter_appended_keeps_only_accepted_ids() {
        let a = sample();
        let b = NewsItem::new("Second", "https://example.com/second", NewsSource::DevTo);
        let items = vec![a.clone(), b.clone()];

        let kept = GoogleSheetSink::filter_appended(&items, &[b.id.clone()]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id, b.id);

        assert!(GoogleSheetSink::filter_appended(&items, &[]).is_empty());
    }

    #[test]
    fn test_truncate_handles_unicode() {
        assert_eq!(truncate("  hello  ", 10), "hello");
        assert_eq!(truncate("tiếng việt có dấu", 5), "tiếng…");
    }
}
