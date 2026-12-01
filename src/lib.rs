// `unreachable_code` is a known artifact of the teloxide `BotCommands` derive macro, not a bug in this crate.
#![allow(unreachable_code)]

pub mod bot;
pub mod config;
pub mod crawler;
pub mod error;
pub mod models;
pub mod sink;
pub mod storage;

pub use bot::{
    formatter::{
        escape_html, format_help_message, format_item_card, format_items_digest,
        format_source_badge, format_stats_message, format_welcome_message,
    },
    BotCommand, TelegramBotService,
};
pub use config::AppConfig;
pub use crawler::{
    client::CrawlerHttpClient,
    feeds::FeedScraper,
    github::{GitHubTrendingScraper, TrendingSince},
    hackernews::{HackerNewsScraper, HnCategory},
    CrawlerManager, Scraper,
};
pub use error::{AppError, Result};
pub use models::{NewsItem, NewsSource};
pub use sink::{GoogleSheetSink, SheetAppendResult, SheetRow};
pub use storage::{
    export_items_to_json, import_items_from_json, items_to_json_string, sqlite::SqliteStorage,
    Storage,
};
