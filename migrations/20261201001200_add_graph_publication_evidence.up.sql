-- Track the published facts revision and retain candidate identities.
-- Theo dõi phiên bản facts đã publish và lưu định danh candidate.
ALTER TABLE code_index_metadata ADD COLUMN graph_index_version BIGINT UNSIGNED NULL;
ALTER TABLE code_index_calls ADD COLUMN target_specifier TEXT NULL;
ALTER TABLE code_index_references ADD COLUMN target_specifier TEXT NULL;
ALTER TABLE code_index_dependencies ADD COLUMN target_specifier TEXT NULL;
ALTER TABLE code_graph_reconciliation_jobs
    ADD COLUMN published_graph_version BIGINT UNSIGNED NULL,
    ADD COLUMN resolution_counts JSON NULL;
