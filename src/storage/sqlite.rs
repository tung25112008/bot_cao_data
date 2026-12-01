use async_trait::async_trait;
use chrono::Utc;
use rusqlite::{params, Connection};
use std::sync::{Arc, Mutex};
use tracing::info;

use crate::error::{AppError, Result};
use crate::models::{NewsItem, NewsSource};
use crate::storage::json::export_items_to_json;
use crate::storage::Storage;

pub struct SqliteStorage {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteStorage {
    /// Create or open a SQLite database at the specified file path
    pub fn new(path: &str) -> Result<Self> {
        let conn = Connection::open(path).map_err(|e| {
            AppError::Storage(format!(
                "Failed to open SQLite database at '{}': {}",
                path, e
            ))
        })?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Create an in-memory SQLite database (primarily used for unit testing)
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(|e| {
            AppError::Storage(format!("Failed to create in-memory SQLite database: {}", e))
        })?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Export all stored news items directly to a JSON file
    pub async fn export_to_json(&self, path: &str) -> Result<usize> {
        let items = self.get_latest(usize::MAX).await?;
        let count = items.len();
        export_items_to_json(&items, path)?;
        Ok(count)
    }
}

/// Helper function to map a SQLite row into a strongly typed NewsItem
fn row_to_item(row: &rusqlite::Row) -> rusqlite::Result<NewsItem> {
    let id: String = row.get(0)?;
    let title: String = row.get(1)?;
    let url: String = row.get(2)?;
    let author: Option<String> = row.get(3)?;
    let score: Option<i64> = row.get(4)?;
    let comments: Option<i64> = row.get(5)?;
    let published_at_str: Option<String> = row.get(6)?;
    let source_str: String = row.get(7)?;
    let summary: Option<String> = row.get(8)?;
    let category_or_lang: Option<String> = row.get(9)?;
    let scraped_at_str: String = row.get(10)?;

    let published_at = published_at_str.and_then(|s| {
        chrono::DateTime::parse_from_rfc3339(&s)
            .ok()
            .map(|dt| dt.with_timezone(&Utc))
    });

    let scraped_at = chrono::DateTime::parse_from_rfc3339(&scraped_at_str)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());

    let source = NewsSource::from_code(&source_str);

    Ok(NewsItem {
        id,
        title,
        url,
        author,
        score,
        comments,
        published_at,
        source,
        summary,
        category_or_lang,
        scraped_at,
    })
}

#[async_trait]
impl Storage for SqliteStorage {
    async fn init(&self) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;

        // 1. Create table for news items
        conn.execute(
            "CREATE TABLE IF NOT EXISTS news_items (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                url TEXT NOT NULL,
                author TEXT,
                score INTEGER,
                comments INTEGER,
                published_at TEXT,
                source TEXT NOT NULL,
                summary TEXT,
                category_or_lang TEXT,
                scraped_at TEXT NOT NULL
            )",
            [],
        )
        .map_err(|e| AppError::Storage(format!("Failed to create news_items table: {}", e)))?;

