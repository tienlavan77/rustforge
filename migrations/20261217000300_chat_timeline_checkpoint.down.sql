ALTER TABLE chat_sessions
    DROP COLUMN timeline_sha256,
    DROP COLUMN timeline_pending_sha256,
    DROP COLUMN timeline_pending_sequence,
    DROP COLUMN deleting;
