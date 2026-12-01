use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;

use crate::error::{AppError, Result};
use crate::models::NewsItem;

/// Export a slice of NewsItem to a JSON file (formatted with indentation)
pub fn export_items_to_json<P: AsRef<Path>>(items: &[NewsItem], path: P) -> Result<()> {
    let path_ref = path.as_ref();
    let file = File::create(path_ref).map_err(|e| {
        AppError::Storage(format!(
            "Failed to create JSON export file at '{}': {}",
            path_ref.display(),
            e
        ))
    })?;

    let mut writer = BufWriter::new(file);
    serde_json::to_writer_pretty(&mut writer, items).map_err(|e| {
        AppError::Storage(format!(
            "Failed to serialize news items to JSON at '{}': {}",
            path_ref.display(),
            e
        ))
    })?;

    writer.flush().map_err(|e| {
        AppError::Storage(format!(
            "Failed to flush JSON export file at '{}': {}",
            path_ref.display(),
            e
        ))
    })?;

    Ok(())
}

/// Import NewsItem list from a JSON file
pub fn import_items_from_json<P: AsRef<Path>>(path: P) -> Result<Vec<NewsItem>> {
    let path_ref = path.as_ref();
    let file = File::open(path_ref).map_err(|e| {
        AppError::Storage(format!(
            "Failed to open JSON import file at '{}': {}",
            path_ref.display(),
            e
        ))
    })?;

    let reader = BufReader::new(file);
    let items: Vec<NewsItem> = serde_json::from_reader(reader).map_err(|e| {
        AppError::Storage(format!(
            "Failed to parse JSON news items from '{}': {}",
            path_ref.display(),
            e
        ))
    })?;

    Ok(items)
}

/// Serialize NewsItems to JSON string (compact or pretty)
pub fn items_to_json_string(items: &[NewsItem], pretty: bool) -> Result<String> {
    if pretty {
        serde_json::to_string_pretty(items)
            .map_err(|e| AppError::Storage(format!("Failed to format items to pretty JSON: {}", e)))
    } else {
        serde_json::to_string(items).map_err(|e| {
            AppError::Storage(format!("Failed to format items to compact JSON: {}", e))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::NewsSource;

    #[test]
    fn test_json_string_serialization() {
        let items = vec![
            NewsItem::new("Title 1", "https://example.com/1", NewsSource::HackerNews)
                .with_score(100),
            NewsItem::new(
                "Title 2",
                "https://example.com/2",
                NewsSource::GitHubTrending,
            )
            .with_category_or_lang("Rust"),
        ];

        let compact = items_to_json_string(&items, false).expect("compact json");
        assert!(compact.contains("Title 1"));
        assert!(compact.contains("Title 2"));

        let pretty = items_to_json_string(&items, true).expect("pretty json");
        assert!(pretty.contains("\n"));
        assert!(pretty.contains("\"title\": \"Title 1\""));
    }

    #[test]
    fn test_json_file_export_and_import() {
        let temp_dir = std::env::temp_dir();
        let file_path = temp_dir.join("test_tech_news_export.json");

        let items = vec![
            NewsItem::new(
                "Exported Title 1",
                "https://news.ycombinator.com/item?id=999",
                NewsSource::HackerNews,
            )
            .with_author("pg")
            .with_score(500),
            NewsItem::new(
                "Exported Title 2",
                "https://github.com/rust-lang/rust",
                NewsSource::GitHubTrending,
            )
            .with_category_or_lang("Rust"),
        ];

        export_items_to_json(&items, &file_path).expect("export to json file");
        let imported = import_items_from_json(&file_path).expect("import from json file");

        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].title, "Exported Title 1");
        assert_eq!(imported[0].author, Some("pg".to_string()));
        assert_eq!(imported[1].title, "Exported Title 2");
        assert_eq!(imported[1].category_or_lang, Some("Rust".to_string()));

        let _ = std::fs::remove_file(file_path);
    }
}
