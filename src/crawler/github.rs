use async_trait::async_trait;
use chrono::Utc;
use scraper::{Html, Selector};
use serde::Deserialize;
use std::sync::Arc;
use tracing::{error, info, warn};

use crate::crawler::client::CrawlerHttpClient;
use crate::crawler::Scraper;
use crate::error::{AppError, Result};
use crate::models::{NewsItem, NewsSource};

/// Trending frequency interval on GitHub
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrendingSince {
    Daily,
    Weekly,
    Monthly,
}

impl TrendingSince {
    pub fn as_query(&self) -> &str {
        match self {
            TrendingSince::Daily => "daily",
            TrendingSince::Weekly => "weekly",
            TrendingSince::Monthly => "monthly",
        }
    }
}

pub struct GitHubTrendingScraper {
    client: Arc<CrawlerHttpClient>,
    language: Option<String>,
    since: TrendingSince,
}

impl GitHubTrendingScraper {
    pub fn new(client: Arc<CrawlerHttpClient>, language: Option<String>) -> Self {
        Self {
            client,
            language,
            since: TrendingSince::Daily,
        }
    }

    pub fn with_since(mut self, since: TrendingSince) -> Self {
        self.since = since;
        self
    }

    /// Construct URL for HTML scraping: https://github.com/trending[/<lang>]?since=<daily|weekly|monthly>
    pub fn build_url(&self) -> String {
        let base = match &self.language {
            Some(lang) if !lang.trim().is_empty() => {
                format!("https://github.com/trending/{}", lang.trim().to_lowercase())
            }
            _ => "https://github.com/trending".to_string(),
        };
        format!("{}?since={}", base, self.since.as_query())
    }

    /// Parse HTML from GitHub Trending page
    pub fn parse_trending_html(&self, html_content: &str) -> Vec<NewsItem> {
        let document = Html::parse_document(html_content);
        let article_selector = match Selector::parse("article.Box-row") {
            Ok(s) => s,
            Err(e) => {
                error!("Failed to compile article selector: {:?}", e);
                return Vec::new();
            }
        };

        let title_selector = Selector::parse("h2 a").ok();
        let desc_selector = Selector::parse("p").ok();
        let lang_selector = Selector::parse("span[itemprop='programmingLanguage']").ok();
        let star_selector = Selector::parse("a[href$='/stargazers']").ok();
        let fork_selector = Selector::parse("a[href$='/forks']").ok();
        let period_star_selector = Selector::parse("span.d-inline-block.float-sm-right").ok();

        let mut items = Vec::new();

        for article in document.select(&article_selector) {
            // Title & relative URL
            let (repo_path, full_url) = if let Some(ref s) = title_selector {
                if let Some(link) = article.select(s).next() {
                    let path = link.text().collect::<Vec<_>>().join("");
                    let clean_path = path.split_whitespace().collect::<Vec<_>>().join("");
                    let href = link.value().attr("href").unwrap_or("").trim();
                    let url = if href.starts_with('/') {
                        format!("https://github.com{}", href)
                    } else {
                        format!("https://github.com/{}", clean_path)
                    };
                    (clean_path, url)
                } else {
                    continue;
                }
            } else {
                continue;
            };

            if repo_path.is_empty() {
                continue;
            }

            // Author / owner from repo_path "owner/repo"
            let author = repo_path.split('/').next().map(|s| s.to_string());

            // Summary / description
            let summary = desc_selector.as_ref().and_then(|s| {
                article
                    .select(s)
                    .next()
                    .map(|el| el.text().collect::<Vec<_>>().join(" ").trim().to_string())
            });

            // Programming language
            let language = lang_selector.as_ref().and_then(|s| {
                article
                    .select(s)
                    .next()
                    .map(|el| el.text().collect::<Vec<_>>().join(" ").trim().to_string())
            });

            // Stars
            let score = star_selector.as_ref().and_then(|s| {
                article.select(s).next().and_then(|el| {
                    let text = el.text().collect::<Vec<_>>().join("");
                    parse_metric_number(&text)
                })
            });

            // Forks / comments count
            let comments = fork_selector.as_ref().and_then(|s| {
                article.select(s).next().and_then(|el| {
                    let text = el.text().collect::<Vec<_>>().join("");
                    parse_metric_number(&text)
                })
            });

            // Stars in current period (appended to summary if available)
            let stars_period = period_star_selector.as_ref().and_then(|s| {
                article
                    .select(s)
                    .next()
                    .map(|el| el.text().collect::<Vec<_>>().join(" ").trim().to_string())
            });

            let final_summary = match (summary, stars_period) {
                (Some(desc), Some(period)) if !period.is_empty() => {
                    Some(format!("{} [{}]", desc, period))
                }
                (Some(desc), _) => Some(desc),
                (None, Some(period)) if !period.is_empty() => Some(format!("[{}]", period)),
                _ => None,
            };

            let mut item = NewsItem::new(repo_path, full_url, NewsSource::GitHubTrending);
            if let Some(a) = author {
                item = item.with_author(a);
            }
            if let Some(sc) = score {
                item = item.with_score(sc);
            }
            if let Some(c) = comments {
                item = item.with_comments(c);
            }
            if let Some(summ) = final_summary {
                item = item.with_summary(summ);
            }
            if let Some(lang) = language {
                item = item.with_category_or_lang(lang);
            }
            item = item.with_published_at(Utc::now());

            items.push(item);
        }

        items
    }

