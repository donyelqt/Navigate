//! Organizer/IPC error-path and logging tests (Task 30a).
//!
//! Current behavior is characterized; fixes belong to 30b/ADR. The organizer
//! logs redacted failure events; this test captures them and asserts that
//! absolute paths, query text, and content markers never appear.

use std::fs;
use std::sync::{Arc, Mutex};

use navigate_core::logging::{self, ErrorKind};
use navigate_desktop::organizer::{IndexedFile, OrganizerState};

struct ArcSink(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for ArcSink {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("sink lock").extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

static LOCK: Mutex<()> = Mutex::new(());

fn capture<F: FnOnce()>(f: F) -> String {
    let _guard = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let sink = Arc::new(Mutex::new(Vec::new()));
    logging::set_capture_sink(Box::new(ArcSink(sink.clone())));
    f();
    logging::clear_capture_sink();
    let bytes = sink.lock().expect("sink bytes").clone();
    String::from_utf8(bytes).expect("utf8 logs")
}

struct Fixture {
    dir: tempfile::TempDir,
    state: OrganizerState,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("sub")).expect("create root");
        fs::write(root.join("a.txt"), "alpha").expect("write a");
        fs::write(root.join("sub").join("b.rs"), "beta rust").expect("write b");
        let state = OrganizerState::open(&dir.path().join("index.db")).expect("open organizer");
        let summary = state.index_folder(&root.to_string_lossy()).expect("index");
        assert_eq!(summary.entries, 2);
        Self { dir, state }
    }
}

fn unique(tag: &str) -> String {
    format!("UNIQUE-30a-{}-{tag}", std::process::id())
}

#[test]
fn organizer_search_length_and_kind_boundaries() {
    let fixture = Fixture::new();

    let too_long = "a".repeat(513);
    let error = fixture
        .state
        .search(&too_long, "all")
        .expect_err("513 should be rejected");
    assert_eq!(error, "search query is too long");

    // 512 passes the IPC length check but fails the parser token cap; the
    // current API maps both to a generic invalid-query error.
    let parser_limit = "a".repeat(512);
    let error = fixture
        .state
        .search(&parser_limit, "all")
        .expect_err("512 should fail parsing");
    assert_eq!(error, "invalid search query");

    assert!(fixture
        .state
        .search("alpha", "folder")
        .expect("folder kind")
        .is_empty());
    assert_eq!(
        fixture
            .state
            .search("alpha", "bogus")
            .expect_err("invalid kind"),
        "invalid kind filter"
    );
    let results = fixture.state.search("a", "all").expect("search");
    assert!(!results.is_empty());
    assert!(results.iter().any(|item| item.path.ends_with("a.txt")));
    assert!(results.iter().all(|item| item.kind == "file"));
}

#[test]
fn organizer_list_is_unpaginated_and_all_file_kind() {
    let fixture = Fixture::new();
    let all: Vec<IndexedFile> = fixture.state.list().expect("list");
    assert_eq!(all.len(), 2);
    assert_eq!(
        all.iter().map(|item| item.id).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert!(all.iter().all(|item| item.kind == "file"));
    assert!(all.iter().any(|item| item.path.ends_with("a.txt")));
    assert!(all.iter().any(|item| item.path.ends_with("b.rs")));
}

#[test]
fn organizer_failure_logs_are_redacted() {
    let fixture = Fixture::new();
    let marker = unique("organizer");
    let missing_root = fixture.dir.path().join(format!("{marker}-root"));
    let query_marker = format!("{marker}-query");

    let logs = capture(|| {
        let error = fixture
            .state
            .index_folder(&missing_root.to_string_lossy())
            .expect_err("missing root should fail");
        assert_eq!(error, "folder does not exist");

        // Unterminated quote: the log must not carry the query text.
        let error = fixture
            .state
            .search(&format!("\"{query_marker}"), "all")
            .expect_err("bad query should fail");
        assert_eq!(error, "invalid search query");
    });

    assert!(logs.contains(r#""op":"organizer""#), "logs: {logs}");
    assert!(logs.contains(r#""phase":"index_folder""#), "logs: {logs}");
    assert!(logs.contains(r#""phase":"search""#), "logs: {logs}");
    assert_absent(&logs, &marker);
    assert_absent(&logs, &query_marker);
    assert_absent(&logs, &missing_root.to_string_lossy());
}

#[test]
fn organizer_error_kind_mapping_is_typed() {
    // The mapping is pure: a generic unknown message becomes Other, while the
    // known messages map to their kinds. No message is retained by the event.
    assert_eq!(ErrorKind::from_text("could not scan folder"), ErrorKind::Io);
    assert_eq!(ErrorKind::from_text("indexing failed"), ErrorKind::Db);
    assert_eq!(
        ErrorKind::from_text("invalid search query"),
        ErrorKind::Invalid
    );
    assert_eq!(ErrorKind::from_text("mystery failure"), ErrorKind::Other);
}

fn assert_absent(haystack: &str, needle: &str) {
    assert!(
        !haystack.contains(needle),
        "marker {needle:?} leaked: {haystack}"
    );
}
