use crate::models::{NewsItem, NewsSource};

/// Escape special characters for Telegram HTML mode (<, >, &)
pub fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Return an emoji badge and formatted HTML name for each news source
pub fn format_source_badge(source: &NewsSource) -> &'static str {
    match source {
        NewsSource::HackerNews => "🔶 <b>Hacker News</b>",
        NewsSource::GitHubTrending => "🐙 <b>GitHub Trending</b>",
        NewsSource::TechCrunch => "📰 <b>TechCrunch</b>",
        NewsSource::DevTo => "💻 <b>Dev.to</b>",
        NewsSource::TheVerge => "⚡ <b>The Verge</b>",
        NewsSource::Custom(_) => "🌐 <b>Tech News</b>",
    }
}

/// Format a single NewsItem into a concise, readable HTML card
pub fn format_item_card(item: &NewsItem, idx: usize) -> String {
    let badge = format_source_badge(&item.source);
    let title_escaped = escape_html(&item.title);
    let url = &item.url;

    let mut meta_parts = Vec::new();
    if let Some(score) = item.score {
        if item.source == NewsSource::GitHubTrending {
            meta_parts.push(format!("⭐ {} stars", score));
        } else {
            meta_parts.push(format!("⭐ {}", score));
        }
    }
    if let Some(comments) = item.comments {
        if item.source == NewsSource::GitHubTrending {
            meta_parts.push(format!("🍴 {} forks", comments));
        } else {
            meta_parts.push(format!("💬 {}", comments));
        }
    }
    if let Some(author) = &item.author {
        meta_parts.push(format!("👤 {}", escape_html(author)));
    }
    if let Some(cat) = &item.category_or_lang {
        meta_parts.push(format!("🏷 {}", escape_html(cat)));
    }
    if let Some(published) = item.published_at {
        meta_parts.push(format!("📅 {}", published.format("%d/%m %H:%M")));
    }

    let meta_line = if meta_parts.is_empty() {
        String::new()
    } else {
        format!("\n   {}", meta_parts.join(" • "))
    };

    let summary_line = match &item.summary {
        Some(summary) if !summary.trim().is_empty() => {
            let trimmed = summary.trim();
            let truncated = if trimmed.chars().count() > 180 {
                format!("{}...", trimmed.chars().take(180).collect::<String>())
            } else {
                trimmed.to_string()
            };
            format!("\n   📝 <i>{}</i>", escape_html(&truncated))
        }
        _ => String::new(),
    };

    format!(
        "<b>{}. {}</b>\n🔗 <a href=\"{}\"><b>{}</b></a>{}{}\n\n",
        idx, badge, url, title_escaped, meta_line, summary_line
    )
}

/// Format multiple news items into message chunks (respecting Telegram's 4096 character limit)
pub fn format_items_digest(header: &str, items: &[NewsItem]) -> Vec<String> {
    if items.is_empty() {
        return vec![format!(
            "{}<i>Không có tin tức nào được tìm thấy.</i>",
            header
        )];
    }

    let mut chunks = Vec::new();
    let mut current_chunk = header.to_string();

    for (i, item) in items.iter().enumerate() {
        let card = format_item_card(item, i + 1);
        if current_chunk.len() + card.len() > 3800 {
            chunks.push(current_chunk);
            current_chunk = format!("{} (tiếp theo)\n\n{}", header.trim(), card);
        } else {
            current_chunk.push_str(&card);
        }
    }

    if !current_chunk.is_empty() {
        chunks.push(current_chunk);
    }

    chunks
}

/// Format the welcome message for /start
pub fn format_welcome_message() -> String {
    format!(
        "🤖 <b>Chào mừng bạn đến với Tech News Aggregator Bot!</b>\n\n\
        Bot tự động cào, tổng hợp và phân tích tin tức công nghệ nóng hổi 24/7 từ nhiều nguồn uy tín:\n\
        • 🔶 <b>Hacker News:</b> Tin tức công nghệ, khởi nghiệp và lập trình hàng đầu\n\
        • 🐙 <b>GitHub Trending:</b> Repositories và dự án mã nguồn mở thịnh hành\n\
        • 📰 <b>Tech Feeds:</b> Tin công nghệ từ TechCrunch, Dev.to và The Verge\n\n\
        📌 <b>Các lệnh nhanh:</b>\n\
        /latest - Xem tin tức tổng hợp mới nhất\n\
        /hn - Top tin tức nổi bật trên Hacker News\n\
        /github - Repositories trending trên GitHub\n\
        /news - Tin bài từ TechCrunch, Dev.to, The Verge\n\
        /search &lt;từ khóa&gt; - Tìm kiếm tin tức theo từ khóa\n\
        /subscribe - Đăng ký nhận thông báo tự động khi có tin mới\n\
        /unsubscribe - Hủy đăng ký nhận thông báo\n\
        /stats - Xem thống kê cơ sở dữ liệu tin tức\n\
        /help - Xem hướng dẫn chi tiết\n\n\
        <i>Gõ lệnh bất kỳ để trải nghiệm ngay!</i>"
    )
}

