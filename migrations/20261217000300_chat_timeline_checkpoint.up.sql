ALTER TABLE chat_sessions
    ADD COLUMN timeline_sha256 CHAR(71) NULL,
    ADD COLUMN timeline_pending_sha256 CHAR(71) NULL,
    ADD COLUMN timeline_pending_sequence BIGINT UNSIGNED NULL,
    ADD COLUMN deleting BOOLEAN NOT NULL DEFAULT FALSE;

-- Older timeline_sequence was a turn-count placeholder, not a canonical checkpoint.
UPDATE chat_sessions SET timeline_sequence=0 WHERE timeline_sha256 IS NULL;
