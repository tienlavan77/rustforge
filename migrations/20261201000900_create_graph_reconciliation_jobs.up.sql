-- Durable project-scoped graph reconciliation jobs with bounded retry state.
-- Job reconcile graph bền vững theo project với trạng thái retry giới hạn.
CREATE TABLE code_graph_reconciliation_jobs (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    scope_kind VARCHAR(32) NOT NULL,
    path VARCHAR(700) NULL,
    requested_index_version BIGINT UNSIGNED NULL,
    status VARCHAR(32) NOT NULL DEFAULT 'pending',
    attempts INT UNSIGNED NOT NULL DEFAULT 0,
    locked_at DATETIME(6) NULL,
    completed_at DATETIME(6) NULL,
    error_message TEXT NULL,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    PRIMARY KEY (id),
    CONSTRAINT fk_graph_reconciliation_jobs_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    INDEX idx_graph_reconciliation_jobs_claim (project_id, status, id),
    INDEX idx_graph_reconciliation_jobs_path (project_id, path)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
