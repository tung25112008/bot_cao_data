use async_trait::async_trait;
use chrono::{DateTime, Utc};
use quick_xml::events::Event;
use quick_xml::reader::Reader;
use regex::Regex;
use std::io::Cursor;
use std::sync::Arc;
use tracing::{debug, info, warn};

use crate::crawler::client::CrawlerHttpClient;
use crate::crawler::Scraper;
use crate::error::{AppError, Result};
use crate::models::{NewsItem, NewsSource};

pub struct FeedScraper {
    client: Arc<CrawlerHttpClient>,
    source: NewsSource,
    feed_url: String,
    scraper_name: String,
    limit: usize,
}

impl FeedScraper {
    pub fn new(
        client: Arc<CrawlerHttpClient>,
        source: NewsSource,
        feed_url: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        Self {
            client,
            source,
            feed_url: feed_url.into(),
            scraper_name: name.into(),
            limit: 30,
        }
    }

    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit.clamp(1, 100);
        self
    }

    pub fn techcrunch(client: Arc<CrawlerHttpClient>) -> Self {
        Self::new(
            client,
            NewsSource::TechCrunch,
            "https://techcrunch.com/feed/",
            "TechCrunch RSS Feed",
        )
    }

    pub fn devto(client: Arc<CrawlerHttpClient>) -> Self {
        Self::new(
            client,
            NewsSource::DevTo,
            "https://dev.to/feed",
            "Dev.to RSS Feed",
        )
    }

    pub fn theverge(client: Arc<CrawlerHttpClient>) -> Self {
        Self::new(
            client,
            NewsSource::TheVerge,
            "https://www.theverge.com/rss/index.xml",
            "The Verge Atom Feed",
        )
    }

    /// Parse feed XML string: auto-detects RSS 2.0 vs Atom 1.0
    pub fn parse_feed(&self, content: &str) -> Result<Vec<NewsItem>> {
        // Try parsing with RSS 2.0 first
        if let Ok(channel) = rss::Channel::read_from(Cursor::new(content.as_bytes())) {
            let mut items = Vec::new();
            for item in channel.items().iter().take(self.limit) {
                let title = match item.title() {
                    Some(t) if !t.trim().is_empty() => t.trim().to_string(),
                    _ => continue,
                };

                let url = match item.link() {
                    Some(l) if !l.trim().is_empty() => l.trim().to_string(),
                    _ => continue,
                };

                let author = item.author().map(|a| a.trim().to_string()).or_else(|| {
                    item.dublin_core_ext()
                        .and_then(|dc| dc.creators().first().cloned())
                });

                let published_at = item.pub_date().and_then(parse_date_flexible);

                let summary = item
                    .description()
                    .or_else(|| item.content())
                    .map(strip_html_and_truncate);

                let category = item
                    .categories()
                    .first()
                    .map(|c| c.name().trim().to_string());

                let mut news_item = NewsItem::new(title, url, self.source.clone());
                if let Some(a) = author {
                    news_item = news_item.with_author(a);
                }
                if let Some(dt) = published_at {
                    news_item = news_item.with_published_at(dt);
                }
                if let Some(s) = summary {
                    if !s.is_empty() {
                        news_item = news_item.with_summary(s);
                    }
                }
                if let Some(cat) = category {
                    news_item = news_item.with_category_or_lang(cat);
                }

                items.push(news_item);
            }

            if !items.is_empty() {
                debug!("Parsed {} items using RSS 2.0 parser.", items.len());
                return Ok(items);
            }
        }

        // If RSS parser yielded 0 or failed, parse as Atom 1.0
        self.parse_atom_xml(content)
    }

    /// Robust Atom 1.0 XML parser using quick-xml
    fn parse_atom_xml(&self, content: &str) -> Result<Vec<NewsItem>> {
        let mut reader = Reader::from_str(content);
        reader.config_mut().trim_text(true);

        let mut items = Vec::new();
        let mut in_entry = false;
        let mut current_tag = String::new();
        // Set once a plausible feed root element is seen, so that a document which
        // is not a feed at all can be reported instead of silently yielding 0 items.
        let mut root_seen = false;

        let mut title: Option<String> = None;
        let mut url: Option<String> = None;
        let mut author: Option<String> = None;
        let mut published: Option<DateTime<Utc>> = None;
        let mut summary: Option<String> = None;
        let mut category: Option<String> = None;

        let mut buf = Vec::new();

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    current_tag = tag_name.clone();

                    if matches!(tag_name.as_str(), "feed" | "rss" | "channel") {
                        root_seen = true;
                    }

                    if tag_name == "entry" {
                        in_entry = true;
                        title = None;
                        url = None;
                        author = None;
                        published = None;
                        summary = None;
                        category = None;
                    } else if in_entry && tag_name == "link" {
                        // Extract href attribute
                        for attr in e.attributes().flatten() {
                            let key = String::from_utf8_lossy(attr.key.as_ref());
                            if key == "href" {
                                let val = String::from_utf8_lossy(&attr.value).to_string();
                                if url.is_none() || !val.contains("comments") {
                                    url = Some(val);
                                }
                            }
                        }
                    } else if in_entry && tag_name == "category" {
                        for attr in e.attributes().flatten() {
                            let key = String::from_utf8_lossy(attr.key.as_ref());
                            if key == "term" || key == "label" {
                                category = Some(String::from_utf8_lossy(&attr.value).to_string());
                            }
                        }
                    }
                }
                Ok(Event::Empty(ref e)) => {
                    let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    if in_entry && tag_name == "link" {
                        for attr in e.attributes().flatten() {
                            let key = String::from_utf8_lossy(attr.key.as_ref());
                            if key == "href" {
                                let val = String::from_utf8_lossy(&attr.value).to_string();
                                url = Some(val);
                            }
                        }
                    } else if in_entry && tag_name == "category" && category.is_none() {
                        // Self-closing categories: <category scheme="..." term="Tech" />
                        for attr in e.attributes().flatten() {
                            let key = String::from_utf8_lossy(attr.key.as_ref());
                            if key == "term" || key == "label" {
                                category = Some(String::from_utf8_lossy(&attr.value).to_string());
                            }
                        }
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_entry {
                        let text = e.unescape().unwrap_or_default().to_string();
                        match current_tag.as_str() {
                            "title" if title.is_none() => title = Some(text),
                            "name" if author.is_none() => author = Some(text),
                            "published" | "updated" if published.is_none() => {
                                published = parse_date_flexible(&text);
                            }
                            "summary" | "content" if summary.is_none() => {
                                summary = Some(strip_html_and_truncate(&text));
                            }
                            _ => {}
                        }
                    }
                }
                Ok(Event::CData(ref e)) => {
                    if in_entry {
                        let text = String::from_utf8_lossy(e.as_ref()).to_string();
                        match current_tag.as_str() {
                            // Some feeds (e.g. The Verge) wrap the title in CDATA:
                            // <title type="html"><![CDATA[...]]></title>
                            "title" if title.is_none() => {
                                title = Some(unescape_entities(text.trim()));
                            }
                            "name" if author.is_none() => author = Some(text),
                            "summary" | "content" if summary.is_none() => {
                                summary = Some(strip_html_and_truncate(&text));
                            }
                            _ => {}
                        }
                    }
                }
                Ok(Event::End(ref e)) => {
                    let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    if tag_name == "entry" {
                        in_entry = false;
                        if let (Some(t), Some(u)) = (title.take(), url.take()) {
                            let mut item = NewsItem::new(t, u, self.source.clone());
                            if let Some(a) = author.take() {
                                item = item.with_author(a);
                            }
                            if let Some(p) = published.take() {
                                item = item.with_published_at(p);
                            }
                            if let Some(s) = summary.take() {
                                item = item.with_summary(s);
                            }
                            if let Some(c) = category.take() {
                                item = item.with_category_or_lang(c);
                            }
                            items.push(item);
                            if items.len() >= self.limit {
                                break;
                            }
                        }
                    }
                    current_tag.clear();
                }
                Ok(Event::Eof) => break,
                Err(err) => {
                    warn!("XML parsing warning for {}: {:?}", self.feed_url, err);
                    break;
                }
                // Comments, declarations, processing instructions and DOCTYPE
                // events carry no feed payload we care about.
                _ => {}
            }
            buf.clear();
        }

        if !root_seen {
            return Err(AppError::FeedParse(format!(
                "{} không trả về RSS/Atom hợp lệ (không tìm thấy thẻ <feed>/<rss>)",
                self.feed_url
            )));
        }

        debug!("Parsed {} items using Atom XML parser.", items.len());
        Ok(items)
    }
}

