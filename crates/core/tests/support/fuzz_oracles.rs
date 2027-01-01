//! Shared oracles for cargo-fuzz targets and the corpus replay test.
//!
//! A fuzz input is bytes. `query_parse` and `search` accept UTF-8 text; invalid
//! UTF-8 is skipped by the harness, matching the plan (the current parser takes
//! `&str`). `fingerprint` takes a UTF-8 path string for the same reason.
//!
//! Tier-1 oracles only: no panic/unwind, deterministic parsing, documented
//! bounds, idempotent fingerprint keys, unique result paths within a result
//! set, and bounded work. Semantic filter/typo/pagination gaps are tracked
//! findings and are deliberately not asserted as correct here.

use navigate_core::fingerprint::fingerprint_key;
use navigate_core::logging;
use navigate_core::query::{parse_query, MAX_TOKENS, MAX_TOKEN_LEN};
use navigate_core::search::{search, search_paged};
use navigate_core::store::{open, FileRecord, Store};
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

/// Check that a result set has no duplicate paths.
fn check_unique(records: &[navigate_core::store::FileRecord], label: &str) -> Result<(), String> {
    let mut seen = HashSet::new();
    for record in records {
        if !seen.insert(record.path.as_str()) {
            return Err(format!("{label}: duplicate path {}", record.path));
        }
    }
    Ok(())
}

/// Fuzz runs discard diagnostic stderr; leak tests cover the sink.
fn silence_logging() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| logging::set_capture_sink(Box::new(std::io::sink())));
}

/// Oracle for the query parser (primary target).
pub fn oracle_query_parse(input: &[u8]) -> Result<(), String> {
    silence_logging();
    let Ok(text) = std::str::from_utf8(input) else {
        return Ok(());
    };
    let Ok(query) = parse_query(text) else {
        // A query error is a valid outcome, not a fuzz failure.
        return Ok(());
    };
    let again = parse_query(text).map_err(|err| format!("second parse error: {err:?}"))?;
    if query != again {
        return Err("parser is not deterministic".to_string());
    }
    if query.parts.len() > MAX_TOKENS {
        return Err(format!("more than {MAX_TOKENS} parts"));
    }
    for part in &query.parts {
        let text = match part {
            navigate_core::query::QueryPart::Term(term)
            | navigate_core::query::QueryPart::Phrase(term) => term.as_str(),
            navigate_core::query::QueryPart::Type(value)
            | navigate_core::query::QueryPart::Size(value)
            | navigate_core::query::QueryPart::Date(value) => value.as_str(),
        };
        if text.chars().count() > MAX_TOKEN_LEN {
            return Err(format!("part exceeds token cap: {text:?}"));
        }
    }
    Ok(())
}

/// Oracle for the fingerprint key (UTF-8 paths only).
pub fn oracle_fingerprint(input: &[u8]) -> Result<(), String> {
    silence_logging();
    let Ok(text) = std::str::from_utf8(input) else {
        return Ok(());
    };
    let key = fingerprint_key(text);
    if key.contains('\\') {
        return Err("key still contains a backslash".to_string());
    }
    if key.len() > text.len() {
        return Err("key grew longer than its input".to_string());
    }
    if key.contains("//") && key != "/" {
        return Err("key contains a duplicate separator".to_string());
    }
    let idempotent = fingerprint_key(&key);
    if key != idempotent {
        return Err(format!("key is not idempotent: {key:?} -> {idempotent:?}"));
    }
    Ok(())
}

fn seed_store() -> Store {
    let dir = std::env::temp_dir().join(format!("navigate-fuzz-seed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create seed temp dir");
    let store = open(&dir.join("index.db")).expect("open seed store");
    for index in 0..80 {
        let path = format!("/seed/file_{index:03}.txt");
        let name = format!("file_{index:03}.txt");
        let ext = Some("txt".to_string());
        let size = 100 + index as u64;
        let mtime = 1_700_000_000_000_000_000i64 + index as i64 * 1_000_000;
        let content = if index % 2 == 0 {
            Some(format!(
                "needle alpha {index} beta gamma delta epsilon zeta eta theta theta"
            ))
        } else {
            Some(format!("content {index} without the magic word"))
        };
        let record = FileRecord {
            path,
            name,
            ext,
            size_bytes: size,
            mtime_ns: mtime,
            kind: "text".to_string(),
            content_indexed: true,
            extract_version: 1,
            status: "indexed".to_string(),
            content,
        };
        store.upsert_file(&record).expect("seed record");
    }
    // A few non-text rows and a unicode path for filter coverage.
    for (path, name, ext, kind) in [
        ("/seed/image.png", "image.png", Some("png"), "image"),
        ("/seed/notes.md", "notes.md", Some("md"), "text"),
        (
            "/seed/ÜNICODE file.txt",
            "ÜNICODE file.txt",
            Some("txt"),
            "text",
        ),
    ] {
        store
            .upsert_file(&FileRecord {
                path: path.to_string(),
                name: name.to_string(),
                ext: ext.map(|value| value.to_string()),
                size_bytes: 50,
                mtime_ns: 1_700_000_500_000_000_000,
                kind: kind.to_string(),
                content_indexed: false,
                extract_version: 0,
                status: "indexed".to_string(),
                content: None,
            })
            .expect("seed extra record");
    }
    store
}

fn seeded_store() -> &'static Mutex<Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(seed_store()))
}

/// Oracle for search over a fixed, read-only, seeded store opened once per
/// process. The store is never mutated by the oracle.
pub fn oracle_search(input: &[u8]) -> Result<(), String> {
    silence_logging();
    let Ok(text) = std::str::from_utf8(input) else {
        return Ok(());
    };
    let Ok(query) = parse_query(text) else {
        return Ok(());
    };
    let store = seeded_store().lock().map_err(|_| "seed lock poisoned")?;
    // Tier-1 oracle: any rusqlite error is a valid outcome (the NUL/FTS5
    // rejection and unsafe-term rejection are tracked semantic findings);
    // panics, hangs, and OOM still abort the target.
    let results = match search(&query, &store) {
        Ok(result) => result,
        Err(_) => return Ok(()),
    };
    check_unique(&results.records, "search")?;
    let first = match search_paged(&query, &store, 8, 0) {
        Ok(result) => result,
        Err(_) => return Ok(()),
    };
    check_unique(&first.records, "search_paged[0:8]")?;
    let second = match search_paged(&query, &store, 8, 8) {
        Ok(result) => result,
        Err(_) => return Ok(()),
    };
    check_unique(&second.records, "search_paged[8:8]")?;
    // Exercise zero and oversized limits without asserting their semantics.
    paged(&query, &store, 0, 0)?;
    paged(&query, &store, 1000, 0)?;
    Ok(())
}

fn paged(
    query: &navigate_core::query::Query,
    store: &Store,
    limit: usize,
    offset: usize,
) -> Result<(), String> {
    match search_paged(query, store, limit, offset) {
        Ok(_) => Ok(()),
        Err(_) => Ok(()),
    }
}

/// Run one input for a named target. Used by the corpus replay test.
pub fn run_target(target: &str, input: &[u8]) -> Result<(), String> {
    match target {
        "query_parse" => oracle_query_parse(input),
        "fingerprint" => oracle_fingerprint(input),
        "search" => oracle_search(input),
        other => Err(format!("unknown fuzz target: {other}")),
    }
}
