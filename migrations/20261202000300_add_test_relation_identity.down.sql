-- Roll back the logical test relation identity constraint.
-- Hoàn tác ràng buộc định danh quan hệ test logic.
ALTER TABLE code_index_tests
    DROP INDEX uq_code_index_tests_identity;