/// Parse RFC2822 or RFC3339 date strings
fn parse_date_flexible(raw: &str) -> Option<DateTime<Utc>> {
    let clean = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc2822(clean) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(clean) {
        return Some(dt.with_timezone(&Utc));
    }
    None
}

/// Strip HTML tags and entities, truncate to reasonable preview length
/// Decode the HTML entities that commonly appear in feed titles.
///
/// CDATA sections are taken verbatim by the XML parser, so entity references
/// inside them (`&amp;`, `&#8217;`, ...) must be resolved by hand.
fn unescape_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_html_and_truncate(input: &str) -> String {
    let re = Regex::new(r"<[^>]*>").unwrap();
    let stripped = re.replace_all(input, " ");
    let decoded = stripped
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">");

    let clean = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() > 300 {
        let truncated: String = clean.chars().take(297).collect();
        format!("{}...", truncated)
    } else {
        clean
    }
}

#[async_trait]
impl Scraper for FeedScraper {
    fn name(&self) -> &str {
        &self.scraper_name
    }

    fn source(&self) -> NewsSource {
        self.source.clone()
    }

    async fn scrape(&self) -> Result<Vec<NewsItem>> {
        info!("Fetching feed from {} ({})", self.feed_url, self.name());

        let xml_text =
            self.client
                .fetch_text(&self.feed_url)
                .await
                .map_err(|e| AppError::Scraper {
                    scraper: self.source.to_string(),
                    message: format!("HTTP fetch error for {}: {}", self.feed_url, e),
                })?;

        let items = self.parse_feed(&xml_text)?;
        info!(
            "Successfully extracted {} news items from {}",
            items.len(),
            self.name()
        );
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_date_flexible() {
        let rfc2822 = "Mon, 25 Mar 2024 14:30:00 +0000";
        assert!(parse_date_flexible(rfc2822).is_some());

        let rfc3339 = "2024-03-25T14:30:00Z";
        assert!(parse_date_flexible(rfc3339).is_some());
    }

    #[test]
    fn test_strip_html_and_truncate() {
        let html = "<p>This is a <b>bold</b> statement with <a href='#'>a link</a> &amp; special chars.</p>";
        let cleaned = strip_html_and_truncate(html);
        assert_eq!(
            cleaned,
            "This is a bold statement with a link & special chars."
        );
    }

    #[test]
    fn test_parse_atom_sample() {
        let atom_xml = r#"<?xml version="1.0" encoding="utf-8"?>
        <feed xmlns="http://www.w3.org/2005/Atom">
            <title>The Verge</title>
            <entry>
                <title>New AI Chip Announcement</title>
                <link href="https://www.theverge.com/2024/03/25/chip" rel="alternate"/>
                <published>2024-03-25T12:00:00Z</published>
                <author><name>Jane Doe</name></author>
                <summary>A detailed look into the new architecture.</summary>
                <category term="Tech"/>
            </entry>
        </feed>"#;

        let client =
            Arc::new(CrawlerHttpClient::new("test", std::time::Duration::from_secs(5)).unwrap());
        let scraper = FeedScraper::theverge(client);
        let items = scraper.parse_feed(atom_xml).unwrap();

        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.title, "New AI Chip Announcement");
        assert_eq!(item.url, "https://www.theverge.com/2024/03/25/chip");
        assert_eq!(item.author, Some("Jane Doe".to_string()));
        assert_eq!(item.source, NewsSource::TheVerge);
        assert_eq!(item.category_or_lang, Some("Tech".to_string()));
        assert_eq!(
            item.summary,
            Some("A detailed look into the new architecture.".to_string())
        );
    }

