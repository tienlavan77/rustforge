-- Additive deterministic context checkpoints; the message transcript remains canonical.
-- Checkpoint context deterministic bổ sung; transcript message vẫn là nguồn canonical.
CREATE TABLE chat_context_checkpoints (
    session_id CHAR(12) NOT NULL,
    owner_user_id BIGINT UNSIGNED NOT NULL,
    project_id BIGINT UNSIGNED NOT NULL,
    policy_version VARCHAR(64) NOT NULL,
    generation BIGINT UNSIGNED NOT NULL,
    covered_through_sequence BIGINT UNSIGNED NOT NULL,
    prefix_digest CHAR(71) NOT NULL,
    summary_checksum CHAR(71) NOT NULL,
    summary TEXT NOT NULL,
    estimated_bytes BIGINT UNSIGNED NOT NULL,
    counter_source VARCHAR(64) NOT NULL,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    updated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    PRIMARY KEY (session_id, owner_user_id, project_id),
    CONSTRAINT chk_chat_context_checkpoint_summary CHECK (OCTET_LENGTH(summary) <= 65536)
);
