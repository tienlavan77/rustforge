-- Roll back test relation publication and checksum evidence.
-- Hoàn tác publication và checksum evidence của quan hệ test.
ALTER TABLE code_index_tests
    DROP COLUMN graph_version,
    DROP COLUMN index_version,
    DROP COLUMN source_sha256_snapshot,
    DROP COLUMN test_sha256_snapshot,
    DROP COLUMN resolution_reason,
    DROP COLUMN resolution_status;
