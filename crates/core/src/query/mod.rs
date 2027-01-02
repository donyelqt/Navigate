//! Query parser for search syntax.
//!
//! Parses quoted phrases, `type:`, `size:`, `date:` filters, and plain
//! tokens. Input is bounded: at most `MAX_TOKENS` tokens and each token
//! (including quotes for phrases) at most `MAX_TOKEN_LEN` characters.

pub const MAX_TOKENS: usize = 16;
pub const MAX_TOKEN_LEN: usize = 64;

/// A single parsed query part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryPart {
    /// A bare search term.
    Term(String),
    /// A quoted phrase; the quotes are removed.
    Phrase(String),
    /// A `type:<value>` filter.
    Type(String),
    /// A `size:<spec>` filter, e.g. `>10mb`.
    Size(String),
    /// A `date:<spec>` filter, e.g. `>2026-01-01`.
    Date(String),
}

/// A parsed query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub parts: Vec<QueryPart>,
}

/// Errors returned by [`parse_query`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryError {
    /// A quoted phrase was not closed.
    UnterminatedQuote,
    /// More than [`MAX_TOKENS`] tokens were supplied.
    TooManyTokens,
    /// A token exceeded [`MAX_TOKEN_LEN`] characters.
    TokenTooLong,
    /// `type:` was given an empty value.
    InvalidTypeFilter,
    /// `size:` did not match `<op><number><unit>`.
    InvalidSizeFilter,
    /// `date:` did not match `<op>YYYY-MM-DD` or fell outside the i64 nanosecond range.
    InvalidDateFilter,
    /// A term, phrase, or filter value contains a control character.
    InvalidTerm,
}

enum Token {
    Quoted(String),
    Word(String),
}

/// Parse a search query string.
pub fn parse_query(input: &str) -> Result<Query, QueryError> {
    let tokens = tokenize(input)?;
    let mut parts = Vec::new();
    for token in tokens {
        match token {
            Token::Quoted(content) => {
                if content.chars().any(char::is_control) {
                    return Err(QueryError::InvalidTerm);
                }
                parts.push(QueryPart::Phrase(content));
            }
            Token::Word(word) => {
                if word.chars().any(char::is_control) {
                    return Err(QueryError::InvalidTerm);
                }
                if let Some(rest) = word.strip_prefix("type:") {
                    if rest.is_empty() {
                        return Err(QueryError::InvalidTypeFilter);
                    }
                    parts.push(QueryPart::Type(rest.to_string()));
                } else if let Some(rest) = word.strip_prefix("size:") {
                    validate_size(rest)?;
                    parts.push(QueryPart::Size(rest.to_string()));
                } else if let Some(rest) = word.strip_prefix("date:") {
                    validate_date(rest)?;
                    parts.push(QueryPart::Date(rest.to_string()));
                } else {
                    parts.push(QueryPart::Term(word));
                }
            }
        }
    }
    Ok(Query { parts })
}

fn tokenize(input: &str) -> Result<Vec<Token>, QueryError> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        if chars[i] == '"' || chars[i] == '\'' {
            let quote = chars[i];
            i += 1;
            let mut content = String::new();
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == quote {
                    closed = true;
                    break;
                }
                content.push(chars[i]);
                i += 1;
            }
            if !closed {
                return Err(QueryError::UnterminatedQuote);
            }
            i += 1; // skip closing quote
            let token_str = format!("{}{}{}", quote, content, quote);
            if token_str.chars().count() > MAX_TOKEN_LEN {
                return Err(QueryError::TokenTooLong);
            }
            tokens.push(Token::Quoted(content));
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
            let token_str: String = chars[start..i].iter().collect();
            if token_str.chars().count() > MAX_TOKEN_LEN {
                return Err(QueryError::TokenTooLong);
            }
            tokens.push(Token::Word(token_str));
        }
    }
    if tokens.len() > MAX_TOKENS {
        return Err(QueryError::TooManyTokens);
    }
    Ok(tokens)
}

fn validate_size(rest: &str) -> Result<(), QueryError> {
    if parse_size_spec(rest).is_none() {
        return Err(QueryError::InvalidSizeFilter);
    }
    Ok(())
}

