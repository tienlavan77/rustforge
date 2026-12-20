-- Durable checksum anchors for private provider continuation journals.
-- Neo checksum bền vững cho journal continuation provider nội bộ.
CREATE TABLE chat_continuations (
    session_id CHAR(12) NOT NULL,
    owner_user_id BIGINT UNSIGNED NOT NULL,
    project_id BIGINT UNSIGNED NOT NULL,
    sha256 VARCHAR(71) NULL,
    pending_sha256 VARCHAR(71) NULL,
    PRIMARY KEY (session_id, owner_user_id, project_id)
);
