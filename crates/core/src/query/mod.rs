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
    /// `date:` did not match `<op>YYYY-MM-DD`.
    InvalidDateFilter,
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
            Token::Quoted(content) => parts.push(QueryPart::Phrase(content)),
            Token::Word(word) => {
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
    let mut chars = rest.chars();
    match chars.next() {
        Some('<') | Some('>') | Some('=') => {}
        _ => return Err(QueryError::InvalidSizeFilter),
    }
    let mut digits = String::new();
    for c in chars.by_ref() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            break;
        }
    }
    if digits.is_empty() {
        return Err(QueryError::InvalidSizeFilter);
    }
    let unit: String = chars.collect();
    if !matches!(unit.as_str(), "b" | "kb" | "mb" | "gb") {
        return Err(QueryError::InvalidSizeFilter);
    }
    Ok(())
}

fn validate_date(rest: &str) -> Result<(), QueryError> {
    let date_part = if rest.starts_with('<') || rest.starts_with('>') || rest.starts_with('=') {
        &rest[1..]
    } else {
        rest
    };
    if date_part.len() != 10 {
        return Err(QueryError::InvalidDateFilter);
    }
    let b = date_part.as_bytes();
    for (i, &c) in b.iter().enumerate() {
        if i == 4 || i == 7 {
            if c != b'-' {
                return Err(QueryError::InvalidDateFilter);
            }
        } else if !c.is_ascii_digit() {
            return Err(QueryError::InvalidDateFilter);
        }
    }
    Ok(())
}
