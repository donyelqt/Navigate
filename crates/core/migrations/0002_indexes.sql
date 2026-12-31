-- Supporting indexes for Task 16 filter queries.
-- Filters on ext, kind, and mtime_ns are applied in SQL against the
-- files table, so these indexes keep the filtered candidate scan bounded.

CREATE INDEX IF NOT EXISTS idx_files_ext ON files(ext);
CREATE INDEX IF NOT EXISTS idx_files_kind ON files(kind);
CREATE INDEX IF NOT EXISTS idx_files_mtime_ns ON files(mtime_ns);
