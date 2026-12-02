-- Durable project-scoped queue for code index file changes.
-- Hàng đợi bền vững theo project cho các thay đổi file cần index.
CREATE TABLE code_index_jobs (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    path VARCHAR(700) NOT NULL,
    event_type VARCHAR(32) NOT NULL,
    source_checksum CHAR(71) NULL,
    status VARCHAR(32) NOT NULL DEFAULT 'pending',
    attempts INT UNSIGNED NOT NULL DEFAULT 0,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    processed_at DATETIME(6) NULL,
    error_message TEXT NULL,
    PRIMARY KEY (id),
    CONSTRAINT fk_code_index_jobs_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    INDEX idx_code_index_jobs_project_status (project_id, status, id),
    INDEX idx_code_index_jobs_project_path (project_id, path)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