/// Format the help message for /help
pub fn format_help_message() -> String {
    format!(
        "📖 <b>HƯỚNG DẪN SỬ DỤNG TECH NEWS BOT:</b>\n\n\
        🔹 <b>/latest [số lượng]:</b> Lấy danh sách tin mới nhất tổng hợp từ tất cả các nguồn (mặc định 10 tin).\n\
        🔹 <b>/hn:</b> Lấy top tin tức thảo luận sôi nổi trên Hacker News.\n\
        🔹 <b>/github:</b> Lấy danh sách repositories đang đứng top trending trên GitHub hôm nay.\n\
        🔹 <b>/news:</b> Lấy tin tức tổng hợp từ TechCrunch, Dev.to và The Verge.\n\
        🔹 <b>/search &lt;từ khóa&gt;:</b> Tìm kiếm tin tức trong kho dữ liệu theo từ khóa (Ví dụ: <code>/search rust</code> hoặc <code>/search ai</code>).\n\
        🔹 <b>/subscribe:</b> Đăng ký nhận bản tin công nghệ tự động mỗi khi hệ thống cào được tin mới.\n\
        🔹 <b>/unsubscribe:</b> Ngừng nhận bản tin tự động.\n\
        🔹 <b>/stats:</b> Hiển thị tổng số tin tức đã thu thập và số lượng subscribers đang nhận tin.\n\n\
        <i>💡 Mẹo: Bạn có thể click trực tiếp vào tiêu đề bài viết để mở link gốc!</i>"
    )
}

/// Format database statistics message for /stats
pub fn format_stats_message(
    total: usize,
    hn: usize,
    github: usize,
    feeds: usize,
    subscribers: usize,
) -> String {
    format!(
        "📊 <b>THỐNG KÊ HỆ THỐNG TECH NEWS SCRAPER:</b>\n\n\
        📚 <b>Tổng số tin tức lưu trữ:</b> <code>{}</code>\n\
        • 🔶 Hacker News: <code>{}</code>\n\
        • 🐙 GitHub Trending: <code>{}</code>\n\
        • 📰 Tech Feeds (TechCrunch/Dev.to/The Verge): <code>{}</code>\n\n\
        👥 <b>Số người đăng ký nhận tin (Subscribers):</b> <code>{}</code>\n\
        ⚡ <b>Trạng thái daemon 24/7:</b> Đang hoạt động bình thường",
        total, hn, github, feeds, subscribers
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn test_escape_html() {
        assert_eq!(
            escape_html("Hello <world> & friends"),
            "Hello &lt;world&gt; &amp; friends"
        );
    }

    #[test]
    fn test_format_item_card() {
        let item = NewsItem::new(
            "Rust 1.80 & LazyLock",
            "https://blog.rust-lang.org",
            NewsSource::HackerNews,
        )
        .with_score(500)
        .with_comments(120)
        .with_author("rustacean")
        .with_published_at(Utc::now())
        .with_summary("Standard library now includes LazyLock & LazyCell.");

        let card = format_item_card(&item, 1);
        assert!(card.contains("Rust 1.80 &amp; LazyLock"));
        assert!(card.contains("Hacker News"));
        assert!(card.contains("⭐ 500"));
        assert!(card.contains("💬 120"));
        assert!(card.contains("👤 rustacean"));
        assert!(card.contains("LazyLock &amp; LazyCell"));
    }

    #[test]
    fn test_format_items_digest_empty() {
        let digest = format_items_digest("Header\n", &[]);
        assert_eq!(digest.len(), 1);
        assert!(digest[0].contains("Không có tin tức"));
    }

    #[test]
    fn test_format_items_digest_chunking() {
        let mut items = Vec::new();
        for i in 1..=30 {
            items.push(
                NewsItem::new(
                    format!(
                        "Very long title {} with additional technical explanations",
                        i
                    ),
                    format!("https://example.com/{}", i),
                    NewsSource::TechCrunch,
                )
                .with_summary("Detailed summary with long description of the event ".repeat(5)),
            );
        }

        let chunks = format_items_digest("<b>Top News:</b>\n\n", &items);
        assert!(chunks.len() >= 1);
        for chunk in &chunks {
            assert!(chunk.len() <= 4096);
        }
    }
}
