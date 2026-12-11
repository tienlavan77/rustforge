-- Immutable receipt retry identity; nullable for ordinary watcher events.
-- Identity retry receipt bất biến; nullable cho event watcher thông thường.
ALTER TABLE code_index_jobs ADD COLUMN request_key VARCHAR(100) CHARACTER SET ascii COLLATE ascii_bin NULL, ADD UNIQUE KEY uq_index_job_receipt (project_id, request_key);
