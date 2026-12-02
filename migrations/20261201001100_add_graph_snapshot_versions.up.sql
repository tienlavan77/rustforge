-- Snapshot and publication versions for compare-and-publish reconciliation.
-- Version snapshot và publication cho reconciliation compare-and-publish.
ALTER TABLE code_graph_reconciliation_jobs
    ADD COLUMN base_index_version BIGINT UNSIGNED NULL AFTER requested_index_version,
    ADD COLUMN base_graph_version BIGINT UNSIGNED NULL AFTER base_index_version,
    ADD COLUMN resolver_version VARCHAR(64) NULL AFTER base_graph_version,
    ADD COLUMN max_attempts INT UNSIGNED NOT NULL DEFAULT 4 AFTER attempts,
    ADD INDEX idx_graph_reconciliation_jobs_lease (project_id, status, locked_at);

ALTER TABLE code_index_metadata
    ADD COLUMN graph_version BIGINT UNSIGNED NOT NULL DEFAULT 0 AFTER index_version,
    ADD COLUMN resolver_version VARCHAR(64) NULL AFTER graph_version;
