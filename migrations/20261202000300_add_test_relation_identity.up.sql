-- Ensure one logical test relation per project, test name, and authoritative target hint.
-- Đảm bảo một quan hệ test logic duy nhất theo project, tên test và target hint.
ALTER TABLE code_index_tests
    ADD UNIQUE KEY uq_code_index_tests_identity (project_id, test_file_id, test_name, target_path_hint);
