DROP INDEX idx_chat_sessions_project_profile ON chat_sessions;

ALTER TABLE chat_sessions
    DROP CONSTRAINT chk_chat_sessions_profile_version,
    DROP COLUMN timeline_sequence,
    DROP COLUMN profile_version;
