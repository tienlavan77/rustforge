ALTER TABLE chat_sessions
    DROP FOREIGN KEY fk_chat_sessions_profile,
    DROP CONSTRAINT chk_chat_sessions_profile_version,
    ADD CONSTRAINT chk_chat_sessions_profile_version CHECK (profile_version IS NULL OR profile_version >= 1),
    MODIFY COLUMN profile_version BIGINT UNSIGNED NULL;
