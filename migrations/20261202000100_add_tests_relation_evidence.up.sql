-- Add publication and checksum evidence for test-to-source relations.
-- Thêm publication và checksum evidence cho quan hệ test tới source.
ALTER TABLE code_index_tests
    ADD COLUMN resolution_status VARCHAR(32) NOT NULL DEFAULT 'resolved',
    ADD COLUMN resolution_reason VARCHAR(255) NULL,
    ADD COLUMN test_sha256_snapshot CHAR(71) NULL,
    ADD COLUMN source_sha256_snapshot CHAR(71) NULL,
    ADD COLUMN index_version BIGINT UNSIGNED NULL,
    ADD COLUMN graph_version BIGINT UNSIGNED NULL;
