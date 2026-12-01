use clap::{Parser, Subcommand, ValueEnum};
use std::sync::Arc;
use std::time::Duration;
use tracing::{error, info, warn, Level};
use tracing_subscriber::FmtSubscriber;

use tech_news_scraper::{
    bot::TelegramBotService,
    crawler::{
        feeds::FeedScraper,
        github::{GitHubTrendingScraper, TrendingSince},
        hackernews::{HackerNewsScraper, HnCategory},
    },
    export_items_to_json,
    sink::GoogleSheetSink,
    storage::{sqlite::SqliteStorage, Storage},
    AppConfig, CrawlerHttpClient, CrawlerManager, NewsItem, NewsSource,
};

#[derive(Parser, Debug)]
#[command(name = "tech-news-scraper")]
#[command(author = "Tech News Scraper Team")]
#[command(version = "0.1.0")]
#[command(
    about = "Async Tech News & GitHub Trending Aggregator with SQLite Storage & Telegram Bot in Rust",
    long_about = "A high-performance asynchronous tech news crawler, SQLite storage engine, and Telegram bot daemon running 24/7."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Execute a one-time crawl across news sources
    Crawl {
        /// Optional specific source to crawl (hn, github, techcrunch, devto, theverge)
        #[arg(short, long)]
        source: Option<SourceChoice>,

        /// Maximum items to fetch per source (default: 20)
        #[arg(short, long, default_value_t = 20)]
        limit: usize,

        /// Optional language filter for GitHub Trending (e.g. rust, python, typescript)
        #[arg(long)]
        language: Option<String>,

        /// Hacker News category: top, new, best
        #[arg(long, value_enum, default_value_t = HnChoice::Top)]
        hn_category: HnChoice,

        /// Automatically save crawled items into the SQLite database
        #[arg(long, default_value_t = false)]
        save: bool,

        /// Export crawled items to a specified JSON file
        #[arg(long)]
        export: Option<String>,

        /// Print full JSON output to stdout
        #[arg(long, default_value_t = false)]
        json: bool,
    },

    /// Run the 24/7 background worker daemon (periodic crawler + Telegram bot)
    Daemon {
        /// Override crawl interval in seconds (default from config/env: 1800s)
        #[arg(short, long)]
        interval: Option<u64>,

        /// Disable Telegram bot even if token is configured
        #[arg(long, default_value_t = false)]
        no_bot: bool,
    },

    /// Start the Telegram bot service in foreground
    Bot,

    /// Query and list stored news items from the SQLite database
    List {
        /// Optional source filter (hn, github, techcrunch, devto, theverge)
        #[arg(short, long)]
        source: Option<SourceChoice>,

        /// Maximum items to list (default: 20)
        #[arg(short, long, default_value_t = 20)]
        limit: usize,

        /// Output in JSON format
        #[arg(long, default_value_t = false)]
        json: bool,
    },

    /// Search stored news items by keyword in the SQLite database
    Search {
        /// Keyword to search in title, summary, or category/language
        keyword: String,

        /// Maximum items to return (default: 20)
        #[arg(short, long, default_value_t = 20)]
        limit: usize,

        /// Output in JSON format
        #[arg(long, default_value_t = false)]
        json: bool,
    },

    /// Export items from the SQLite database to a JSON file
    Export {
        /// Destination JSON file path
        #[arg(short, long, default_value = "tech_news_export.json")]
        output: String,
    },

    /// Push stored items to the configured Google Sheet (backfill / one-off sync)
    SyncSheet {
        /// Maximum number of stored items to push (default: 1000)
        #[arg(short, long, default_value_t = 1000)]
        limit: usize,
    },

    /// Display SQLite database statistics and subscriber count
    Stats,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum SourceChoice {
    Hn,
    Github,
    Techcrunch,
    Devto,
    Theverge,
}

