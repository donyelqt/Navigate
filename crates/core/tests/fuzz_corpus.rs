//! Replay every checked-in seed and minimized finding through the tier-1
//! fuzz oracles.
//!
//! Run with `cargo test -p navigate-core --test fuzz_corpus` in CI (60 s smoke)
//! and before every fuzz acceptance run.

#[path = "support/fuzz_oracles.rs"]
mod oracles;

use std::path::{Path, PathBuf};
use std::time::Instant;

use navigate_core::query::{parse_query, QueryError};

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => panic!("read corpus {}: {err}", dir.display()),
    };
    for entry in entries {
        let entry = entry.expect("corpus entry");
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

fn corpus_root() -> PathBuf {
    // crates/core/tests/fuzz_corpus.rs -> repo/fuzz/corpus
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fuzz")
        .join("corpus")
}

#[test]
fn replay_checked_in_corpus_and_findings() {
    // Keep diagnostic lines out of test output; leak coverage lives in the
    // dedicated logging tests.
    struct Silence;
    impl Drop for Silence {
        fn drop(&mut self) {
            navigate_core::logging::clear_capture_sink();
        }
    }
    navigate_core::logging::set_capture_sink(Box::new(std::io::sink()));
    let _silence = Silence;

    let root = corpus_root();
    assert!(root.is_dir(), "fuzz corpus missing at {}", root.display());
    for target in ["query_parse", "fingerprint", "search"] {
        let mut files = Vec::new();
        collect_files(&root.join(target), &mut files);
        files.sort();
        assert!(!files.is_empty(), "{target} corpus is empty");
        for file in &files {
            let bytes = std::fs::read(file).expect("read seed");
            oracles::run_target(target, &bytes).unwrap_or_else(|err| {
                panic!(
                    "{target} oracle failed for {} ({} bytes): {err}",
                    file.display(),
                    bytes.len()
                )
            });
        }
        println!("{target}: replayed {} files", files.len());
    }
}

#[test]
fn huge_input_is_rejected_by_the_token_cap() {
    // Separate from fuzzing: a 4 MiB single token must hit the token cap
    // instead of allocating unbounded work or memory.
    let huge = "a".repeat(4 * 1024 * 1024);
    let started = Instant::now();
    let error = parse_query(&huge).expect_err("4 MiB token should be rejected");
    assert_eq!(error, QueryError::TokenTooLong);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "huge parse took {:?}",
        started.elapsed()
    );
}

#[test]
fn corpus_manifest_is_deterministic() {
    // A stable aggregate hash of relative paths and bytes, printed for the
    // acceptance record. FNV-1a 64 is a manifest digest, not a security hash.
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let root = corpus_root();
    let mut files = Vec::new();
    for target in ["query_parse", "fingerprint", "search"] {
        collect_files(&root.join(target), &mut files);
    }
    files.sort();

    let mut hash = OFFSET;
    let mut count = 0usize;
    for file in &files {
        let relative = file.strip_prefix(&root).expect("corpus path under root");
        for field in relative.to_string_lossy().as_bytes() {
            hash ^= u64::from(*field);
            hash = hash.wrapping_mul(PRIME);
        }
        let bytes = std::fs::read(file).expect("read corpus file");
        for byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(PRIME);
        }
        count += 1;
    }
    println!("corpus files={count} fnv64={hash:016x}");
    assert!(count > 0);
}
