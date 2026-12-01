pub mod client;
pub mod feeds;
pub mod github;
pub mod hackernews;

use async_trait::async_trait;
use futures::future::join_all;
use std::collections::HashSet;
use std::sync::Arc;
use tracing::{error, info, warn};

use crate::error::Result;
use crate::models::{NewsItem, NewsSource};
pub use client::CrawlerHttpClient;
pub use feeds::FeedScraper;
pub use github::{GitHubTrendingScraper, TrendingSince};
pub use hackernews::{HackerNewsScraper, HnCategory};

/// Common async Scraper trait for all crawler modules
#[async_trait]
pub trait Scraper: Send + Sync {
    /// Human-readable scraper name
    fn name(&self) -> &str;

    /// The category/source produced by this scraper
    fn source(&self) -> NewsSource;

    /// Scrape and return a list of unified news items
    async fn scrape(&self) -> Result<Vec<NewsItem>>;
}

/// Crawler Manager responsible for orchestrating multi-source scraping
pub struct CrawlerManager {
    scrapers: Vec<Arc<dyn Scraper>>,
}

impl Default for CrawlerManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CrawlerManager {
    pub fn new() -> Self {
        Self {
            scrapers: Vec::new(),
        }
    }

    /// Register a scraper into the manager
    pub fn register(&mut self, scraper: Arc<dyn Scraper>) {
        info!(
            "Registering scraper: [{}] ({})",
            scraper.name(),
            scraper.source()
        );
        self.scrapers.push(scraper);
    }

    /// List all registered scrapers
    pub fn list_scrapers(&self) -> Vec<(&str, NewsSource)> {
        self.scrapers
            .iter()
            .map(|s| (s.name(), s.source()))
            .collect()
    }

    /// Run all scrapers concurrently and aggregate/deduplicate results
    pub async fn scrape_all(&self) -> Vec<NewsItem> {
        info!(
            "Starting concurrent crawl across {} scrapers...",
            self.scrapers.len()
        );

        let tasks: Vec<_> = self
            .scrapers
            .iter()
            .map(|scraper| {
                let s = Arc::clone(scraper);
                tokio::spawn(async move {
                    let name = s.name();
                    match s.scrape().await {
                        Ok(items) => {
                            info!(
                                "Scraper [{}] successfully collected {} items",
                                name,
                                items.len()
                            );
                            Ok(items)
                        }
                        Err(err) => {
                            error!("Scraper [{}] failed: {:?}", name, err);
                            Err((name.to_string(), err))
                        }
                    }
                })
            })
            .collect();

        let results = join_all(tasks).await;

        let mut aggregated_items = Vec::new();
        let mut seen_ids = HashSet::new();

        for res in results {
            match res {
                Ok(Ok(items)) => {
                    for item in items {
                        if seen_ids.insert(item.id.clone()) {
                            aggregated_items.push(item);
                        }
                    }
                }
                Ok(Err((name, err))) => {
                    warn!("Skipping items from failed scraper [{}]: {}", name, err);
                }
                Err(join_err) => {
                    error!("Scraper task panicked or was aborted: {}", join_err);
                }
            }
        }

        // Sort items by published_at (most recent first) or scraped_at as fallback
        aggregated_items.sort_by(|a, b| {
            b.published_at
                .or(Some(b.scraped_at))
                .cmp(&a.published_at.or(Some(a.scraped_at)))
        });

        info!(
            "Aggregation complete. Total unique items: {}",
            aggregated_items.len()
        );
        aggregated_items
    }

    /// Scrape from a specific news source
    pub async fn scrape_source(&self, source: &NewsSource) -> Vec<NewsItem> {
        let matching_scrapers: Vec<_> = self
            .scrapers
            .iter()
            .filter(|s| s.source() == *source)
            .cloned()
            .collect();

        if matching_scrapers.is_empty() {
            warn!("No scraper registered for source: {:?}", source);
            return Vec::new();
        }

        let tasks: Vec<_> = matching_scrapers
            .into_iter()
            .map(|s| tokio::spawn(async move { s.scrape().await }))
            .collect();

        let mut items = Vec::new();
        for res in join_all(tasks).await {
            if let Ok(Ok(sub_items)) = res {
                items.extend(sub_items);
            }
        }
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    struct MockScraper {
        source: NewsSource,
        name: &'static str,
    }

    #[async_trait]
    impl Scraper for MockScraper {
        fn name(&self) -> &str {
            self.name
        }

        fn source(&self) -> NewsSource {
            self.source.clone()
        }

        async fn scrape(&self) -> Result<Vec<NewsItem>> {
            let item = NewsItem::new("Mock Title", "https://example.com/test", self.source())
                .with_score(100)
                .with_published_at(Utc::now());
            Ok(vec![item])
        }
    }

    #[tokio::test]
    async fn test_crawler_manager_aggregation() {
        let mut manager = CrawlerManager::new();
        manager.register(Arc::new(MockScraper {
            source: NewsSource::HackerNews,
            name: "Mock HN",
        }));
        manager.register(Arc::new(MockScraper {
            source: NewsSource::GitHubTrending,
            name: "Mock GitHub",
        }));

        let items = manager.scrape_all().await;
        assert_eq!(items.len(), 2);
    }
}
