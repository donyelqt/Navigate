CREATE TABLE IF NOT EXISTS files (
    path TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    ext TEXT,
    size_bytes INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    kind TEXT NOT NULL,
    content_indexed INTEGER NOT NULL DEFAULT 0,
    extract_version INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'indexed',
    indexed_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS texts (
    path TEXT PRIMARY KEY REFERENCES files(path) ON DELETE CASCADE,
    content TEXT NOT NULL,
    extract_version INTEGER NOT NULL
);

-- Normal FTS5, not contentless: contentless tables reject UPDATE and
-- DELETE, and this index must update rows when files change.
CREATE VIRTUAL TABLE IF NOT EXISTS files_fts USING fts5(path, name, content);

CREATE TABLE IF NOT EXISTS checkpoint (
    root TEXT PRIMARY KEY,
    cursor TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
