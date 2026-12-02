-- Remove retained graph target snapshots and ambiguous candidates.
-- Gỡ snapshot đích graph và candidate mơ hồ.
ALTER TABLE code_index_references DROP COLUMN target_symbol_key_snapshot, DROP COLUMN target_path_snapshot;
ALTER TABLE code_index_calls DROP COLUMN target_symbol_key_snapshot, DROP COLUMN target_path_snapshot;
ALTER TABLE code_index_dependencies DROP COLUMN target_path_snapshot;
ALTER TABLE code_index_imports DROP COLUMN target_path_snapshot;
DROP TABLE code_index_edge_candidates;
