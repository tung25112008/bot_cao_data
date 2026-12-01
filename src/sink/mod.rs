//! Output sinks: optional destinations that receive newly scraped items in
//! addition to the local SQLite database.

pub mod gsheet;

pub use gsheet::{GoogleSheetSink, SheetAppendResult, SheetRow};
