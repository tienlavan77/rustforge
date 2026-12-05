-- Serialize registry updates and retain exact mutation receipts.
-- Tuần tự hóa cập nhật registry và giữ biên nhận mutation chính xác.
CREATE TABLE mcp_registry_head (
    singleton TINYINT UNSIGNED PRIMARY KEY CHECK (singleton = 1),
    revision BIGINT UNSIGNED NOT NULL
) ENGINE=InnoDB;

INSERT INTO mcp_registry_head (singleton, revision)
SELECT 1, GREATEST(1, COALESCE(MAX(revision), 1)) FROM mcp_registry_revisions;

ALTER TABLE mcp_registry_revisions
    ADD COLUMN payload_hash CHAR(64) NULL,
    ADD COLUMN receipt JSON NULL;
