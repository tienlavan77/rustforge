-- Lease and bounded retry metadata for crash-safe index jobs.
-- Metadata lease và retry giới hạn cho job index có thể phục hồi sau crash.
ALTER TABLE code_index_jobs
    ADD COLUMN locked_at DATETIME(6) NULL AFTER status,
    ADD COLUMN max_attempts INT UNSIGNED NOT NULL DEFAULT 4 AFTER attempts,
    ADD INDEX idx_code_index_jobs_lease (project_id, status, locked_at);
