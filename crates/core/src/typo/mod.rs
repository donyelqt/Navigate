//! Bounded typo fallback for search terms.

use crate::query::{Query, QueryPart};
use crate::store::{record_matches_filters, FileRecord};

/// Maximum edit distance for a term to count as a typo match.
pub const MAX_TYPO_DISTANCE: usize = 1;

/// Levenshtein distance between two strings.
pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr: Vec<usize> = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        curr[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j - 1] + cost).min(prev[j] + 1).min(curr[j - 1] + 1);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

/// True when `a` is within `max` edits of `b`.
pub fn close(a: &str, b: &str, max: usize) -> bool {
    levenshtein(a, b) <= max
}

/// Collect records that have any query term within `MAX_TYPO_DISTANCE`
/// edits of the record's name, path, or content.
pub fn find_close_matches(query: &Query, records: &[FileRecord]) -> Vec<FileRecord> {
    let terms: Vec<String> = query
        .parts
        .iter()
        .filter_map(|p| match p {
            QueryPart::Term(t) | QueryPart::Phrase(t) => Some(t.clone()),
            _ => None,
        })
        .collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for r in records {
        if !record_matches_filters(r, query) {
            continue;
        }
        let mut matched = false;
        for t in &terms {
            if close(&r.name, t, MAX_TYPO_DISTANCE)
                || close(&r.path, t, MAX_TYPO_DISTANCE)
                || r.content
                    .as_deref()
                    .is_some_and(|c| close(c, t, MAX_TYPO_DISTANCE))
            {
                matched = true;
                break;
            }
        }
        if matched {
            out.push(r.clone());
        }
    }
    out
}
