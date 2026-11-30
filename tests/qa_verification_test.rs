use std::sync::Arc;
use std::time::Duration;
use chrono::Utc;
use tech_news_scraper::{
    escape_html, format_help_message, format_item_card, format_items_digest,
    format_source_badge, format_stats_message, format_welcome_message,
    AppConfig, AppError, CrawlerHttpClient, FeedScraper, GitHubTrendingScraper,
    HackerNewsScraper, HnCategory, NewsItem, NewsSource, SqliteStorage, Storage,
};

#[test]
fn test_html_escape_security() {
    let unescaped = "<script>alert('test')</script> & <b>bold</b>";
    let escaped = escape_html(unescaped);
    assert_eq!(
        escaped,
        "&lt;script&gt;alert('test')&lt;/script&gt; &amp; &lt;b&gt;bold&lt;/b&gt;"
    );
    assert!(!escaped.contains('<'));
    assert!(!escaped.contains('>'));
}

#[test]
fn test_app_error_display() {
    let err_cfg = AppError::Config("Missing KEY".to_string());
    assert_eq!(err_cfg.to_string(), "Configuration error: Missing KEY");

    let err_feed = AppError::FeedParse("XML invalid tag".to_string());
    assert_eq!(err_feed.to_string(), "Feed XML parsing error: XML invalid tag");

    let err_storage = AppError::Storage("Disk full".to_string());
    assert_eq!(err_storage.to_string(), "Storage error: Disk full");

    let err_scraper = AppError::Scraper {
        source: "HN".to_string(),
        message: "Timeout".to_string(),
    };
    assert_eq!(err_scraper.to_string(), "Scraper error (HN): Timeout");
}

#[test]
fn test_news_item_builder_and_hash() {
    let item1 = NewsItem::new(
        "Rust 2024 Edition Released",
        "https://blog.rust-lang.org/2024/edition.html",
        NewsSource::HackerNews,
    )
    .with_author("Ferris")
    .with_score(1250)
    .with_comments(340)
    .with_published_at(Utc::now())
    .with_summary("Deep dive into Rust 2024 features and syntax improvements.")
    .with_category_or_lang("Rust");

    assert_eq!(item1.title, "Rust 2024 Edition Released");
    assert_eq!(item1.score, Some(1250));
    assert_eq!(item1.comments, Some(340));
    assert_eq!(item1.category_or_lang, Some("Rust".to_string()));

    let item2 = NewsItem::new(
        "Rust 2024 Edition Released",
        "https://blog.rust-lang.org/2024/edition.html",
        NewsSource::HackerNews,
    );

    // Hash deterministic deduplication
    assert_eq!(item1.id, item2.id);
}

#[tokio::test]
async fn test_sqlite_sql_injection_and_special_chars() {
    let storage = SqliteStorage::in_memory().expect("in-memory db");
    storage.init().await.expect("init db");

    let malicious_title = "Title with '; DROP TABLE news_items; -- and special chars: ' \" % _ < > &";
    let item = NewsItem::new(
        malicious_title,
        "https://example.com/test-injection",
        NewsSource::DevTo,
    )
    .with_summary("Summary containing unicode tiếng Việt có dấu: 🚀 Thử nghiệm thành công!");

    let saved = storage.save_item(&item).await.expect("save should succeed");
    assert!(saved);

    // Search with special SQL wildcards
    let search_res = storage.search("DROP TABLE", 10).await.expect("search");
    assert_eq!(search_res.len(), 1);
    assert_eq!(search_res[0].title, malicious_title);

    let search_vietnamese = storage.search("tiếng Việt", 10).await.expect("search vn");
    assert_eq!(search_vietnamese.len(), 1);

    // Table should still exist
    assert_eq!(storage.count_items().await.expect("count"), 1);
}

#[tokio::test]
async fn test_sqlite_concurrent_readers_and_writers() {
    let storage = Arc::new(SqliteStorage::in_memory().expect("in-memory db"));
    storage.init().await.expect("init db");

    let mut handles = Vec::new();

    // Spawn 10 concurrent writers
    for i in 0..10 {
        let storage_clone = Arc::clone(&storage);
        handles.push(tokio::spawn(async move {
            let item = NewsItem::new(
                format!("Concurrent Item {}", i),
                format!("https://example.com/item/{}", i),
                NewsSource::TechCrunch,
            )
            .with_score(i * 10);
            storage_clone.save_item(&item).await
        }));
    }

    for handle in handles {
        let res = handle.await.unwrap();
        assert!(res.is_ok());
    }

    assert_eq!(storage.count_items().await.unwrap(), 10);
}

#[test]
fn test_hn_category_properties() {
    assert_eq!(HnCategory::Top.endpoint(), "topstories.json");
    assert_eq!(HnCategory::New.endpoint(), "newstories.json");
    assert_eq!(HnCategory::Best.endpoint(), "beststories.json");

    assert_eq!(HnCategory::Top.label(), "Top Stories");
    assert_eq!(HnCategory::New.label(), "New Stories");
    assert_eq!(HnCategory::Best.label(), "Best Stories");
}

#[test]
fn test_github_url_builder() {
    let client = Arc::new(CrawlerHttpClient::new("test", Duration::from_secs(5)).unwrap());
    let scraper_all = GitHubTrendingScraper::new(Arc::clone(&client), None);
    assert_eq!(scraper_all.build_url(), "https://github.com/trending?since=daily");

    let scraper_rust = GitHubTrendingScraper::new(client, Some("rust".to_string()));
    assert_eq!(scraper_rust.build_url(), "https://github.com/trending/rust?since=daily");
}

#[test]
fn test_feed_scraper_malformed_xml_handling() {
    let client = Arc::new(CrawlerHttpClient::new("test", Duration::from_secs(5)).unwrap());
    let scraper = FeedScraper::techcrunch(client);

    let malformed_xml = "<invalid><unclosed_tag>";
    let result = scraper.parse_feed(malformed_xml);
    assert!(result.is_err(), "Malformed XML should gracefully return an Error instead of panicking");
}

#[test]
fn test_format_digest_empty_and_large() {
    // Empty list
    let empty: Vec<NewsItem> = Vec::new();
    let chunks = format_items_digest("Header", &empty);
    assert_eq!(chunks.len(), 1);
    assert!(chunks[0].contains("Chưa có tin tức"));

    // Multiple large items
    let large_items: Vec<NewsItem> = (0..50)
        .map(|i| {
            NewsItem::new(
                format!("Long Title {}", i),
                format!("https://news.ycombinator.com/item?id={}", i),
                NewsSource::HackerNews,
            )
            .with_summary("A".repeat(300))
        })
        .collect();

    let chunks = format_items_digest("<b>Digest:</b>\n\n", &large_items);
    assert!(chunks.len() > 1);
    for chunk in &chunks {
        assert!(chunk.len() <= 4096, "Each chunk must stay within Telegram's 4096 character limit");
    }
}
