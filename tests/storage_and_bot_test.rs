use chrono::Utc;
use tech_news_scraper::{
    escape_html, export_items_to_json, format_help_message, format_item_card, format_items_digest,
    format_stats_message, format_welcome_message, import_items_from_json, items_to_json_string,
    BotCommand, NewsItem, NewsSource, SqliteStorage, Storage,
};
use teloxide::utils::command::BotCommands;

#[tokio::test]
async fn test_sqlite_storage_lifecycle_and_crud() {
    let storage = SqliteStorage::in_memory().expect("in-memory db");
    storage.init().await.expect("initialize schema");

    let item1 = NewsItem::new(
        "Announcing Rust 1.80.0",
        "https://blog.rust-lang.org/2024/07/25/Rust-1.80.0.html",
        NewsSource::HackerNews,
    )
    .with_author("rustacean")
    .with_score(620)
    .with_comments(180)
    .with_published_at(Utc::now())
    .with_summary("Highlights include standard library LazyLock and LazyCell.")
    .with_category_or_lang("Rust");

    // 1. Save single item
    let saved = storage.save_item(&item1).await.expect("save item");
    assert!(saved, "Item should be newly saved");

    // 2. Deduplication check
    let dup_saved = storage.save_item(&item1).await.expect("duplicate save");
    assert!(!dup_saved, "Duplicate item should not be inserted");

    // 3. Verify counts
    assert_eq!(storage.count_items().await.unwrap(), 1);
    assert_eq!(
        storage
            .count_items_by_source(&NewsSource::HackerNews)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        storage
            .count_items_by_source(&NewsSource::GitHubTrending)
            .await
            .unwrap(),
        0
    );

    // 4. Batch insertion
    let batch = vec![
        NewsItem::new(
            "tokio-rs/tokio",
            "https://github.com/tokio-rs/tokio",
            NewsSource::GitHubTrending,
        )
        .with_score(26500)
        .with_comments(2400)
        .with_category_or_lang("Rust")
        .with_summary("An asynchronous runtime for the Rust programming language."),
        NewsItem::new(
            "TechCrunch Disrupt 2024 Agenda Announced",
            "https://techcrunch.com/2024/08/disrupt",
            NewsSource::TechCrunch,
        )
        .with_author("TechCrunch Staff")
        .with_summary("Startup battlefield and keynotes on artificial intelligence."),
        NewsItem::new(
            "Building high performance microservices in Rust",
            "https://dev.to/author/rust-microservices",
            NewsSource::DevTo,
        )
        .with_category_or_lang("Architecture")
        .with_summary("A deep dive into Tokio and Axum frameworks."),
    ];

    let inserted_count = storage.save_batch(&batch).await.expect("save batch");
    assert_eq!(inserted_count, 3);
    assert_eq!(storage.count_items().await.unwrap(), 4);

    // 5. Query latest
    let latest = storage.get_latest(2).await.expect("get latest 2");
    assert_eq!(latest.len(), 2);

    // 6. Query by source
    let gh_items = storage
        .get_by_source(&NewsSource::GitHubTrending, 10)
        .await
        .unwrap();
    assert_eq!(gh_items.len(), 1);
    assert_eq!(gh_items[0].title, "tokio-rs/tokio");

    // 7. Query news feeds (TechCrunch, Dev.to, The Verge)
    let feeds = storage.get_news_feeds(10).await.unwrap();
    assert_eq!(feeds.len(), 2);

    // 8. Search functionality
    let search_tokio = storage.search("tokio", 10).await.unwrap();
    assert_eq!(search_tokio.len(), 2); // GitHub repo & Dev.to post

    let search_ai = storage.search("artificial intelligence", 10).await.unwrap();
    assert_eq!(search_ai.len(), 1);
    assert_eq!(
        search_ai[0].title,
        "TechCrunch Disrupt 2024 Agenda Announced"
    );
}

#[tokio::test]
async fn test_subscriber_management_and_stats() {
    let storage = SqliteStorage::in_memory().expect("in-memory db");
    storage.init().await.expect("init db");

    let chat1 = 100001;
    let chat2 = 100002;

    // Add subscribers
    assert!(storage.add_subscriber(chat1).await.unwrap());
    assert!(storage.add_subscriber(chat2).await.unwrap());
    assert!(
        !storage.add_subscriber(chat1).await.unwrap(),
        "Duplicate should return false"
    );

    let subs = storage.get_subscribers().await.unwrap();
    assert_eq!(subs, vec![chat1, chat2]);

    // Remove subscriber
    assert!(storage.remove_subscriber(chat1).await.unwrap());
    assert!(
        !storage.remove_subscriber(chat1).await.unwrap(),
        "Non-existent should return false"
    );

    let subs_after = storage.get_subscribers().await.unwrap();
    assert_eq!(subs_after, vec![chat2]);
}

