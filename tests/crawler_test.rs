use async_trait::async_trait;
use chrono::Utc;
use std::sync::Arc;
use std::time::Duration;
use tech_news_scraper::{
    CrawlerHttpClient, CrawlerManager, FeedScraper, GitHubTrendingScraper, NewsItem, NewsSource,
    Result, Scraper,
};

struct TestScraper {
    name: &'static str,
    source: NewsSource,
    count: usize,
}

#[async_trait]
impl Scraper for TestScraper {
    fn name(&self) -> &str {
        self.name
    }

    fn source(&self) -> NewsSource {
        self.source.clone()
    }

    async fn scrape(&self) -> Result<Vec<NewsItem>> {
        let mut items = Vec::new();
        for i in 1..=self.count {
            let item = NewsItem::new(
                format!("{} Title {}", self.name, i),
                format!("https://example.com/{}/{}", self.source.code(), i),
                self.source(),
            )
            .with_score((i * 10) as i64)
            .with_comments(i as i64)
            .with_published_at(Utc::now());

            items.push(item);
        }
        Ok(items)
    }
}

#[tokio::test]
async fn test_multi_source_orchestration() {
    let mut manager = CrawlerManager::new();

    manager.register(Arc::new(TestScraper {
        name: "HN Test",
        source: NewsSource::HackerNews,
        count: 5,
    }));

    manager.register(Arc::new(TestScraper {
        name: "GitHub Test",
        source: NewsSource::GitHubTrending,
        count: 3,
    }));

    manager.register(Arc::new(TestScraper {
        name: "TechCrunch Test",
        source: NewsSource::TechCrunch,
        count: 4,
    }));

    let all_items = manager.scrape_all().await;
    assert_eq!(all_items.len(), 12);

    let hn_items = manager.scrape_source(&NewsSource::HackerNews).await;
    assert_eq!(hn_items.len(), 5);

    let gh_items = manager.scrape_source(&NewsSource::GitHubTrending).await;
    assert_eq!(gh_items.len(), 3);
}

#[test]
fn test_item_deduplication_hash() {
    let item1 = NewsItem::new(
        "Breaking News",
        "https://techcrunch.com/2024/01/01/article",
        NewsSource::TechCrunch,
    );
    let item2 = NewsItem::new(
        "Breaking News",
        "https://techcrunch.com/2024/01/01/article",
        NewsSource::TechCrunch,
    );

    assert_eq!(item1.id, item2.id);
}

#[test]
fn test_github_trending_html_parsing() {
    let client = Arc::new(CrawlerHttpClient::new("test-agent", Duration::from_secs(5)).unwrap());
    let scraper = GitHubTrendingScraper::new(client, Some("rust".to_string()));

    let sample_html = r#"
    <!DOCTYPE html>
    <html>
      <body>
        <div class="Box">
          <article class="Box-row">
            <h2>
              <a href="/tokio-rs/tokio">tokio-rs / tokio</a>
            </h2>
            <p>A runtime for writing reliable network applications with Rust.</p>
            <div>
              <span itemprop="programmingLanguage">Rust</span>
              <a href="/tokio-rs/tokio/stargazers">26,500</a>
              <a href="/tokio-rs/tokio/forks">2,400</a>
              <span class="d-inline-block float-sm-right">85 stars today</span>
            </div>
          </article>
        </div>
      </body>
    </html>
    "#;

    let items = scraper.parse_trending_html(sample_html);
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item.title, "tokio-rs/tokio");
    assert_eq!(item.url, "https://github.com/tokio-rs/tokio");
    assert_eq!(item.author, Some("tokio-rs".to_string()));
    assert_eq!(item.score, Some(26500));
    assert_eq!(item.comments, Some(2400));
    assert_eq!(item.category_or_lang, Some("Rust".to_string()));
    assert!(item.summary.as_ref().unwrap().contains("reliable network"));
}

#[test]
fn test_rss_feed_parsing() {
    let client = Arc::new(CrawlerHttpClient::new("test-agent", Duration::from_secs(5)).unwrap());
    let scraper = FeedScraper::techcrunch(client);

    let sample_rss = r#"<?xml version="1.0" encoding="UTF-8"?>
    <rss version="2.0">
      <channel>
        <title>TechCrunch</title>
        <link>https://techcrunch.com</link>
        <description>Startup and Technology News</description>
        <item>
          <title>AI startup raises $50M Series A</title>
          <link>https://techcrunch.com/2024/05/10/ai-startup-funding/</link>
          <author>john.doe@example.com (John Doe)</author>
          <pubDate>Fri, 10 May 2024 15:30:00 +0000</pubDate>
          <description><![CDATA[<p>The company plans to expand its GPU clusters.</p>]]></description>
          <category>Artificial Intelligence</category>
        </item>
      </channel>
    </rss>
    "#;

    let items = scraper.parse_feed(sample_rss).unwrap();
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item.title, "AI startup raises $50M Series A");
    assert_eq!(
        item.url,
        "https://techcrunch.com/2024/05/10/ai-startup-funding/"
    );
    assert_eq!(item.source, NewsSource::TechCrunch);
    assert_eq!(
        item.category_or_lang,
        Some("Artificial Intelligence".to_string())
    );
    assert_eq!(
        item.summary,
        Some("The company plans to expand its GPU clusters.".to_string())
    );
}

#[test]
fn test_atom_feed_parsing() {
    let client = Arc::new(CrawlerHttpClient::new("test-agent", Duration::from_secs(5)).unwrap());
    let scraper = FeedScraper::theverge(client);

    let sample_atom = r#"<?xml version="1.0" encoding="utf-8"?>
    <feed xmlns="http://www.w3.org/2005/Atom">
      <title>The Verge</title>
      <entry>
        <title>New Framework Laptop review</title>
        <link href="https://www.theverge.com/2024/5/12/framework-laptop-review" rel="alternate"/>
        <published>2024-05-12T10:00:00Z</published>
        <author><name>Alex Cranz</name></author>
        <summary>Modular, repairable, and surprisingly powerful.</summary>
        <category term="Tech Reviews"/>
      </entry>
    </feed>
    "#;

    let items = scraper.parse_feed(sample_atom).unwrap();
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item.title, "New Framework Laptop review");
    assert_eq!(
        item.url,
        "https://www.theverge.com/2024/5/12/framework-laptop-review"
    );
    assert_eq!(item.author, Some("Alex Cranz".to_string()));
    assert_eq!(item.source, NewsSource::TheVerge);
    assert_eq!(item.category_or_lang, Some("Tech Reviews".to_string()));
    assert_eq!(
        item.summary,
        Some("Modular, repairable, and surprisingly powerful.".to_string())
    );
}
