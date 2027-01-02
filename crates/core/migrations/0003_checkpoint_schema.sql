-- Checkpoint v2 adds the structured fields the resumable scanner uses.
--
-- The legacy row keeps its opaque cursor and is backfilled so old databases
-- resume without a cold scan. `complete` is 0 for every migrated row: the
-- cursor is a prefix, not a finished scan. `batch_size` is unknown before the
-- scanner starts writing structured checkpoints.

ALTER TABLE checkpoint ADD COLUMN committed INTEGER NOT NULL DEFAULT 0;
ALTER TABLE checkpoint ADD COLUMN prefix_fingerprint TEXT NOT NULL DEFAULT '';
ALTER TABLE checkpoint ADD COLUMN complete INTEGER NOT NULL DEFAULT 0;
ALTER TABLE checkpoint ADD COLUMN batch_size INTEGER NOT NULL DEFAULT 0;

UPDATE checkpoint
SET committed = CASE
        WHEN instr(cursor, char(31)) > 0
        THEN CAST(substr(cursor, 1, instr(cursor, char(31)) - 1) AS INTEGER)
        ELSE 0
    END,
    prefix_fingerprint = CASE
        WHEN instr(cursor, char(31)) > 0
        THEN substr(cursor, instr(cursor, char(31)) + 1)
        ELSE ''
    END,
    complete = 0,
    batch_size = 0;