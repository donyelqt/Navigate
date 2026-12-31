//! Scoring for search result ordering.

use crate::query::{Query, QueryPart};
use crate::store::FileRecord;

/// Weight for a term that exactly matches the record name.
pub const WEIGHT_NAME_EXACT: f64 = 100.0;
/// Weight for a term that appears as a token in the record name.
pub const WEIGHT_NAME_TOKEN: f64 = 50.0;
/// Weight for a term that appears in the record path.
pub const WEIGHT_PATH: f64 = 25.0;
/// Weight for a term that appears in the record content.
pub const WEIGHT_CONTENT: f64 = 10.0;
/// Bonus added once per query term that prefixes the name, path, or content.
pub const PREFIX_BONUS: f64 = 1.0;

/// Score a file record against the term tokens in a parsed query.
///
/// Only `Term` parts contribute. `Phrase`, `Type`, `Size`, and `Date`
/// parts are ignored here; phrases are handled by the MATCH expression.
pub fn score_record(record: &FileRecord, query: &Query) -> f64 {
    let mut score = 0.0;
    for part in &query.parts {
        if let QueryPart::Term(term) = part {
            if record.name == *term {
                score += WEIGHT_NAME_EXACT;
            }
            if record.name.split_whitespace().any(|w| w == term) {
                score += WEIGHT_NAME_TOKEN;
            }
            if record.path.contains(term) {
                score += WEIGHT_PATH;
            }
            if record
                .content
                .as_deref()
                .map_or(false, |c| c.contains(term))
            {
                score += WEIGHT_CONTENT;
            }
            if record.name.starts_with(term)
                || record.path.starts_with(term)
                || record
                    .content
                    .as_deref()
                    .map_or(false, |c| c.starts_with(term))
            {
                score += PREFIX_BONUS;
            }
        }
    }
    score
}

/// Order records by score descending, then mtime descending, then path ascending.
pub fn order_records(mut records: Vec<FileRecord>, query: &Query) -> Vec<FileRecord> {
    records.sort_by(|a, b| {
        let sa = score_record(a, query);
        let sb = score_record(b, query);
        sb.partial_cmp(&sa)
            .unwrap()
            .then(b.mtime_ns.cmp(&a.mtime_ns))
            .then(a.path.cmp(&b.path))
    });
    records
}
