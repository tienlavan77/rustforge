-- Remove published facts revision and candidate identity columns.
-- Gỡ cột phiên bản facts đã publish và định danh candidate.
ALTER TABLE code_graph_reconciliation_jobs DROP COLUMN resolution_counts, DROP COLUMN published_graph_version;
ALTER TABLE code_index_dependencies DROP COLUMN target_specifier;
ALTER TABLE code_index_references DROP COLUMN target_specifier;
ALTER TABLE code_index_calls DROP COLUMN target_specifier;
ALTER TABLE code_index_metadata DROP COLUMN graph_index_version;
