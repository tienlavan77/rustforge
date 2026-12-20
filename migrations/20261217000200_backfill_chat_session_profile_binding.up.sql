UPDATE chat_sessions AS sessions
JOIN agents AS profiles ON profiles.id = sessions.profile_id
SET sessions.profile_version = profiles.version
WHERE sessions.profile_version IS NULL;

ALTER TABLE chat_sessions
    MODIFY COLUMN profile_version BIGINT UNSIGNED NOT NULL,
    DROP CONSTRAINT chk_chat_sessions_profile_version,
    ADD CONSTRAINT chk_chat_sessions_profile_version CHECK (profile_version >= 1),
    ADD CONSTRAINT fk_chat_sessions_profile
        FOREIGN KEY (profile_id) REFERENCES agents(id);
