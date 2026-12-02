-- Index execution receipts for checksum and recovery auditing.
-- Receipt lần index để audit checksum và khôi phục.
CREATE TABLE code_index_receipts (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    status VARCHAR(32) NOT NULL,
    changed_paths JSON NOT NULL,
    indexed_paths JSON NOT NULL,
    skipped_paths JSON NOT NULL,
    broken_relations INT UNSIGNED NOT NULL DEFAULT 0,
    source_checksums JSON NOT NULL,
    index_version BIGINT UNSIGNED NULL,
    error_message TEXT NULL,
    started_at DATETIME(6) NOT NULL,
    completed_at DATETIME(6) NULL,
    PRIMARY KEY (id),
    CONSTRAINT fk_code_index_receipts_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    INDEX idx_code_index_receipts_project_status (project_id, status, id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
