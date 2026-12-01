use crate::error::{AppError, Result};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, USER_AGENT};
use reqwest::Client;
use std::time::Duration;
use tracing::{debug, warn};

#[derive(Clone, Debug)]
pub struct CrawlerHttpClient {
    client: Client,
    max_retries: usize,
    base_backoff: Duration,
}

impl CrawlerHttpClient {
    pub fn new(user_agent: &str, timeout: Duration) -> Result<Self> {
        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            HeaderValue::from_str(user_agent).map_err(|e| AppError::Config(e.to_string()))?,
        );
        headers.insert(
            ACCEPT,
            HeaderValue::from_static(
                "text/html,application/xhtml+xml,application/xml,application/json;q=0.9,*/*;q=0.8",
            ),
        );

        let client = Client::builder()
            .default_headers(headers)
            .timeout(timeout)
            .pool_idle_timeout(Duration::from_secs(60))
            .pool_max_idle_per_host(10)
            .build()?;

        Ok(Self {
            client,
            max_retries: 3,
            base_backoff: Duration::from_millis(500),
        })
    }

    pub fn inner(&self) -> &Client {
        &self.client
    }

    /// Fetch URL content as text with retry and backoff
    pub async fn fetch_text(&self, url: &str) -> Result<String> {
        let mut attempt = 0;
        let mut delay = self.base_backoff;

        loop {
            attempt += 1;
            debug!(
                "Fetching URL [attempt {}/{}]: {}",
                attempt, self.max_retries, url
            );

            match self.client.get(url).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    if status.is_success() {
                        let text = resp.text().await?;
                        return Ok(text);
                    } else if status.is_server_error() && attempt < self.max_retries {
                        warn!(
                            "Server error {} fetching {}, retrying in {:?}...",
                            status, url, delay
                        );
                    } else {
                        return Err(AppError::Scraper {
                            scraper: url.to_string(),
                            message: format!("HTTP request failed with status {}", status),
                        });
                    }
                }
                Err(err) => {
                    if attempt >= self.max_retries {
                        return Err(AppError::Http(err));
                    }
                    warn!(
                        "Network error fetching {}: {}. Retrying in {:?}...",
                        url, err, delay
                    );
                }
            }

            tokio::time::sleep(delay).await;
            delay *= 2;
        }
    }

    /// Fetch JSON data from URL with retry
    pub async fn fetch_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T> {
        let text = self.fetch_text(url).await?;
        serde_json::from_str(&text).map_err(AppError::Serde)
    }
}
