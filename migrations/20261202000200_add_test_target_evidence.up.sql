-- Persist unresolved test target evidence for ordered worker resolution.
-- Lưu target evidence test chưa resolve để worker xử lý khi thứ tự job thay đổi.
ALTER TABLE code_index_tests
    MODIFY COLUMN source_file_id BIGINT UNSIGNED NULL,
    ADD COLUMN target_path_hint VARCHAR(700) NULL,
    ADD INDEX idx_code_index_tests_pending (project_id, target_path_hint);
