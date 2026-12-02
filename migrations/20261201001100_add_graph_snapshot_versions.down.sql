-- Roll back reconciliation snapshot and publication versions.
-- Rollback version snapshot và publication của reconciliation.
ALTER TABLE code_index_metadata
    DROP COLUMN resolver_version,
    DROP COLUMN graph_version;
ALTER TABLE code_graph_reconciliation_jobs
    DROP INDEX idx_graph_reconciliation_jobs_lease,
    DROP COLUMN max_attempts,
    DROP COLUMN resolver_version,
    DROP COLUMN base_graph_version,
    DROP COLUMN base_index_version;