    /// Fallback to GitHub Search API if HTML scraping returns empty or fails
    async fn fetch_via_search_api(&self) -> Result<Vec<NewsItem>> {
        info!("Fetching trending repos via GitHub Search API fallback...");
        let lang_filter = match &self.language {
            Some(l) if !l.trim().is_empty() => format!("+language:{}", l.trim()),
            _ => "".to_string(),
        };

        // Repositories created or pushed recently with good star counts
        let query = format!("stars:>100{}", lang_filter);
        let api_url = format!(
            "https://api.github.com/search/repositories?q={}&sort=stars&order=desc&per_page=25",
            query
        );

        #[derive(Deserialize)]
        struct GitHubSearchResponse {
            items: Vec<GitHubRepoItem>,
        }

        #[derive(Deserialize)]
        struct GitHubOwner {
            login: String,
        }

        #[derive(Deserialize)]
        struct GitHubRepoItem {
            full_name: String,
            html_url: String,
            description: Option<String>,
            stargazers_count: i64,
            forks_count: i64,
            language: Option<String>,
            owner: Option<GitHubOwner>,
            updated_at: Option<String>,
        }

        let resp: GitHubSearchResponse = self.client.fetch_json(&api_url).await?;
        let mut items = Vec::new();

        for repo in resp.items {
            let mut item = NewsItem::new(repo.full_name, repo.html_url, NewsSource::GitHubTrending)
                .with_score(repo.stargazers_count)
                .with_comments(repo.forks_count);

            if let Some(desc) = repo.description {
                item = item.with_summary(desc);
            }
            if let Some(lang) = repo.language {
                item = item.with_category_or_lang(lang);
            }
            if let Some(owner) = repo.owner {
                item = item.with_author(owner.login);
            }
            if let Some(updated) = repo.updated_at {
                if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&updated) {
                    item = item.with_published_at(dt.with_timezone(&Utc));
                }
            }
            items.push(item);
        }

        Ok(items)
    }
}

/// Helper to parse numbers like "1,234", "12.5k", or "500" into i64
fn parse_metric_number(raw: &str) -> Option<i64> {
    let clean = raw.trim().replace(',', "");
    if clean.is_empty() {
        return None;
    }

    if clean.ends_with('k') || clean.ends_with('K') {
        let num_str = &clean[..clean.len() - 1];
        num_str.parse::<f64>().ok().map(|n| (n * 1000.0) as i64)
    } else {
        clean.parse::<i64>().ok()
    }
}

#[async_trait]
impl Scraper for GitHubTrendingScraper {
    fn name(&self) -> &str {
        match &self.language {
            Some(_lang) => "GitHub Trending (Language Scraper)",
            None => "GitHub Trending (All Languages)",
        }
    }

    fn source(&self) -> NewsSource {
        NewsSource::GitHubTrending
    }

    async fn scrape(&self) -> Result<Vec<NewsItem>> {
        let target_url = self.build_url();
        info!("Scraping GitHub Trending from HTML: {}", target_url);

        match self.client.fetch_text(&target_url).await {
            Ok(html) => {
                let items = self.parse_trending_html(&html);
                if !items.is_empty() {
                    info!(
                        "Successfully parsed {} trending repositories from GitHub HTML.",
                        items.len()
                    );
                    return Ok(items);
                }
                warn!("GitHub Trending HTML yielded 0 items, attempting GitHub Search API fallback...");
            }
            Err(err) => {
                warn!(
                    "Failed to fetch GitHub Trending HTML: {:?}. Attempting API fallback...",
                    err
                );
            }
        }

        // Fallback to Search API
        match self.fetch_via_search_api().await {
            Ok(items) => {
                info!(
                    "Successfully fetched {} repositories from GitHub Search API.",
                    items.len()
                );
                Ok(items)
            }
            Err(api_err) => Err(AppError::Scraper {
                scraper: "GitHub Trending".to_string(),
                message: format!("Both HTML scraping and API fallback failed: {}", api_err),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_metric_number() {
        assert_eq!(parse_metric_number(" 1,234 "), Some(1234));
        assert_eq!(parse_metric_number("12.5k"), Some(12500));
        assert_eq!(parse_metric_number("99"), Some(99));
        assert_eq!(parse_metric_number(""), None);
    }

    #[test]
    fn test_parse_trending_html_sample() {
        let html = r#"
        <div class="Box">
            <article class="Box-row">
                <h2>
                    <a href="/rust-lang/rust">
                        rust-lang / rust
                    </a>
                </h2>
                <p class="col-9">Empowering everyone to build reliable and efficient software.</p>
                <div>
                    <span itemprop="programmingLanguage">Rust</span>
                    <a href="/rust-lang/rust/stargazers">95,432</a>
                    <a href="/rust-lang/rust/forks">12,100</a>
                    <span class="d-inline-block float-sm-right">145 stars today</span>
                </div>
            </article>
        </div>
        "#;

        let client =
            Arc::new(CrawlerHttpClient::new("test", std::time::Duration::from_secs(5)).unwrap());
        let scraper = GitHubTrendingScraper::new(client, None);
        let items = scraper.parse_trending_html(html);

        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.title, "rust-lang/rust");
        assert_eq!(item.url, "https://github.com/rust-lang/rust");
        assert_eq!(item.author, Some("rust-lang".to_string()));
        assert_eq!(item.score, Some(95432));
        assert_eq!(item.comments, Some(12100));
        assert_eq!(item.category_or_lang, Some("Rust".to_string()));
        assert!(item
            .summary
            .as_ref()
            .unwrap()
            .contains("Empowering everyone"));
    }
}
