//! End-to-end tests for the Google Sheets sink wire protocol.
//!
//! A tiny in-process HTTP server stands in for the Apps Script Web App, so these
//! tests verify the real request body and the real response parsing without any
//! network dependency or Google credentials.

use std::time::Duration;

use tech_news_scraper::{
    models::{NewsItem, NewsSource},
    sink::GoogleSheetSink,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn item(source: NewsSource, id: &str, title: &str) -> NewsItem {
    let mut news = NewsItem::new(title, format!("https://example.com/{}", id), source);
    news.id = id.to_string();
    news.score = Some(42);
    news
}

/// Read one complete HTTP/1.1 request (headers + body) from the socket.
async fn read_http_request(socket: &mut tokio::net::TcpStream) -> String {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];

    loop {
        let read = socket.read(&mut chunk).await.expect("read request");
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);

        if let Some(pos) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            let header_end = pos + 4;
            let headers = String::from_utf8_lossy(&buffer[..header_end]).to_lowercase();
            let content_length = headers
                .lines()
                .find_map(|line| {
                    line.strip_prefix("content-length:")
                        .map(|value| value.trim().parse::<usize>().unwrap_or(0))
                })
                .unwrap_or(0);

            if buffer.len() >= header_end + content_length {
                break;
            }
        }
    }

    String::from_utf8_lossy(&buffer).to_string()
}

async fn respond(mut socket: tokio::net::TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",
        status,
        body.len(),
        body
    );
    socket
        .write_all(response.as_bytes())
        .await
        .expect("write response");
    socket.flush().await.expect("flush response");
}

#[tokio::test]
async fn test_append_posts_rows_and_parses_appended_ids() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");

    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let request = read_http_request(&mut socket).await;
        respond(
            socket,
            "200 OK",
            r#"{"ok":true,"appended":["hn_aaa"],"skipped":1,"total":2}"#,
        )
        .await;
        request
    });

    let sink = GoogleSheetSink::new(
        format!("http://{}/exec", addr),
        Some("s3cret".to_string()),
        Duration::from_secs(10),
    )
    .expect("build sink");

    let items = vec![
        item(NewsSource::HackerNews, "hn_aaa", "First"),
        item(NewsSource::HackerNews, "hn_bbb", "Second"),
    ];

    let result = sink.append(&items).await.expect("append");

    assert_eq!(result.appended_ids, vec!["hn_aaa".to_string()]);
    assert_eq!(result.skipped, 1);
    assert_eq!(result.total, 2);
    assert!(!result.is_empty());

    let request = server.await.expect("server task");
    assert!(
        request.starts_with("POST /exec"),
        "request was: {}",
        request
    );
    assert!(request.contains("s3cret"), "shared secret missing");
    assert!(request.contains("hn_aaa") && request.contains("hn_bbb"));
    assert!(request.contains("\"rows\""));
}

#[tokio::test]
async fn test_filter_appended_matches_only_returned_ids() {
    let items = vec![
        item(NewsSource::DevTo, "devto_1", "One"),
        item(NewsSource::DevTo, "devto_2", "Two"),
        item(NewsSource::DevTo, "devto_3", "Three"),
    ];

    let kept =
        GoogleSheetSink::filter_appended(&items, &["devto_1".to_string(), "devto_3".to_string()]);

    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0].id, "devto_1");
    assert_eq!(kept[1].id, "devto_3");
}

#[tokio::test]
async fn test_append_surfaces_http_error_status() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");

    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let _ = read_http_request(&mut socket).await;
        respond(socket, "500 Internal Server Error", "boom").await;
    });

    let sink = GoogleSheetSink::new(
        format!("http://{}/exec", addr),
        None,
        Duration::from_secs(10),
    )
    .expect("build sink");

    let error = sink
        .append(&[item(NewsSource::HackerNews, "hn_x", "X")])
        .await
        .expect_err("HTTP 500 must fail");

    let message = error.to_string();
    assert!(message.contains("HTTP 500"), "message was: {}", message);
    server.await.expect("server task");
}

#[tokio::test]
async fn test_append_reports_html_login_page_as_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");

    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let _ = read_http_request(&mut socket).await;
        respond(
            socket,
            "200 OK",
            "<html><body>Sign in - Google Accounts</body></html>",
        )
        .await;
    });

    let sink = GoogleSheetSink::new(
        format!("http://{}/exec", addr),
        None,
        Duration::from_secs(10),
    )
    .expect("build sink");

    let error = sink
        .append(&[item(NewsSource::HackerNews, "hn_y", "Y")])
        .await
        .expect_err("HTML page must fail");

    let message = error.to_string();
    assert!(
        message.contains("JSON"),
        "expected a JSON hint in: {}",
        message
    );
    server.await.expect("server task");
}

#[tokio::test]
async fn test_append_with_empty_items_skips_network() {
    let sink = GoogleSheetSink::new(
        "http://127.0.0.1:1/exec".to_string(),
        None,
        Duration::from_millis(200),
    )
    .expect("build sink");

    let result = sink.append(&[]).await.expect("empty append is a no-op");
    assert!(result.is_empty());
    assert_eq!(result.total, 0);
}