    /// Regression test: real Atom feeds (e.g. The Verge) put the title inside a
    /// CDATA section and use self-closing `<category ... />` elements, which the
    /// first implementation skipped entirely, yielding 0 items.
    #[test]
    fn test_parse_atom_with_cdata_title() {
        let atom_xml = r#"<?xml version="1.0" encoding="utf-8"?>
        <feed xmlns="http://www.w3.org/2005/Atom" xml:lang="en-US">
            <title type="text">The Verge</title>
            <entry>
                <author>
                    <name>Andrew J. Hawkins</name>
                </author>
                <title type="html"><![CDATA[This car really sucks &amp; more]]></title>
                <link rel="alternate" type="text/html" href="https://www.theverge.com/transportation/1046365/mcmurtry"/>
                <id>https://www.theverge.com/?p=1046365</id>
                <updated>2026-12-01T06:28:31-05:00</updated>
                <published>2026-12-01T07:00:00-05:00</published>
                <category scheme="https://www.theverge.com" term="Electric Cars" /><category scheme="https://www.theverge.com" term="Report" />
                <summary type="html"><![CDATA[Last month, Tesla unveiled <b>its</b> redesigned Roadster.]]></summary>
            </entry>
        </feed>"#;

        let client =
            Arc::new(CrawlerHttpClient::new("test", std::time::Duration::from_secs(5)).unwrap());
        let scraper = FeedScraper::theverge(client);
        let items = scraper.parse_feed(atom_xml).unwrap();

        assert_eq!(
            items.len(),
            1,
            "CDATA-titled Atom entry must not be dropped"
        );
        let item = &items[0];
        assert_eq!(item.title, "This car really sucks & more");
        assert_eq!(
            item.url,
            "https://www.theverge.com/transportation/1046365/mcmurtry"
        );
        assert_eq!(item.author, Some("Andrew J. Hawkins".to_string()));
        assert_eq!(item.source, NewsSource::TheVerge);
        assert_eq!(item.category_or_lang, Some("Electric Cars".to_string()));
        assert!(
            item.published_at.is_some(),
            "published date should be parsed"
        );
        let summary = item.summary.clone().unwrap_or_default();
        assert!(summary.contains("redesigned Roadster"));
        assert!(!summary.contains("<b>"), "summary HTML must be stripped");
    }
}