impl From<SourceChoice> for NewsSource {
    fn from(choice: SourceChoice) -> Self {
        match choice {
            SourceChoice::Hn => NewsSource::HackerNews,
            SourceChoice::Github => NewsSource::GitHubTrending,
            SourceChoice::Techcrunch => NewsSource::TechCrunch,
            SourceChoice::Devto => NewsSource::DevTo,
            SourceChoice::Theverge => NewsSource::TheVerge,
        }
    }
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum HnChoice {
    Top,
    New,
    Best,
}

impl From<HnChoice> for HnCategory {
    fn from(choice: HnChoice) -> Self {
        match choice {
            HnChoice::Top => HnCategory::Top,
            HnChoice::New => HnCategory::New,
            HnChoice::Best => HnCategory::Best,
        }
    }
}

fn build_crawler_manager(
    config: &AppConfig,
    limit: usize,
    language: Option<String>,
    hn_category: HnCategory,
) -> tech_news_scraper::Result<CrawlerManager> {
    let client = Arc::new(CrawlerHttpClient::new(
        &config.user_agent,
        config.http_timeout,
    )?);
    let mut manager = CrawlerManager::new();

    // Register Hacker News
    let hn_scraper = HackerNewsScraper::new(Arc::clone(&client), limit).with_category(hn_category);
    manager.register(Arc::new(hn_scraper));

    // Register GitHub Trending
    let gh_scraper =
        GitHubTrendingScraper::new(Arc::clone(&client), language).with_since(TrendingSince::Daily);
    manager.register(Arc::new(gh_scraper));

    // Register Tech Feeds
    manager.register(Arc::new(
        FeedScraper::techcrunch(Arc::clone(&client)).with_limit(limit),
    ));
    manager.register(Arc::new(
        FeedScraper::devto(Arc::clone(&client)).with_limit(limit),
    ));
    manager.register(Arc::new(
        FeedScraper::theverge(Arc::clone(&client)).with_limit(limit),
    ));

    Ok(manager)
}

fn print_items_cli(items: &[NewsItem]) {
    println!("\n=== Kết Quả Tin Tức (Tổng số: {}) ===", items.len());
    for (idx, item) in items.iter().enumerate() {
        let score_str = item
            .score
            .map(|s| s.to_string())
            .unwrap_or_else(|| "-".to_string());
        let comments_str = item
            .comments
            .map(|c| c.to_string())
            .unwrap_or_else(|| "-".to_string());
        let author_str = item.author.as_deref().unwrap_or("unknown");
        let date_str = item
            .published_at
            .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "-".to_string());

        println!(
            "[{}] [{}] {}\n     Tác giả: {} | Điểm: {} | Bình luận: {} | Ngày: {}\n     URL: {}",
            idx + 1,
            item.source,
            item.title,
            author_str,
            score_str,
            comments_str,
            date_str,
            item.url
        );
        if let Some(summary) = &item.summary {
            if !summary.trim().is_empty() {
                let trimmed = summary.trim();
                let short_summary = if trimmed.chars().count() > 140 {
                    format!("{}...", trimmed.chars().take(140).collect::<String>())
                } else {
                    trimmed.to_string()
                };
                println!("     Tóm tắt: {}", short_summary);
            }
        }
        println!();
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize logging
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .finish();
    let _ = tracing::subscriber::set_global_default(subscriber);

    let config = AppConfig::from_env()?;
    let cli = Cli::parse();

    match cli.command {
        Commands::Crawl {
            source,
            limit,
            language,
            hn_category,
            save,
            export,
            json,
        } => {
            let manager = build_crawler_manager(&config, limit, language, hn_category.into())?;
            let items = match source {
                Some(choice) => {
                    let src: NewsSource = choice.into();
                    info!("Mục tiêu cào: {}", src);
                    manager.scrape_source(&src).await
                }
                None => {
                    info!("Mục tiêu cào: Tất cả các nguồn đã đăng ký");
                    manager.scrape_all().await
                }
            };

            if save {
                let storage = SqliteStorage::new(&config.database_path)?;
                storage.init().await?;
                let new_items = storage.insert_new(&items).await?;
                info!(
                    "Đã lưu {} mục tin tức mới vào SQLite ({})",
                    new_items.len(),
                    config.database_path
                );
            }

            // Google Sheets mirror: the whole crawl is offered to the sheet and the
            // Apps Script decides what is actually new (dedup by id), so this works
            // both with and without --save.
            if let Some(sink) = GoogleSheetSink::from_config(&config) {
                match sink.append(&items).await {
                    Ok(result) => info!(
                        "Đã đẩy {} dòng mới lên Google Sheet (bỏ qua {} dòng đã tồn tại).",
                        result.appended_ids.len(),
                        result.skipped
                    ),
                    Err(err) => warn!("Không đẩy được lên Google Sheet: {}", err),
                }
            }

            if let Some(export_path) = export {
                export_items_to_json(&items, &export_path)?;
                info!(
                    "Đã xuất {} mục tin tức ra file JSON: {}",
                    items.len(),
                    export_path
                );
            }

            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else {
                print_items_cli(&items);
            }
        }

        Commands::Daemon { interval, no_bot } => {
            info!("🚀 Khởi động Tech News Scraper 24/7 background worker daemon...");
            let crawl_interval = interval
                .map(Duration::from_secs)
                .unwrap_or(config.crawl_interval);
            info!("⏱ Chu kỳ cào tự động: {:?}", crawl_interval);

            // HTTP Health check server for cloud hosting (Render Free Web Service, Fly.io, Railway, etc.)
            if let Ok(port_str) = std::env::var("PORT") {
                if let Ok(port) = port_str.parse::<u16>() {
                    info!("🌐 Phát hiện biến PORT={}, khởi chạy HTTP Health Check server tại 0.0.0.0:{}", port, port);
                    tokio::spawn(async move {
                        if let Ok(listener) = tokio::net::TcpListener::bind(("0.0.0.0", port)).await
                        {
                            use tokio::io::AsyncWriteExt;
                            while let Ok((mut stream, _)) = listener.accept().await {
                                let body = "Tech News Scraper 24/7 Daemon is active and healthy!\n";
                                let response = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                    body.len(),
                                    body
                                );
                                let _ = stream.write_all(response.as_bytes()).await;
                                let _ = stream.flush().await;
                            }
                        }
                    });
                }
            }

            let storage = Arc::new(SqliteStorage::new(&config.database_path)?);
            storage.init().await?;

            let manager = Arc::new(build_crawler_manager(&config, 30, None, HnCategory::Top)?);

            // Optional Telegram Bot integration in daemon
            let bot_service = if !no_bot {
                if let Some(token) = &config.telegram_bot_token {
                    info!("🤖 Đang khởi động Telegram Bot daemon (long-polling)...");
                    let service = Arc::new(
                        TelegramBotService::new(token, Arc::clone(&storage))
                            .with_crawler(Arc::clone(&manager)),
                    );

                    let service_poll = Arc::clone(&service);
                    tokio::spawn(async move {
                        if let Err(err) = service_poll.run().await {
                            error!("Telegram bot long-polling gặp sự cố: {:?}", err);
                        }
                    });

                    Some(service)
                } else {
                    warn!("TELEGRAM_BOT_TOKEN chưa được cấu hình. Daemon sẽ chạy không có Telegram Bot.");
                    None
                }
            } else {
                info!("Telegram Bot đã bị tắt theo tùy chọn --no-bot.");
                None
            };

            info!("✅ 24/7 Daemon đã sẵn sàng hoạt động. Nhấn Ctrl+C để dừng.");

            // Optional Google Sheets mirror. It is resolved once at startup so a
            // malformed URL does not abort every cycle.
            let sheet_sink = GoogleSheetSink::from_config(&config);
            if sheet_sink.is_some() {
                info!("📊 Đã bật Google Sheet sink: tin mới sẽ được đẩy lên bảng tính.");
            }

            loop {
                info!("🔄 [Daemon] Bắt đầu chu kỳ cào tin tức tự động...");
                let items = manager.scrape_all().await;
                info!(
                    "📥 [Daemon] Đã cào được {} tin tức từ tất cả các nguồn.",
                    items.len()
                );

                match storage.insert_new(&items).await {
                    Ok(new_items) => {
                        info!(
                            "💾 [Daemon] Đã lưu thành công {} tin tức mới vào cơ sở dữ liệu.",
                            new_items.len()
                        );

                        // On hosts with an ephemeral disk (Render Free) the SQLite file is
                        // wiped on every redeploy, so the local database alone would report
                        // all items as "new" again. The sheet is durable, therefore it is the
                        // sheet's answer that decides what is genuinely new.
                        let mut delivered: Vec<NewsItem> = new_items.clone();
                        if let Some(sink) = &sheet_sink {
                            match sink.append(&new_items).await {
                                Ok(result) => {
                                    info!(
                                        "📊 [Daemon] Đã đẩy {} dòng mới lên Google Sheet (bỏ qua {} dòng đã tồn tại).",
                                        result.appended_ids.len(),
                                        result.skipped
                                    );
                                    delivered = GoogleSheetSink::filter_appended(
                                        &new_items,
                                        &result.appended_ids,
                                    )
                                    .into_iter()
                                    .cloned()
                                    .collect();
                                }
                                Err(err) => {
                                    warn!(
                                        "⚠️ [Daemon] Không đẩy được lên Google Sheet, dùng dữ liệu SQLite: {}",
                                        err
                                    );
                                }
                            }
                        }

                        // Broadcast notification if genuinely new items were detected
                        if !delivered.is_empty() {
                            if let Some(bot) = &bot_service {
                                let mut subscribers =
                                    storage.get_subscribers().await.unwrap_or_default();

                                // Include configured TELEGRAM_CHAT_ID if provided
                                if let Some(chat_id_str) = &config.telegram_chat_id {
                                    if let Ok(env_chat_id) = chat_id_str.parse::<i64>() {
                                        if !subscribers.contains(&env_chat_id) {
                                            subscribers.push(env_chat_id);
                                        }
                                    }
                                }

                                if !subscribers.is_empty() {
                                    let digest: Vec<NewsItem> =
                                        delivered.iter().take(5).cloned().collect();
                                    let sent =
                                        bot.broadcast_notification(&subscribers, &digest).await;
                                    info!(
                                        "📢 [Daemon] Đã gửi thông báo tin mới tới {} chats.",
                                        sent
                                    );
                                }
                            }
                        }
                    }
                    Err(err) => {
                        error!("❌ [Daemon] Lỗi khi lưu tin tức vào database: {:?}", err);
                    }
                }

                info!(
                    "😴 [Daemon] Nghỉ {:?} cho đến chu kỳ cào tiếp theo...",
                    crawl_interval
                );

                tokio::select! {
                    _ = tokio::time::sleep(crawl_interval) => {},
                    _ = tokio::signal::ctrl_c() => {
                        info!("🛑 Nhận tín hiệu dừng (Ctrl+C). Đang tắt daemon an toàn...");
                        break;
                    }
                }
            }
        }

        Commands::Bot => {
            info!("🤖 Bắt đầu khởi động Telegram Bot...");
            let storage = Arc::new(SqliteStorage::new(&config.database_path)?);
            storage.init().await?;

            let manager = Arc::new(build_crawler_manager(&config, 20, None, HnCategory::Top)?);

            if let Some(token) = &config.telegram_bot_token {
                let bot_service = TelegramBotService::new(token, Arc::clone(&storage))
                    .with_crawler(Arc::clone(&manager));
                bot_service.run().await?;
            } else {
                error!("❌ TELEGRAM_BOT_TOKEN chưa được thiết lập! Vui lòng đặt trong .env hoặc biến môi trường.");
                println!(
                    "Hướng dẫn: Tạo file .env và thêm TELEGRAM_BOT_TOKEN=your_token_from_botfather"
                );
            }
        }

        Commands::List {
            source,
            limit,
            json,
        } => {
            let storage = SqliteStorage::new(&config.database_path)?;
            storage.init().await?;

            let items = match source {
                Some(choice) => {
                    let src: NewsSource = choice.into();
                    storage.get_by_source(&src, limit).await?
                }
                None => storage.get_latest(limit).await?,
            };

            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else {
                print_items_cli(&items);
            }
        }

        Commands::Search {
            keyword,
            limit,
            json,
        } => {
            let storage = SqliteStorage::new(&config.database_path)?;
            storage.init().await?;

            let items = storage.search(&keyword, limit).await?;

            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else {
                println!("\n🔍 Kết quả tìm kiếm cho từ khóa: \"{}\"", keyword);
                print_items_cli(&items);
            }
        }

        Commands::Export { output } => {
            let storage = SqliteStorage::new(&config.database_path)?;
            storage.init().await?;

            let count = storage.export_to_json(&output).await?;
            info!(
                "✅ Đã xuất thành công {} tin tức ra file: {}",
                count, output
            );
        }

        Commands::SyncSheet { limit } => {
            let Some(sink) = GoogleSheetSink::from_config(&config) else {
                anyhow::bail!(
                    "GOOGLE_SHEET_WEBHOOK_URL chưa được thiết lập. Xem hướng dẫn trong README.md (mục Google Sheets)."
                );
            };

            let storage = SqliteStorage::new(&config.database_path)?;
            storage.init().await?;
            let items = storage.get_latest(limit).await?;

            if items.is_empty() {
                println!(
                    "⚠️  Không có mục nào trong SQLite ({}). Hãy chạy `crawl --save` trước.",
                    config.database_path
                );
                return Ok(());
            }

            info!(
                "📊 Đang đẩy {} mục tin tức lên Google Sheet...",
                items.len()
            );
            let result = sink.append(&items).await?;

            println!("\n==============================================");
            println!("        ĐỒNG BỘ GOOGLE SHEETS                  ");
            println!("==============================================");
            println!("📤 Số dòng gửi đi:       {}", result.total);
            println!("✅ Số dòng thêm mới:     {}", result.appended_ids.len());
            println!("⏭  Số dòng đã tồn tại:   {}", result.skipped);
            println!("==============================================\n");
        }

        Commands::Stats => {
            let storage = SqliteStorage::new(&config.database_path)?;
            storage.init().await?;

            let total = storage.count_items().await?;
            let hn = storage
                .count_items_by_source(&NewsSource::HackerNews)
                .await?;
            let github = storage
                .count_items_by_source(&NewsSource::GitHubTrending)
                .await?;
            let tc = storage
                .count_items_by_source(&NewsSource::TechCrunch)
                .await?;
            let dt = storage.count_items_by_source(&NewsSource::DevTo).await?;
            let tv = storage.count_items_by_source(&NewsSource::TheVerge).await?;
            let subscribers = storage.get_subscribers().await?.len();

            println!("\n==============================================");
            println!("       THỐNG KÊ KHO DỮ LIỆU TECH NEWS         ");
            println!("==============================================");
            println!("📚 Tổng số tin tức đã lưu: {}", total);
            println!("   • 🔶 Hacker News:        {}", hn);
            println!("   • 🐙 GitHub Trending:    {}", github);
            println!("   • 📰 TechCrunch:          {}", tc);
            println!("   • 💻 Dev.to:              {}", dt);
            println!("   • ⚡ The Verge:           {}", tv);
            println!("----------------------------------------------");
            println!("👥 Số người nhận tin (Subscribers): {}", subscribers);
            println!("💾 Đường dẫn database: {}", config.database_path);
            println!("==============================================\n");
        }
    }

    Ok(())
}
