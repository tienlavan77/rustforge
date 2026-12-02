-- Roll back crash-recovery metadata for code index jobs.
-- Rollback metadata phục hồi crash của job code index.
ALTER TABLE code_index_jobs
    DROP INDEX idx_code_index_jobs_lease,
    DROP COLUMN max_attempts,
    DROP COLUMN locked_at;
