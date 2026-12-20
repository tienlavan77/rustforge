ALTER TABLE chat_sessions
    ADD COLUMN profile_version BIGINT UNSIGNED NULL AFTER profile_id,
    ADD COLUMN timeline_sequence BIGINT UNSIGNED NOT NULL DEFAULT 0 AFTER last_sequence,
    ADD CONSTRAINT chk_chat_sessions_profile_version CHECK (profile_version IS NULL OR profile_version >= 1);

CREATE INDEX idx_chat_sessions_project_profile
    ON chat_sessions (project_id, profile_id, profile_version);
