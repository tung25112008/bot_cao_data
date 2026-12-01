use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Identifies the origin source of a scraped item
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewsSource {
    HackerNews,
    GitHubTrending,
    TechCrunch,
    DevTo,
    TheVerge,
    Custom(String),
}

impl NewsSource {
    pub fn as_str(&self) -> &str {
        match self {
            NewsSource::HackerNews => "Hacker News",
            NewsSource::GitHubTrending => "GitHub Trending",
            NewsSource::TechCrunch => "TechCrunch",
            NewsSource::DevTo => "Dev.to",
            NewsSource::TheVerge => "The Verge",
            NewsSource::Custom(s) => s.as_str(),
        }
    }

    pub fn code(&self) -> &str {
        match self {
            NewsSource::HackerNews => "hn",
            NewsSource::GitHubTrending => "github",
            NewsSource::TechCrunch => "techcrunch",
            NewsSource::DevTo => "devto",
            NewsSource::TheVerge => "theverge",
            NewsSource::Custom(s) => s.as_str(),
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code.trim().to_lowercase().as_str() {
            "hn" | "hackernews" | "hacker_news" => NewsSource::HackerNews,
            "github" | "githubtrending" | "github_trending" => NewsSource::GitHubTrending,
            "techcrunch" => NewsSource::TechCrunch,
            "devto" | "dev.to" => NewsSource::DevTo,
            "theverge" | "the_verge" => NewsSource::TheVerge,
            other => NewsSource::Custom(other.to_string()),
        }
    }
}

impl std::str::FromStr for NewsSource {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Ok(Self::from_code(s))
    }
}

impl std::fmt::Display for NewsSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Unified Item Schema representing a standardized tech news article or trending repository
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NewsItem {
    /// Unique identifier for deduplication (typically hash or source:id)
    pub id: String,

    /// Title of the news article or repository name
    pub title: String,

    /// Direct target URL
    pub url: String,

    /// Author or repository owner
    pub author: Option<String>,

    /// Upvotes, score, or GitHub stars count
    pub score: Option<i64>,

    /// Number of comments or discussions
    pub comments: Option<i64>,

    /// Publication timestamp in UTC
    pub published_at: Option<DateTime<Utc>>,

    /// Origin source
    pub source: NewsSource,

    /// Short summary, excerpt, or repository description
    pub summary: Option<String>,

    /// Optional category or programming language tag
    pub category_or_lang: Option<String>,

    /// Timestamp when this item was fetched and stored
    pub scraped_at: DateTime<Utc>,
}

impl NewsItem {
    /// Create a new NewsItem with automatically generated ID and current scraped_at timestamp
    pub fn new(title: impl Into<String>, url: impl Into<String>, source: NewsSource) -> Self {
        let title_str = title.into();
        let url_str = url.into();
        let id = Self::generate_id(&source, &url_str);

        Self {
            id,
            title: title_str,
            url: url_str,
            author: None,
            score: None,
            comments: None,
            published_at: None,
            source,
            summary: None,
            category_or_lang: None,
            scraped_at: Utc::now(),
        }
    }

    /// Generate a deterministic unique ID based on source and URL
    pub fn generate_id(source: &NewsSource, url: &str) -> String {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        source.code().hash(&mut hasher);
        url.trim().to_lowercase().hash(&mut hasher);
        format!("{}_{:016x}", source.code(), hasher.finish())
    }

    // Builder methods for fluent construction
    pub fn with_author(mut self, author: impl Into<String>) -> Self {
        self.author = Some(author.into());
        self
    }

    pub fn with_score(mut self, score: i64) -> Self {
        self.score = Some(score);
        self
    }

    pub fn with_comments(mut self, comments: i64) -> Self {
        self.comments = Some(comments);
        self
    }

    pub fn with_published_at(mut self, published_at: DateTime<Utc>) -> Self {
        self.published_at = Some(published_at);
        self
    }

    pub fn with_summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    pub fn with_category_or_lang(mut self, category_or_lang: impl Into<String>) -> Self {
        self.category_or_lang = Some(category_or_lang.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unified_item_creation_and_id_generation() {
        let item = NewsItem::new(
            "Rust 1.80 Released",
            "https://blog.rust-lang.org/2024/07/25/Rust-1.80.0.html",
            NewsSource::HackerNews,
        )
        .with_author("rustacean")
        .with_score(450)
        .with_comments(120)
        .with_summary("Highlights of Rust 1.80 include lazy lock in stdlib.")
        .with_category_or_lang("Rust");

        assert_eq!(item.title, "Rust 1.80 Released");
        assert_eq!(item.source, NewsSource::HackerNews);
        assert_eq!(item.score, Some(450));
        assert_eq!(item.comments, Some(120));
        assert!(item.id.starts_with("hn_"));
    }

    #[test]
    fn test_serde_json_serialization() {
        let item = NewsItem::new(
            "Show HN: Fast Web Crawler in Rust",
            "https://news.ycombinator.com/item?id=123456",
            NewsSource::HackerNews,
        );

        let json = serde_json::to_string(&item).expect("Failed to serialize");
        let deserialized: NewsItem = serde_json::from_str(&json).expect("Failed to deserialize");

        assert_eq!(item.id, deserialized.id);
        assert_eq!(item.title, deserialized.title);
        assert_eq!(item.url, deserialized.url);
        assert_eq!(item.source, deserialized.source);
    }

    #[test]
    fn test_news_source_conversion() {
        assert_eq!(NewsSource::from_code("hn"), NewsSource::HackerNews);
        assert_eq!(NewsSource::from_code("github"), NewsSource::GitHubTrending);
        assert_eq!(NewsSource::from_code("techcrunch"), NewsSource::TechCrunch);
        assert_eq!(NewsSource::from_code("devto"), NewsSource::DevTo);
        assert_eq!(NewsSource::from_code("theverge"), NewsSource::TheVerge);
        assert_eq!(
            NewsSource::from_code("custom_blog"),
            NewsSource::Custom("custom_blog".to_string())
        );

        let parsed: NewsSource = "hn".parse().unwrap();
        assert_eq!(parsed, NewsSource::HackerNews);
    }
}
