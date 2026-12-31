//! Search MATCH builder and hostile-input tests.

use navigate_core::query::{Query, QueryPart};
use navigate_core::search::{build_match, SearchError};

fn query(parts: Vec<QueryPart>) -> Query {
    Query { parts }
}

#[test]
fn build_match_joins_terms_with_and() {
    let q = query(vec![
        QueryPart::Term("foo".to_string()),
        QueryPart::Term("bar".to_string()),
    ]);
    assert_eq!(build_match(&q).unwrap(), "\"foo\" AND \"bar\"");
}

#[test]
fn build_match_quotes_a_phrase() {
    let q = query(vec![QueryPart::Phrase("hello world".to_string())]);
    assert_eq!(build_match(&q).unwrap(), "\"hello world\"");
}

#[test]
fn build_match_ignores_filters() {
    let q = query(vec![
        QueryPart::Term("foo".to_string()),
        QueryPart::Type("pdf".to_string()),
    ]);
    assert_eq!(build_match(&q).unwrap(), "\"foo\"");
}

#[test]
fn build_match_rejects_quote_in_term() {
    let q = query(vec![QueryPart::Term("foo\"bar".to_string())]);
    assert_eq!(
        build_match(&q),
        Err(SearchError::UnsafeTerm("foo\"bar".to_string()))
    );
}

#[test]
fn build_match_rejects_backslash_in_term() {
    let q = query(vec![QueryPart::Term("foo\\bar".to_string())]);
    assert_eq!(
        build_match(&q),
        Err(SearchError::UnsafeTerm("foo\\bar".to_string()))
    );
}

#[test]
fn build_match_rejects_empty_phrase() {
    let q = query(vec![QueryPart::Phrase(String::new())]);
    assert_eq!(build_match(&q), Err(SearchError::UnsafeTerm(String::new())));
}

#[test]
fn build_match_empty_when_only_filters() {
    let q = query(vec![QueryPart::Type("pdf".to_string())]);
    assert_eq!(build_match(&q).unwrap(), "");
}