#[test]
fn test_json_export_and_import() {
    let items = vec![
        NewsItem::new("Item One", "https://example.com/1", NewsSource::HackerNews).with_score(150),
        NewsItem::new("Item Two", "https://example.com/2", NewsSource::TechCrunch)
            .with_summary("Summary of item two"),
    ];

    let json_str = items_to_json_string(&items, true).expect("serialize to json");
    assert!(json_str.contains("Item One"));
    assert!(json_str.contains("Item Two"));

    let temp_file = std::env::temp_dir().join("test_storage_export.json");
    export_items_to_json(&items, &temp_file).expect("export to file");

    let imported = import_items_from_json(&temp_file).expect("import from file");
    assert_eq!(imported.len(), 2);
    assert_eq!(imported[0].title, "Item One");
    assert_eq!(imported[1].title, "Item Two");

    let _ = std::fs::remove_file(temp_file);
}

#[test]
fn test_telegram_bot_command_parsing() {
    assert_eq!(
        BotCommand::parse("/start", "newsbot").unwrap(),
        BotCommand::Start
    );
    assert_eq!(
        BotCommand::parse("/help", "newsbot").unwrap(),
        BotCommand::Help
    );
    assert_eq!(
        BotCommand::parse("/latest", "newsbot").unwrap(),
        BotCommand::Latest
    );
    assert_eq!(BotCommand::parse("/hn", "newsbot").unwrap(), BotCommand::Hn);
    assert_eq!(
        BotCommand::parse("/github", "newsbot").unwrap(),
        BotCommand::Github
    );
    assert_eq!(
        BotCommand::parse("/news", "newsbot").unwrap(),
        BotCommand::News
    );
    assert_eq!(
        BotCommand::parse("/search rust", "newsbot").unwrap(),
        BotCommand::Search("rust".to_string())
    );
    assert_eq!(
        BotCommand::parse("/subscribe", "newsbot").unwrap(),
        BotCommand::Subscribe
    );
    assert_eq!(
        BotCommand::parse("/unsubscribe", "newsbot").unwrap(),
        BotCommand::Unsubscribe
    );
    assert_eq!(
        BotCommand::parse("/stats", "newsbot").unwrap(),
        BotCommand::Stats
    );
}

#[test]
fn test_telegram_message_formatting() {
    assert_eq!(
        escape_html("<script>alert('xss') & test</script>"),
        "&lt;script&gt;alert('xss') &amp; test&lt;/script&gt;"
    );

    let item = NewsItem::new(
        "OpenAI Announces GPT-5",
        "https://techcrunch.com/openai-gpt-5",
        NewsSource::TechCrunch,
    )
    .with_author("Reporter")
    .with_score(999)
    .with_summary("A major milestone in generative intelligence.");

    let card = format_item_card(&item, 1);
    assert!(card.contains("OpenAI Announces GPT-5"));
    assert!(card.contains("TechCrunch"));
    assert!(card.contains("⭐ 999"));
    assert!(card.contains("👤 Reporter"));
    assert!(card.contains("A major milestone"));

    let welcome = format_welcome_message();
    assert!(welcome.contains("/latest"));
    assert!(welcome.contains("/hn"));
    assert!(welcome.contains("/github"));
    assert!(welcome.contains("/news"));
    assert!(welcome.contains("/search"));
    assert!(welcome.contains("/subscribe"));

    let help = format_help_message();
    // Telegram is used in HTML parse mode, so the placeholder args are entity-escaped.
    assert!(help.contains("/search &lt;từ khóa&gt;"));

    let stats = format_stats_message(100, 30, 25, 45, 12);
    assert!(stats.contains("100"));
    assert!(stats.contains("12"));

    // Digest chunking test
    let items: Vec<NewsItem> = (1..=25)
        .map(|i| {
            NewsItem::new(
                format!("Article Title {}", i),
                format!("https://example.com/{}", i),
                NewsSource::DevTo,
            )
            .with_summary("Some long summary description for test purposes.".repeat(4))
        })
        .collect();

    let chunks = format_items_digest("<b>Top Digest:</b>\n\n", &items);
    for chunk in chunks {
        assert!(chunk.len() <= 4096);
    }
}
