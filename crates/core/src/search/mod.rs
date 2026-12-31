//! Search query to FTS5 MATCH expression builder.

use crate::query::{Query, QueryPart};
use crate::store::{FileRecord, Store};

/// Errors from [`build_match`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchError {
    /// A term or phrase contains a character that cannot be quoted safely.
    UnsafeTerm(String),
}

/// Build the FTS5 MATCH expression for a parsed query.
///
/// Terms and phrases are quoted individually and joined with `AND`.
/// Filters are ignored here; they are applied as SQL-side predicates in a
/// later task.
pub fn build_match(query: &Query) -> Result<String, SearchError> {
    let mut parts: Vec<String> = Vec::new();
    for part in &query.parts {
        match part {
            QueryPart::Term(t) | QueryPart::Phrase(t) => {
                if t.is_empty() || t.contains('"') || t.contains('\\') {
                    return Err(SearchError::UnsafeTerm(t.clone()));
                }
                parts.push(format!("\"{}\"", t));
            }
            QueryPart::Type(_) | QueryPart::Size(_) | QueryPart::Date(_) => {}
        }
    }
    Ok(parts.join(" AND "))
}

/// Search using the store's SQL-side filter query.
///
/// `type:`, `size:`, and `date:` filters are applied in SQL via
/// [`Store::query_files`]. Terms and phrases are not filtered here yet.
pub fn search(query: &Query, store: &Store) -> rusqlite::Result<Vec<FileRecord>> {
    store.query_files(query)
}