fn validate_date(rest: &str) -> Result<(), QueryError> {
    if parse_date_spec(rest).is_none() {
        return Err(QueryError::InvalidDateFilter);
    }
    Ok(())
}

/// Parse a size filter into its operator and byte bound.
///
/// `>` and `<` are strict; `=` is exact. Returns `None` for invalid syntax
/// or a value outside the i64 range used by the index, so callers can reject
/// overflow instead of skipping the filter.
pub(crate) fn parse_size_spec(spec: &str) -> Option<(String, i64)> {
    let mut chars = spec.chars();
    let op = match chars.next()? {
        '>' => ">",
        '<' => "<",
        '=' => "=",
        _ => return None,
    };
    let rest: String = chars.collect();
    let digits_end = rest.find(|c: char| !c.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let digits = &rest[..digits_end];
    let unit = &rest[digits_end..];
    let multiplier: i64 = match unit {
        "b" => 1,
        "kb" => 1024,
        "mb" => 1024 * 1024,
        "gb" => 1024 * 1024 * 1024,
        _ => return None,
    };
    let value: i64 = digits.parse().ok()?;
    let bytes = value.checked_mul(multiplier)?;
    Some((op.to_string(), bytes))
}

/// Parse a date filter into its operator and nanosecond bound.
///
/// `>` is inclusive at day precision, `<` is exclusive, and `=` is exact.
/// Dates outside the i64 nanosecond range or impossible calendar dates return
/// `None`; the index stores mtimes as i64 nanoseconds and must not wrap or
/// skip the predicate.
pub(crate) fn parse_date_spec(spec: &str) -> Option<(String, i64)> {
    let mut chars = spec.chars();
    let op = match chars.next()? {
        '>' => ">=",
        '<' => "<",
        '=' => "=",
        _ => return None,
    };
    let date_part: String = chars.collect();
    if date_part.len() != 10
        || date_part.as_bytes().get(4) != Some(&b'-')
        || date_part.as_bytes().get(7) != Some(&b'-')
    {
        return None;
    }
    let year: i64 = date_part[0..4].parse().ok()?;
    let month: i64 = date_part[5..7].parse().ok()?;
    let day: i64 = date_part[8..10].parse().ok()?;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        _ => return None,
    };
    if day < 1 || day > days_in_month {
        return None;
    }
    // Days from civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let m = if month > 2 { month - 3 } else { month + 9 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era
        .checked_mul(146_097)
        .and_then(|value| value.checked_add(doe))
        .and_then(|value| value.checked_sub(719_468))?;
    let ns = days.checked_mul(86_400_000_000_000)?;
    Some((op.to_string(), ns))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_control_characters_in_terms_phrases_and_filters() {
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
    fn rejects_overflowing_size_and_date_filters() {
        assert!(matches!(
            parse_query("size:>9223372036854775807gb").unwrap_err(),
            QueryError::InvalidSizeFilter
        ));
        assert!(matches!(
            parse_query("size:>9223372036854775808b").unwrap_err(),
            QueryError::InvalidSizeFilter
        ));
        assert!(matches!(
            parse_query("date:>9999-12-31").unwrap_err(),
            QueryError::InvalidDateFilter
        ));
        assert!(parse_query("date:>1677-09-21").is_err());
        assert!(parse_query("date:>1677-09-22").is_ok());
        assert!(parse_query("date:>2262-04-11").is_ok());
        assert!(parse_query("date:>2262-04-12").is_err());
        assert!(parse_query("date:>2026-02-30").is_err());
        assert!(parse_query("date:>2026-13-01").is_err());
        assert!(parse_query("date:>2024-02-29").is_ok());
        assert!(parse_query("date:>2000-02-29").is_ok());
        assert!(parse_query("date:>1900-02-29").is_err());
        assert_eq!(
            parse_size_spec(">10mb"),
            Some((">".to_string(), 10 * 1024 * 1024))
        );
        assert!(parse_query("size:>10mb").is_ok());
        assert!(parse_query("date:>2026-01-01").is_ok());
    }
}