        // 2. Create indexes for high-speed queries
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_news_items_source ON news_items(source)",
            [],
        )
        .map_err(|e| AppError::Storage(format!("Failed to create source index: {}", e)))?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_news_items_published ON news_items(published_at DESC)",
            [],
        )
        .map_err(|e| AppError::Storage(format!("Failed to create published_at index: {}", e)))?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_news_items_scraped ON news_items(scraped_at DESC)",
            [],
        )
        .map_err(|e| AppError::Storage(format!("Failed to create scraped_at index: {}", e)))?;

        // 3. Create table for Telegram bot notification subscribers
        conn.execute(
            "CREATE TABLE IF NOT EXISTS subscribers (
                chat_id INTEGER PRIMARY KEY,
                subscribed_at TEXT NOT NULL
            )",
            [],
        )
        .map_err(|e| AppError::Storage(format!("Failed to create subscribers table: {}", e)))?;

        info!("SQLite news_items and subscribers tables initialized successfully.");
        Ok(())
    }

    async fn save_item(&self, item: &NewsItem) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let published_at_str = item.published_at.map(|dt| dt.to_rfc3339());
        let scraped_at_str = item.scraped_at.to_rfc3339();
        let source_str = item.source.code();

        let affected = conn.execute(
            "INSERT OR IGNORE INTO news_items (
                id, title, url, author, score, comments, published_at, source, summary, category_or_lang, scraped_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                item.id,
                item.title,
                item.url,
                item.author,
                item.score,
                item.comments,
                published_at_str,
                source_str,
                item.summary,
                item.category_or_lang,
                scraped_at_str,
            ],
        )
        .map_err(|e| AppError::Storage(format!("Failed to insert news item: {}", e)))?;

        Ok(affected > 0)
    }

    async fn save_batch(&self, items: &[NewsItem]) -> Result<usize> {
        Ok(self.insert_new(items).await?.len())
    }

    async fn insert_new(&self, items: &[NewsItem]) -> Result<Vec<NewsItem>> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let tx = conn
            .transaction()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let mut inserted: Vec<NewsItem> = Vec::new();

        {
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO news_items (
                    id, title, url, author, score, comments, published_at, source, summary, category_or_lang, scraped_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )
            .map_err(|e| AppError::Storage(format!("Failed to prepare insert statement: {}", e)))?;

            for item in items {
                let published_at_str = item.published_at.map(|dt| dt.to_rfc3339());
                let scraped_at_str = item.scraped_at.to_rfc3339();
                let source_str = item.source.code();

                let affected = stmt
                    .execute(params![
                        item.id,
                        item.title,
                        item.url,
                        item.author,
                        item.score,
                        item.comments,
                        published_at_str,
                        source_str,
                        item.summary,
                        item.category_or_lang,
                        scraped_at_str,
                    ])
                    .map_err(|e| {
                        AppError::Storage(format!("Failed to insert batch item: {}", e))
                    })?;

                if affected > 0 {
                    inserted.push(item.clone());
                }
            }
        }

        tx.commit()
            .map_err(|e| AppError::Storage(format!("Failed to commit batch transaction: {}", e)))?;
        Ok(inserted)
    }

    async fn get_latest(&self, limit: usize) -> Result<Vec<NewsItem>> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let mut stmt = conn.prepare(
            "SELECT id, title, url, author, score, comments, published_at, source, summary, category_or_lang, scraped_at
             FROM news_items
             ORDER BY COALESCE(published_at, scraped_at) DESC
             LIMIT ?1",
        )
        .map_err(|e| AppError::Storage(e.to_string()))?;

        let rows = stmt
            .query_map(params![limit as i64], row_to_item)
            .map_err(|e| AppError::Storage(e.to_string()))?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row.map_err(|e| AppError::Storage(e.to_string()))?);
        }

        Ok(items)
    }

    async fn get_by_source(&self, source: &NewsSource, limit: usize) -> Result<Vec<NewsItem>> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let source_code = source.code();
        let mut stmt = conn.prepare(
            "SELECT id, title, url, author, score, comments, published_at, source, summary, category_or_lang, scraped_at
             FROM news_items
             WHERE source = ?1
             ORDER BY COALESCE(published_at, scraped_at) DESC
             LIMIT ?2",
        )
        .map_err(|e| AppError::Storage(e.to_string()))?;

        let rows = stmt
            .query_map(params![source_code, limit as i64], row_to_item)
            .map_err(|e| AppError::Storage(e.to_string()))?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row.map_err(|e| AppError::Storage(e.to_string()))?);
        }

        Ok(items)
    }

    async fn get_news_feeds(&self, limit: usize) -> Result<Vec<NewsItem>> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let mut stmt = conn.prepare(
            "SELECT id, title, url, author, score, comments, published_at, source, summary, category_or_lang, scraped_at
             FROM news_items
             WHERE source IN ('techcrunch', 'devto', 'theverge')
             ORDER BY COALESCE(published_at, scraped_at) DESC
             LIMIT ?1",
        )
        .map_err(|e| AppError::Storage(e.to_string()))?;

        let rows = stmt
            .query_map(params![limit as i64], row_to_item)
            .map_err(|e| AppError::Storage(e.to_string()))?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row.map_err(|e| AppError::Storage(e.to_string()))?);
        }

        Ok(items)
    }

    async fn search(&self, keyword: &str, limit: usize) -> Result<Vec<NewsItem>> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let pattern = format!("%{}%", keyword.trim());
        let mut stmt = conn.prepare(
            "SELECT id, title, url, author, score, comments, published_at, source, summary, category_or_lang, scraped_at
             FROM news_items
             WHERE title LIKE ?1 OR summary LIKE ?1 OR category_or_lang LIKE ?1
             ORDER BY COALESCE(published_at, scraped_at) DESC
             LIMIT ?2",
        )
        .map_err(|e| AppError::Storage(e.to_string()))?;

        let rows = stmt
            .query_map(params![pattern, limit as i64], row_to_item)
            .map_err(|e| AppError::Storage(e.to_string()))?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row.map_err(|e| AppError::Storage(e.to_string()))?);
        }

        Ok(items)
    }

    async fn add_subscriber(&self, chat_id: i64) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let now = Utc::now().to_rfc3339();

        let affected = conn
            .execute(
                "INSERT OR IGNORE INTO subscribers (chat_id, subscribed_at) VALUES (?1, ?2)",
                params![chat_id, now],
            )
            .map_err(|e| {
                AppError::Storage(format!("Failed to add subscriber {}: {}", chat_id, e))
            })?;

        Ok(affected > 0)
    }

    async fn remove_subscriber(&self, chat_id: i64) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let affected = conn
            .execute(
                "DELETE FROM subscribers WHERE chat_id = ?1",
                params![chat_id],
            )
            .map_err(|e| {
                AppError::Storage(format!("Failed to remove subscriber {}: {}", chat_id, e))
            })?;

        Ok(affected > 0)
    }

    async fn get_subscribers(&self) -> Result<Vec<i64>> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let mut stmt = conn
            .prepare("SELECT chat_id FROM subscribers ORDER BY chat_id ASC")
            .map_err(|e| AppError::Storage(e.to_string()))?;

        let rows = stmt
            .query_map([], |row| row.get::<_, i64>(0))
            .map_err(|e| AppError::Storage(e.to_string()))?;

        let mut subscribers = Vec::new();
        for id in rows {
            subscribers.push(id.map_err(|e| AppError::Storage(e.to_string()))?);
        }

        Ok(subscribers)
    }

    async fn count_items(&self) -> Result<usize> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM news_items", [], |r| r.get(0))
            .map_err(|e| AppError::Storage(e.to_string()))?;
        Ok(count as usize)
    }

    async fn count_items_by_source(&self, source: &NewsSource) -> Result<usize> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM news_items WHERE source = ?1",
                params![source.code()],
                |r| r.get(0),
            )
            .map_err(|e| AppError::Storage(e.to_string()))?;
        Ok(count as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[tokio::test]
    async fn test_sqlite_crud_and_deduplication() {
        let storage = SqliteStorage::in_memory().expect("in-memory db");
        storage.init().await.expect("init db");

        let time = Utc.with_ymd_and_hms(2024, 7, 25, 10, 0, 0).unwrap();
        let item1 = NewsItem::new(
            "Rust 1.80 Released",
            "https://blog.rust-lang.org/2024/07/25/Rust-1.80.0.html",
            NewsSource::HackerNews,
        )
        .with_score(450)
        .with_comments(120)
        .with_author("rustacean")
        .with_published_at(time)
        .with_summary("Highlights include lazy lock.");

        // First insert -> true
        let inserted = storage.save_item(&item1).await.expect("save item");
        assert!(inserted);

        // Duplicate insert -> false (deduplication)
        let duplicate = storage.save_item(&item1).await.expect("save duplicate");
        assert!(!duplicate);

        assert_eq!(storage.count_items().await.unwrap(), 1);
        assert_eq!(
            storage
                .count_items_by_source(&NewsSource::HackerNews)
                .await
                .unwrap(),
            1
        );

        // Fetch latest
        let latest = storage.get_latest(10).await.expect("get latest");
        assert_eq!(latest.len(), 1);
        assert_eq!(latest[0].title, "Rust 1.80 Released");
        assert_eq!(latest[0].score, Some(450));
        assert_eq!(latest[0].author, Some("rustacean".to_string()));
    }

    #[tokio::test]
    async fn test_batch_insert_and_filtering() {
        let storage = SqliteStorage::in_memory().expect("in-memory db");
        storage.init().await.expect("init db");

        let items = vec![
            NewsItem::new("HN Story 1", "https://hn.com/1", NewsSource::HackerNews).with_score(200),
            NewsItem::new(
                "GitHub Repo 1",
                "https://github.com/org/repo1",
                NewsSource::GitHubTrending,
            )
            .with_category_or_lang("Rust"),
            NewsItem::new(
                "TechCrunch Article 1",
                "https://techcrunch.com/art1",
                NewsSource::TechCrunch,
            )
            .with_summary("AI investment surges in Q3"),
            NewsItem::new("Dev.to Post 1", "https://dev.to/post1", NewsSource::DevTo)
                .with_summary("Understanding async in Rust"),
        ];

        let inserted = storage.save_batch(&items).await.expect("save batch");
        assert_eq!(inserted, 4);

        // Filter by source
        let hn_items = storage
            .get_by_source(&NewsSource::HackerNews, 10)
            .await
            .unwrap();
        assert_eq!(hn_items.len(), 1);
        assert_eq!(hn_items[0].title, "HN Story 1");

        let gh_items = storage
            .get_by_source(&NewsSource::GitHubTrending, 10)
            .await
            .unwrap();
        assert_eq!(gh_items.len(), 1);

        // Filter tech news feeds
        let feeds = storage.get_news_feeds(10).await.unwrap();
        assert_eq!(feeds.len(), 2);

        // Keyword search
        let ai_search = storage.search("AI investment", 10).await.unwrap();
        assert_eq!(ai_search.len(), 1);
        assert_eq!(ai_search[0].title, "TechCrunch Article 1");

        let rust_search = storage.search("Rust", 10).await.unwrap();
        assert_eq!(rust_search.len(), 2); // repo1 (lang=Rust) and devto (summary has Rust)
    }

    #[tokio::test]
    async fn test_subscriber_management() {
        let storage = SqliteStorage::in_memory().expect("in-memory db");
        storage.init().await.expect("init db");

        assert!(storage.add_subscriber(12345).await.unwrap());
        assert!(storage.add_subscriber(67890).await.unwrap());
        // duplicate subscribe
        assert!(!storage.add_subscriber(12345).await.unwrap());

        let subs = storage.get_subscribers().await.unwrap();
        assert_eq!(subs, vec![12345, 67890]);

        // unsubscribe
        assert!(storage.remove_subscriber(12345).await.unwrap());
        let subs_after = storage.get_subscribers().await.unwrap();
        assert_eq!(subs_after, vec![67890]);
    }
}
