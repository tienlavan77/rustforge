-- Remove only the receipt identity extension.
-- Chỉ gỡ phần mở rộng identity receipt.
ALTER TABLE code_index_jobs DROP INDEX uq_index_job_receipt, DROP COLUMN request_key;
