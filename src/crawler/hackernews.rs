use async_trait::async_trait;
use chrono::DateTime;
use futures::future::join_all;
use serde::Deserialize;
use std::sync::Arc;
use tracing::{debug, info, warn};

use crate::crawler::client::CrawlerHttpClient;
use crate::crawler::Scraper;
use crate::error::{AppError, Result};
use crate::models::{NewsItem, NewsSource};

const HN_BASE_URL: &str = "https://hacker-news.firebaseio.com/v0";

/// Category of Hacker News stories to fetch
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HnCategory {
    Top,
    New,
    Best,
}

impl HnCategory {
    pub fn endpoint(&self) -> &str {
        match self {
            HnCategory::Top => "topstories.json",
            HnCategory::New => "newstories.json",
            HnCategory::Best => "beststories.json",
        }
    }

    pub fn label(&self) -> &str {
        match self {
            HnCategory::Top => "Top Stories",
            HnCategory::New => "New Stories",
            HnCategory::Best => "Best Stories",
        }
    }
}

/// Firebase JSON item schema for Hacker News
#[derive(Debug, Deserialize)]
pub struct HnItemRaw {
    pub id: i64,
    #[serde(default)]
    pub deleted: bool,
    #[serde(rename = "type")]
    pub item_type: Option<String>,
    pub by: Option<String>,
    pub time: Option<i64>,
    pub text: Option<String>,
    pub dead: Option<bool>,
    pub url: Option<String>,
    pub score: Option<i64>,
    pub title: Option<String>,
    pub descendants: Option<i64>,
}

pub struct HackerNewsScraper {
    client: Arc<CrawlerHttpClient>,
    category: HnCategory,
    limit: usize,
    concurrent_requests: usize,
}

impl HackerNewsScraper {
    pub fn new(client: Arc<CrawlerHttpClient>, limit: usize) -> Self {
        Self {
            client,
            category: HnCategory::Top,
            limit: limit.clamp(1, 100),
            concurrent_requests: 10,
        }
    }

    pub fn with_category(mut self, category: HnCategory) -> Self {
        self.category = category;
        self
    }

    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit.clamp(1, 100);
        self
    }

    /// Fetch a single story details by ID
    pub async fn fetch_item(&self, item_id: i64) -> Result<Option<NewsItem>> {
        let item_url = format!("{}/item/{}.json", HN_BASE_URL, item_id);
        let raw_item: Option<HnItemRaw> = match self.client.fetch_json(&item_url).await {
            Ok(item) => item,
            Err(e) => {
                debug!("Failed to fetch HN item {}: {:?}", item_id, e);
                return Ok(None);
            }
        };

        let raw = match raw_item {
            Some(r) => r,
            None => return Ok(None),
        };

        // Skip deleted or dead items
        if raw.deleted || raw.dead.unwrap_or(false) {
            return Ok(None);
        }

        // Only include stories or jobs
        if let Some(ref itype) = raw.item_type {
            if itype != "story" && itype != "job" {
                return Ok(None);
            }
        }

        let title = match raw.title {
            Some(t) if !t.trim().is_empty() => t,
            _ => return Ok(None),
        };

        // If URL is missing (e.g. Ask HN or internal discussion), link to the HN item thread
        let item_discussion_url = format!("https://news.ycombinator.com/item?id={}", raw.id);
        let final_url = raw.url.unwrap_or(item_discussion_url);

        let published_at = raw.time.and_then(|t| DateTime::from_timestamp(t, 0));

        let summary = raw.text.map(|txt| clean_hn_html(&txt));

        let mut item = NewsItem::new(title, final_url, NewsSource::HackerNews);
        if let Some(author) = raw.by {
            item = item.with_author(author);
        }
        if let Some(score) = raw.score {
            item = item.with_score(score);
        }
        if let Some(comments) = raw.descendants {
            item = item.with_comments(comments);
        }
        if let Some(pub_at) = published_at {
            item = item.with_published_at(pub_at);
        }
        if let Some(summ) = summary {
            if !summ.trim().is_empty() {
                item = item.with_summary(summ);
            }
        }
        item = item.with_category_or_lang(self.category.label());

        Ok(Some(item))
    }
}

/// Helper function to strip simple HTML tags from Ask HN descriptions
fn clean_hn_html(input: &str) -> String {
    let re = regex::Regex::new(r"<[^>]*>").unwrap();
    let text = re.replace_all(input, " ");
    let decoded = text
        .replace("&#x27;", "'")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#x2F;", "/");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[async_trait]
impl Scraper for HackerNewsScraper {
    fn name(&self) -> &str {
        match self.category {
            HnCategory::Top => "Hacker News (Top Stories)",
            HnCategory::New => "Hacker News (New Stories)",
            HnCategory::Best => "Hacker News (Best Stories)",
        }
    }

    fn source(&self) -> NewsSource {
        NewsSource::HackerNews
    }

    async fn scrape(&self) -> Result<Vec<NewsItem>> {
        let endpoint_url = format!("{}/{}", HN_BASE_URL, self.category.endpoint());
        info!(
            "Fetching HN IDs from: {} (limit: {})",
            endpoint_url, self.limit
        );

        let ids: Vec<i64> =
            self.client
                .fetch_json(&endpoint_url)
                .await
                .map_err(|e| AppError::Scraper {
                    scraper: "HackerNews".to_string(),
                    message: format!("Failed to fetch story IDs: {}", e),
                })?;

        let target_ids: Vec<i64> = ids.into_iter().take(self.limit).collect();
        info!(
            "Found {} story IDs. Fetching details concurrently...",
            target_ids.len()
        );

        let mut all_items = Vec::new();

        // Process in batches to limit peak concurrency
        for chunk in target_ids.chunks(self.concurrent_requests) {
            let futures = chunk.iter().map(|&id| self.fetch_item(id));
            let results = join_all(futures).await;

            for res in results {
                match res {
                    Ok(Some(item)) => all_items.push(item),
                    Ok(None) => {}
                    Err(e) => warn!("Error fetching HN story detail: {:?}", e),
                }
            }
        }

        info!(
            "Hacker News scraping completed: {} items collected.",
            all_items.len()
        );
        Ok(all_items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_hn_html() {
        let html = "<p>Hello world!&#x27;s &quot;Rust&quot; &amp; fast.</p>";
        let cleaned = clean_hn_html(html);
        assert_eq!(cleaned, "Hello world!'s \"Rust\" & fast.");
    }
}
