mod archive;
mod format;
mod http;
mod links;
pub mod remote;
mod render;
mod store;
mod symbol_search;

pub use format::{Manifest, build_pack, validate_pack};
pub use links::{DocumentLink, LocalTarget};
pub use remote::{DASH, DEVDOCS, Docset, DocsetVersion};
pub use store::{BrowsePage, Document, Hit, Library, NativeDocument, Source};
pub use symbol_search::SymbolMatch;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Network(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}: {1}")]
    File(std::path::PathBuf, #[source] std::io::Error),
    #[error("SQLite index: {0}")]
    Sql(#[from] rusqlite::Error),
}

type Result<T> = std::result::Result<T, Error>;

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

fn at<T>(path: impl AsRef<std::path::Path>, result: std::io::Result<T>) -> Result<T> {
    result.map_err(|error| Error::File(path.as_ref().to_owned(), error))
}

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Entry {
    pub id: String,
    pub source: String,
    pub version: String,
    pub kind: String,
    pub name: String,
    pub summary: String,
    pub signature: String,
    pub example: String,
}

pub fn sample_library() -> serde_json::Result<Vec<Entry>> {
    serde_json::from_str(include_str!("../../../fixtures/library.json"))
}

/// Search the starter library shown before the first import.
pub fn search<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let query = query.trim().to_lowercase();
    let (scope, needle) = match query.split_once(':') {
        Some((prefix, term))
            if entries
                .iter()
                .any(|e| e.source.eq_ignore_ascii_case(prefix)) =>
        {
            (Some(prefix), term.trim())
        }
        _ => (None, query.as_str()),
    };
    let mut matches: Vec<_> = entries
        .iter()
        .filter(|entry| scope.is_none_or(|scope| entry.source.eq_ignore_ascii_case(scope)))
        .filter_map(|entry| {
            let name = entry.name.to_lowercase();
            let rank = if name == needle {
                0
            } else if name.starts_with(needle) {
                1
            } else if name.contains(needle) {
                2
            } else {
                return None;
            };
            Some((rank, entry))
        })
        .collect();
    matches.sort_by_key(|(rank, _)| *rank);
    matches.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_results_beat_substrings() {
        let entries = sample_library().unwrap();
        let results = search(&entries, " ENUMERATE ");
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].id, "python-enumerate");
    }

    #[test]
    fn scopes_and_qualified_symbols_both_work() {
        let entries = sample_library().unwrap();
        let results = search(&entries, "rust:enum");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "rust-enumerate");
        assert_eq!(search(&entries, "Iterator::enumerate").len(), 1);
        assert!(search(&entries, "python:array").is_empty());
    }
}
