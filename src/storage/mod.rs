pub mod json;
pub mod sqlite;

use crate::error::Result;
use crate::models::{NewsItem, NewsSource};
use async_trait::async_trait;

#[async_trait]
pub trait Storage: Send + Sync {
    /// Initialize database schema and indexes
    async fn init(&self) -> Result<()>;

    /// Save a single news item (returns true if newly inserted, false if deduplicated)
    async fn save_item(&self, item: &NewsItem) -> Result<bool>;

    /// Save a batch of news items in a single transaction (returns count of newly inserted items)
    async fn save_batch(&self, items: &[NewsItem]) -> Result<usize>;

    /// Save a batch and return only the items that were actually newly inserted,
    /// so callers can forward exactly those to an external sink.
    async fn insert_new(&self, items: &[NewsItem]) -> Result<Vec<NewsItem>>;

    /// Retrieve the most recently published/scraped items across all sources
    async fn get_latest(&self, limit: usize) -> Result<Vec<NewsItem>>;

    /// Retrieve items filtered by a specific news source
    async fn get_by_source(&self, source: &NewsSource, limit: usize) -> Result<Vec<NewsItem>>;

    /// Retrieve items from general tech news feeds (TechCrunch, Dev.to, The Verge)
    async fn get_news_feeds(&self, limit: usize) -> Result<Vec<NewsItem>>;

    /// Search items by keyword in title, summary, or category/language
    async fn search(&self, keyword: &str, limit: usize) -> Result<Vec<NewsItem>>;

    /// Register a Telegram chat subscriber for automatic news notifications
    async fn add_subscriber(&self, chat_id: i64) -> Result<bool>;

    /// Unregister a Telegram chat subscriber
    async fn remove_subscriber(&self, chat_id: i64) -> Result<bool>;

    /// Retrieve all registered subscriber chat IDs
    async fn get_subscribers(&self) -> Result<Vec<i64>>;

    /// Count total news items stored in the database
    async fn count_items(&self) -> Result<usize>;

    /// Count items stored for a specific news source
    async fn count_items_by_source(&self, source: &NewsSource) -> Result<usize>;
}

pub use json::{export_items_to_json, import_items_from_json, items_to_json_string};
pub use sqlite::SqliteStorage;
