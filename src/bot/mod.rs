pub mod formatter;

use std::sync::Arc;
use teloxide::prelude::*;
use teloxide::utils::command::BotCommands;
use tracing::{info, warn};

use crate::crawler::CrawlerManager;
use crate::error::Result;
use crate::models::{NewsItem, NewsSource};
use crate::storage::{SqliteStorage, Storage};

pub use formatter::*;

/// Telegram link preview options with the preview disabled.
///
/// The `disable_web_page_preview` setter no longer exists on `SendMessage` in
/// teloxide-core 0.10 (Bot API 7.x), so the same behaviour is expressed through
/// `link_preview_options`.
pub fn no_link_preview() -> teloxide::types::LinkPreviewOptions {
    teloxide::types::LinkPreviewOptions {
        is_disabled: true,
        url: None,
        prefer_small_media: false,
        prefer_large_media: false,
        show_above_text: false,
    }
}

/// Supported commands for the Telegram Bot
// `unreachable_code` is a known artifact of the teloxide `BotCommands` derive macro, not a bug here.
#[allow(unreachable_code)]
#[derive(BotCommands, Clone, Debug, PartialEq)]
#[command(rename_rule = "lowercase", description = "Những lệnh bot hỗ trợ:")]
pub enum BotCommand {
    #[command(description = "Hiển thị hướng dẫn và danh sách lệnh")]
    Help,
    #[command(description = "Bắt đầu tương tác với bot")]
    Start,
    #[command(description = "Lấy tin tức công nghệ mới nhất")]
    Latest,
    #[command(description = "Lấy tin tức nổi bật từ Hacker News")]
    Hn,
    #[command(description = "Lấy repositories đang thịnh hành trên GitHub")]
    Github,
    #[command(description = "Lấy tin tức từ TechCrunch, Dev.to, The Verge")]
    News,
    #[command(description = "Tìm kiếm tin tức: /search <từ khóa>")]
    Search(String),
    #[command(description = "Đăng ký nhận thông báo tin tức mới định kỳ")]
    Subscribe,
    #[command(description = "Hủy đăng ký nhận thông báo tin tức")]
    Unsubscribe,
    #[command(description = "Thống kê dữ liệu tin tức trong database")]
    Stats,
}

/// Service managing the Telegram Bot long-polling daemon and notification dispatches
pub struct TelegramBotService {
    bot: Bot,
    storage: Arc<SqliteStorage>,
    manager: Option<Arc<CrawlerManager>>,
}

impl TelegramBotService {
    /// Create a new Telegram bot service with the specified API token and SQLite storage
    pub fn new(token: impl Into<String>, storage: Arc<SqliteStorage>) -> Self {
        let bot = Bot::new(token.into());
        Self {
            bot,
            storage,
            manager: None,
        }
    }

    /// Provide an optional CrawlerManager for on-demand crawling when local cache is empty
    pub fn with_crawler(mut self, manager: Arc<CrawlerManager>) -> Self {
        self.manager = Some(manager);
        self
    }

    /// Get reference to the underlying Teloxide Bot client
    pub fn bot(&self) -> &Bot {
        &self.bot
    }

    /// Start the long-polling command listener
    pub async fn run(&self) -> Result<()> {
        info!("Starting Telegram Bot service with long-polling daemon...");
        let bot = self.bot.clone();
        let storage = Arc::clone(&self.storage);
        let manager = self.manager.clone();

        BotCommand::repl(bot, move |bot: Bot, msg: Message, cmd: BotCommand| {
            let storage = Arc::clone(&storage);
            let manager = manager.clone();
            async move { handle_command(bot, msg, cmd, storage, manager).await }
        })
        .await;

        Ok(())
    }

