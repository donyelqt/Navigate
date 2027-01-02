//! Search query to FTS5 MATCH expression builder.

use std::time::Instant;

use crate::logging::{self, ErrorKind};
use crate::query::{Query, QueryPart};
use crate::score::order_records;
use crate::store::{FileRecord, Store};
use crate::typo;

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

/// Search result: matched records, elapsed time, guidance for empty
/// result sets, and `has_more` for paged searches.
pub struct SearchResult {
    pub records: Vec<FileRecord>,
    pub elapsed_ms: u64,
    pub guidance: Option<String>,
    pub has_more: bool,
}

/// Search with FTS5 matching, SQL-side filters, and deterministic scoring.
///
/// Terms and phrases run through [`Store::query_matching`]; `type:`, `size:`,
/// and `date:` filters are applied in SQL. Results are ordered by score, then
/// mtime, then path. When the query returns no records, a bounded typo
/// fallback scans the 50 newest rows.
pub fn search(query: &Query, store: &Store) -> rusqlite::Result<SearchResult> {
    let started = Instant::now();
    match search_inner(query, store) {
        Ok(result) => Ok(result),
        Err(err) => {
            let (phase, kind) = if matches!(err, rusqlite::Error::InvalidParameterName(_)) {
                ("build_match", ErrorKind::Invalid)
            } else {
                ("search", ErrorKind::from_rusqlite(&err))
            };
            logging::emit(&logging::failure(
                "search",
                phase,
                kind,
                None,
                None,
                None,
                started.elapsed().as_millis() as u64,
            ));
            Err(err)
        }
    }
}

fn search_inner(query: &Query, store: &Store) -> rusqlite::Result<SearchResult> {
    let start = Instant::now();
    let match_expr = match_expression(query)?;
    let has_terms = !match_expr.is_empty();
    let mut records = if has_terms {
        order_records(store.query_matching(query, &match_expr)?, query)
    } else {
        store.query_files(query)?
    };
    let mut guidance = None;
    if records.is_empty() {
        let newest = store.query_newest(50)?;
        let matched = typo::find_close_matches(query, &newest);
        if !matched.is_empty() {
            records = matched;
        } else {
            guidance = Some("no matches found".to_string());
        }
    }
    let elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(SearchResult {
        records,
        elapsed_ms,
        guidance,
        has_more: false,
    })
}

/// Search one page with FTS5 matching, SQL-side filters, and scoring.
///
/// Terms and phrases run through [`Store::query_matching`] before scoring and
/// pagination; filter-only queries use [`Store::query_paged`]. Only a query
/// with no matches at all runs the bounded typo fallback; an empty page past
/// the last match stays empty. `has_more` reports whether more rows exist
/// beyond `offset + limit`.
pub fn search_paged(
    query: &Query,
    store: &Store,
    limit: usize,
    offset: usize,
) -> rusqlite::Result<SearchResult> {
    let started = Instant::now();
    match search_paged_inner(query, store, limit, offset) {
        Ok(result) => Ok(result),
        Err(err) => {
            let (phase, kind) = if matches!(err, rusqlite::Error::InvalidParameterName(_)) {
                ("build_match", ErrorKind::Invalid)
            } else {
                ("search_paged", ErrorKind::from_rusqlite(&err))
            };
            logging::emit(&logging::failure(
                "search",
                phase,
                kind,
                None,
                None,
                None,
                started.elapsed().as_millis() as u64,
            ));
            Err(err)
        }
    }
}

fn search_paged_inner(
    query: &Query,
    store: &Store,
    limit: usize,
    offset: usize,
) -> rusqlite::Result<SearchResult> {
    let start = Instant::now();
    if limit == 0 {
        // A zero page is empty and has no more rows; still validate the query
        // and filters so malformed input is rejected instead of silently
        // returning an empty success.
        let _ = match_expression(query)?;
        store.validate_filters(query)?;
        return Ok(SearchResult {
            records: Vec::new(),
            elapsed_ms: start.elapsed().as_millis() as u64,
            guidance: None,
            has_more: false,
        });
    }
    let match_expr = match_expression(query)?;
    let has_terms = !match_expr.is_empty();
    let (mut records, mut has_more, any_matches) = if has_terms {
        let ordered = order_records(store.query_matching(query, &match_expr)?, query);
        let total = ordered.len();
        let page: Vec<FileRecord> = ordered.into_iter().skip(offset).take(limit).collect();
        let has_more = offset.saturating_add(page.len()) < total;
        (page, has_more, total > 0)
    } else {
        let (page, has_more) = store.query_paged(query, limit, offset)?;
        let any_matches = !page.is_empty() || !store.query_paged(query, 1, 0)?.0.is_empty();
        (page, has_more, any_matches)
    };
    let mut guidance = None;
    if !any_matches {
        let newest = store.query_newest(50)?;
        let matched = typo::find_close_matches(query, &newest);
        if !matched.is_empty() {
            let total = matched.len();
            records = matched.into_iter().skip(offset).take(limit).collect();
            has_more = offset.saturating_add(records.len()) < total;
        } else {
            guidance = Some("no matches found".to_string());
        }
    }
    let elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(SearchResult {
        records,
        elapsed_ms,
        guidance,
        has_more,
    })
}

fn match_expression(query: &Query) -> rusqlite::Result<String> {
    build_match(query).map_err(|error| match error {
        SearchError::UnsafeTerm(_) => {
            rusqlite::Error::InvalidParameterName("unsafe search term".to_string())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{parse_query, Query, QueryPart};
    use crate::store::{open, FileRecord};
    use tempfile::TempDir;

    fn record(path: &str, name: &str, ext: Option<&str>, mtime_ns: i64) -> FileRecord {
        FileRecord {
            path: path.to_string(),
            name: name.to_string(),
            ext: ext.map(|value| value.to_string()),
            size_bytes: 128,
            mtime_ns,
            kind: "file".to_string(),
            content_indexed: false,
            extract_version: 1,
            status: "indexed".to_string(),
            content: None,
        }
    }

    fn setup() -> (TempDir, Store) {
        let dir = TempDir::new().expect("temp dir");
        let store = open(&dir.path().join("index.db")).expect("open store");
        for entry in [
            record("/data/abe.exe", "abe", Some("exe"), 300),
            record("/data/abb.exe", "abb", Some("exe"), 200),
            record("/data/zzz.pdf", "zzz.pdf", Some("pdf"), 100),
        ] {
            store.upsert_file(&entry).expect("upsert");
        }
        (dir, store)
    }

    #[test]
    fn zero_limit_is_empty_and_validates_filters() {
        let (_dir, store) = setup();
        let query = parse_query("type:exe ab").expect("parse");
        let result = search_paged(&query, &store, 0, 0).expect("zero limit");
        assert!(result.records.is_empty());
        assert!(!result.has_more);
        assert_eq!(result.guidance, None);

        let invalid = Query {
            parts: vec![QueryPart::Size(">9223372036854775807gb".to_string())],
        };
        assert!(search_paged(&invalid, &store, 0, 0).is_err());
    }

    #[test]
    fn typo_fallback_paginates_and_filters() {
        let (_dir, store) = setup();
        let query = parse_query("type:exe ab").expect("parse");

        let first = search_paged(&query, &store, 1, 0).expect("first page");
        assert_eq!(first.records.len(), 1);
        assert_eq!(first.records[0].path, "/data/abe.exe");
        assert!(first.has_more);

        let second = search_paged(&query, &store, 1, 1).expect("second page");
        assert_eq!(second.records.len(), 1);
        assert_eq!(second.records[0].path, "/data/abb.exe");
        assert!(!second.has_more);
    }
}
