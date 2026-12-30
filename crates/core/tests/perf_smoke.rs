//! 100k synthetic-file smoke test. Not a gate: run explicitly with
//! `--ignored` to record measured numbers.

use navigate_core::scan::{scan_options, ScanOptions};
use std::fs;
use std::time::Instant;
use tempfile::TempDir;

#[test]
#[ignore = "smoke: run explicitly with --ignored to record numbers"]
fn perf_smoke_100k_files() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path();

    for i in 0..100_000 {
        let path = root.join(format!("file_{i:06}.txt"));
        fs::write(&path, "smoke").expect("write fixture");
    }

    let options = ScanOptions::new(root.to_path_buf(), 5, 100_000);
    let start = Instant::now();
    let entries = scan_options(&options).expect("scan");
    let elapsed = start.elapsed();

    assert_eq!(entries.len(), 100_000);

    println!("file count: {}", entries.len());
    println!("scan elapsed: {elapsed:?}");
}