    /// Broadcast news notifications to multiple Telegram chat IDs
    pub async fn broadcast_notification(&self, chat_ids: &[i64], items: &[NewsItem]) -> usize {
        if items.is_empty() || chat_ids.is_empty() {
            return 0;
        }

        let header = format!(
            "🔔 <b>BẢN TIN CÔNG NGHỆ MỚI ({} tin mới):</b>\n\n",
            items.len()
        );
        let chunks = formatter::format_items_digest(&header, items);

        let mut sent = 0;
        for &chat_id in chat_ids {
            let recipient = teloxide::types::ChatId(chat_id);
            for chunk in &chunks {
                match self
                    .bot
                    .send_message(recipient, chunk)
                    .parse_mode(teloxide::types::ParseMode::Html)
                    .link_preview_options(no_link_preview())
                    .await
                {
                    Ok(_) => {
                        sent += 1;
                    }
                    Err(err) => {
                        warn!(
                            "Failed to deliver notification to chat {}: {:?}",
                            chat_id, err
                        );
                    }
                }
            }
        }
        sent
    }
}

/// Dispatcher handling commands received from Telegram users
pub async fn handle_command(
    bot: Bot,
    msg: Message,
    cmd: BotCommand,
    storage: Arc<SqliteStorage>,
    manager: Option<Arc<CrawlerManager>>,
) -> ResponseResult<()> {
    match cmd {
        BotCommand::Start => {
            let text = formatter::format_welcome_message();
            bot.send_message(msg.chat.id, text)
                .parse_mode(teloxide::types::ParseMode::Html)
                .link_preview_options(no_link_preview())
                .await?;
        }
        BotCommand::Help => {
            let text = formatter::format_help_message();
            bot.send_message(msg.chat.id, text)
                .parse_mode(teloxide::types::ParseMode::Html)
                .link_preview_options(no_link_preview())
                .await?;
        }
        BotCommand::Latest => {
            let mut items = storage.get_latest(10).await.unwrap_or_default();
            if items.is_empty() {
                if let Some(mgr) = &manager {
                    let _ = bot
                        .send_message(msg.chat.id, "🔄 <i>Đang đồng bộ dữ liệu mới nhất...</i>")
                        .parse_mode(teloxide::types::ParseMode::Html)
                        .await;
                    let fresh_items = mgr.scrape_all().await;
                    let _ = storage.save_batch(&fresh_items).await;
                    items = storage.get_latest(10).await.unwrap_or_default();
                }
            }
            let header = "🌟 <b>TIN TỨC CÔNG NGHỆ MỚI NHẤT:</b>\n\n";
            let chunks = formatter::format_items_digest(header, &items);
            for chunk in chunks {
                bot.send_message(msg.chat.id, chunk)
                    .parse_mode(teloxide::types::ParseMode::Html)
                    .link_preview_options(no_link_preview())
                    .await?;
            }
        }
        BotCommand::Hn => {
            let mut items = storage
                .get_by_source(&NewsSource::HackerNews, 10)
                .await
                .unwrap_or_default();
            if items.is_empty() {
                if let Some(mgr) = &manager {
                    let _ = bot
                        .send_message(msg.chat.id, "🔄 <i>Đang cào dữ liệu từ Hacker News...</i>")
                        .parse_mode(teloxide::types::ParseMode::Html)
                        .await;
                    let fresh_items = mgr.scrape_source(&NewsSource::HackerNews).await;
                    let _ = storage.save_batch(&fresh_items).await;
                    items = storage
                        .get_by_source(&NewsSource::HackerNews, 10)
                        .await
                        .unwrap_or_default();
                }
            }
            let header = "🔶 <b>TOP THẢO LUẬN HACKER NEWS:</b>\n\n";
            let chunks = formatter::format_items_digest(header, &items);
            for chunk in chunks {
                bot.send_message(msg.chat.id, chunk)
                    .parse_mode(teloxide::types::ParseMode::Html)
                    .link_preview_options(no_link_preview())
                    .await?;
            }
        }
        BotCommand::Github => {
            let mut items = storage
                .get_by_source(&NewsSource::GitHubTrending, 10)
                .await
                .unwrap_or_default();
            if items.is_empty() {
                if let Some(mgr) = &manager {
                    let _ = bot
                        .send_message(
                            msg.chat.id,
                            "🔄 <i>Đang cào GitHub Trending repositories...</i>",
                        )
                        .parse_mode(teloxide::types::ParseMode::Html)
                        .await;
                    let fresh_items = mgr.scrape_source(&NewsSource::GitHubTrending).await;
                    let _ = storage.save_batch(&fresh_items).await;
                    items = storage
                        .get_by_source(&NewsSource::GitHubTrending, 10)
                        .await
                        .unwrap_or_default();
                }
            }
            let header = "🐙 <b>GITHUB TRENDING REPOSITORIES:</b>\n\n";
            let chunks = formatter::format_items_digest(header, &items);
            for chunk in chunks {
                bot.send_message(msg.chat.id, chunk)
                    .parse_mode(teloxide::types::ParseMode::Html)
                    .link_preview_options(no_link_preview())
                    .await?;
            }
        }
        BotCommand::News => {
            let mut items = storage.get_news_feeds(10).await.unwrap_or_default();
            if items.is_empty() {
                if let Some(mgr) = &manager {
                    let _ = bot
                        .send_message(
                            msg.chat.id,
                            "🔄 <i>Đang cào tin từ TechCrunch, Dev.to, The Verge...</i>",
                        )
                        .parse_mode(teloxide::types::ParseMode::Html)
                        .await;
                    let tc = mgr.scrape_source(&NewsSource::TechCrunch).await;
                    let dt = mgr.scrape_source(&NewsSource::DevTo).await;
                    let tv = mgr.scrape_source(&NewsSource::TheVerge).await;
                    let mut combined = tc;
                    combined.extend(dt);
                    combined.extend(tv);
                    let _ = storage.save_batch(&combined).await;
                    items = storage.get_news_feeds(10).await.unwrap_or_default();
                }
            }
            let header = "📰 <b>TIN TỨC TECHCRUNCH / DEV.TO / THE VERGE:</b>\n\n";
            let chunks = formatter::format_items_digest(header, &items);
            for chunk in chunks {
                bot.send_message(msg.chat.id, chunk)
                    .parse_mode(teloxide::types::ParseMode::Html)
                    .link_preview_options(no_link_preview())
                    .await?;
            }
        }
        BotCommand::Search(keyword) => {
            let trimmed = keyword.trim();
            if trimmed.is_empty() {
                bot.send_message(
                    msg.chat.id,
                    "💡 <b>Hướng dẫn tìm kiếm:</b>\nVui lòng nhập từ khóa sau lệnh.\nVí dụ: <code>/search rust</code> hoặc <code>/search ai</code>",
                )
                .parse_mode(teloxide::types::ParseMode::Html)
                .await?;
            } else {
                let items = storage.search(trimmed, 10).await.unwrap_or_default();
                let header = format!(
                    "🔍 <b>KẾT QUẢ TÌM KIẾM CHO:</b> \"<i>{}</i>\"\n\n",
                    formatter::escape_html(trimmed)
                );
                let chunks = formatter::format_items_digest(&header, &items);
                for chunk in chunks {
                    bot.send_message(msg.chat.id, chunk)
                        .parse_mode(teloxide::types::ParseMode::Html)
                        .link_preview_options(no_link_preview())
                        .await?;
                }
            }
        }
        BotCommand::Subscribe => {
            let chat_id = msg.chat.id.0;
            match storage.add_subscriber(chat_id).await {
                Ok(true) => {
                    bot.send_message(
                        msg.chat.id,
                        "🎉 <b>Đăng ký thành công!</b>\n\nBạn sẽ tự động nhận được thông báo ngay khi hệ thống 24/7 cào được tin tức công nghệ mới.",
                    )
                    .parse_mode(teloxide::types::ParseMode::Html)
                    .await?;
                }
                Ok(false) => {
                    bot.send_message(
                        msg.chat.id,
                        "ℹ️ <b>Bạn đã đăng ký từ trước rồi!</b>\nHệ thống sẽ tiếp tục gửi tin tức mới đến bạn tự động.",
                    )
                    .parse_mode(teloxide::types::ParseMode::Html)
                    .await?;
                }
                Err(err) => {
                    bot.send_message(
                        msg.chat.id,
                        format!("❌ <i>Đã xảy ra lỗi khi đăng ký: {}</i>", err),
                    )
                    .parse_mode(teloxide::types::ParseMode::Html)
                    .await?;
                }
            }
        }
        BotCommand::Unsubscribe => {
            let chat_id = msg.chat.id.0;
            match storage.remove_subscriber(chat_id).await {
                Ok(true) => {
                    bot.send_message(
                        msg.chat.id,
                        "👋 <b>Đã hủy đăng ký nhận thông báo.</b>\nBạn có thể gõ /subscribe bất cứ lúc nào để đăng ký lại.",
                    )
                    .parse_mode(teloxide::types::ParseMode::Html)
                    .await?;
                }
                Ok(false) => {
                    bot.send_message(
                        msg.chat.id,
                        "ℹ️ Bạn hiện chưa đăng ký nhận thông báo. Gõ /subscribe nếu muốn bật nhận tin nhé!",
                    )
                    .parse_mode(teloxide::types::ParseMode::Html)
                    .await?;
                }
                Err(err) => {
                    bot.send_message(msg.chat.id, format!("❌ <i>Đã xảy ra lỗi: {}</i>", err))
                        .parse_mode(teloxide::types::ParseMode::Html)
                        .await?;
                }
            }
        }
        BotCommand::Stats => {
            let total = storage.count_items().await.unwrap_or(0);
            let hn = storage
                .count_items_by_source(&NewsSource::HackerNews)
                .await
                .unwrap_or(0);
            let gh = storage
                .count_items_by_source(&NewsSource::GitHubTrending)
                .await
                .unwrap_or(0);
            let tc = storage
                .count_items_by_source(&NewsSource::TechCrunch)
                .await
                .unwrap_or(0);
            let dt = storage
                .count_items_by_source(&NewsSource::DevTo)
                .await
                .unwrap_or(0);
            let tv = storage
                .count_items_by_source(&NewsSource::TheVerge)
                .await
                .unwrap_or(0);
            let subs = storage.get_subscribers().await.unwrap_or_default().len();

            let text = formatter::format_stats_message(total, hn, gh, tc + dt + tv, subs);
            bot.send_message(msg.chat.id, text)
                .parse_mode(teloxide::types::ParseMode::Html)
                .await?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bot_command_parsing() {
        assert_eq!(
            BotCommand::parse("/start", "bot").unwrap(),
            BotCommand::Start
        );
        assert_eq!(BotCommand::parse("/help", "bot").unwrap(), BotCommand::Help);
        assert_eq!(
            BotCommand::parse("/latest", "bot").unwrap(),
            BotCommand::Latest
        );
        assert_eq!(BotCommand::parse("/hn", "bot").unwrap(), BotCommand::Hn);
        assert_eq!(
            BotCommand::parse("/github", "bot").unwrap(),
            BotCommand::Github
        );
        assert_eq!(BotCommand::parse("/news", "bot").unwrap(), BotCommand::News);
        assert_eq!(
            BotCommand::parse("/search rust async", "bot").unwrap(),
            BotCommand::Search("rust async".to_string())
        );
        assert_eq!(
            BotCommand::parse("/subscribe", "bot").unwrap(),
            BotCommand::Subscribe
        );
        assert_eq!(
            BotCommand::parse("/unsubscribe", "bot").unwrap(),
            BotCommand::Unsubscribe
        );
        assert_eq!(
            BotCommand::parse("/stats", "bot").unwrap(),
            BotCommand::Stats
        );
    }
}
