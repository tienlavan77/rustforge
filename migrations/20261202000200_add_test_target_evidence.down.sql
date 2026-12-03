-- Roll back persisted unresolved test target evidence.
-- Hoàn tác target evidence test chưa resolve.
ALTER TABLE code_index_tests
    DROP INDEX idx_code_index_tests_pending,
    DROP COLUMN target_path_hint,
    MODIFY COLUMN source_file_id BIGINT UNSIGNED NOT NULL;
