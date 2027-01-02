//! Query parser surface tests.

use navigate_core::query::{parse_query, QueryError, QueryPart};

#[test]
fn parse_plain_term() {
    let q = parse_query("foo").expect("parse foo");
    assert_eq!(q.parts, vec![QueryPart::Term("foo".to_string())]);
}

#[test]
fn parse_quoted_phrase() {
    let q = parse_query("\"hello world\"").expect("parse phrase");
    assert_eq!(q.parts, vec![QueryPart::Phrase("hello world".to_string())]);
}

#[test]
fn parse_type_filter() {
    let q = parse_query("type:pdf").expect("parse type filter");
    assert_eq!(q.parts, vec![QueryPart::Type("pdf".to_string())]);
}

#[test]
fn parse_size_filter() {
    let q = parse_query("size:>10mb").expect("parse size filter");
    assert_eq!(q.parts, vec![QueryPart::Size(">10mb".to_string())]);
}

#[test]
fn parse_date_filter() {
    let q = parse_query("date:>2026-01-01").expect("parse date filter");
    assert_eq!(q.parts, vec![QueryPart::Date(">2026-01-01".to_string())]);
}

#[test]
fn parse_mixed() {
    let q =
        parse_query("foo type:pdf \"bar baz\" size:<5kb date:<2026-01-01").expect("parse mixed");
    assert_eq!(
        q.parts,
        vec![
            QueryPart::Term("foo".to_string()),
            QueryPart::Type("pdf".to_string()),
            QueryPart::Phrase("bar baz".to_string()),
            QueryPart::Size("<5kb".to_string()),
            QueryPart::Date("<2026-01-01".to_string()),
        ]
    );
}

#[test]
fn parse_rejects_empty_type() {
    let err = parse_query("type:").unwrap_err();
    assert_eq!(err, QueryError::InvalidTypeFilter);
}

#[test]
fn parse_rejects_bad_size() {
    let err = parse_query("size:abc").unwrap_err();
    assert_eq!(err, QueryError::InvalidSizeFilter);
}

#[test]
fn parse_rejects_bad_date() {
    let err = parse_query("date:abc").unwrap_err();
    assert_eq!(err, QueryError::InvalidDateFilter);
}

#[test]
fn parse_rejects_unterminated_quote() {
    let err = parse_query("\"foo").unwrap_err();
    assert_eq!(err, QueryError::UnterminatedQuote);
}

#[test]
fn parse_rejects_too_many_tokens() {
    let input = "a a a a a a a a a a a a a a a a a";
    let err = parse_query(input).unwrap_err();
    assert_eq!(err, QueryError::TooManyTokens);
}

#[test]
fn parse_rejects_control_characters() {
    assert!(matches!(
        parse_query("a\0b").unwrap_err(),
        QueryError::InvalidTerm
    ));
    assert!(matches!(
        parse_query("\"a\0b\"").unwrap_err(),
        QueryError::InvalidTerm
    ));
    assert!(matches!(
        parse_query("type:a\0b").unwrap_err(),
        QueryError::InvalidTerm
    ));
}

#[test]
fn parse_rejects_overflowing_filters() {
    assert!(matches!(
        parse_query("size:>9223372036854775807gb").unwrap_err(),
        QueryError::InvalidSizeFilter
    ));
    assert!(matches!(
        parse_query("date:>9999-12-31").unwrap_err(),
        QueryError::InvalidDateFilter
    ));
    assert!(parse_query("size:>10mb").is_ok());
    assert!(parse_query("date:>2026-01-01").is_ok());
}
