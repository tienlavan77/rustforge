-- Persist ambiguous targets and snapshots without choosing an exact edge.
-- Lưu các đích mơ hồ và snapshot mà không chọn edge chính xác.
CREATE TABLE code_index_edge_candidates (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    project_id BIGINT UNSIGNED NOT NULL,
    source_file_id BIGINT UNSIGNED NOT NULL,
    edge_type VARCHAR(24) NOT NULL,
    edge_id BIGINT UNSIGNED NOT NULL,
    target_file_id BIGINT UNSIGNED NULL,
    target_symbol_id BIGINT UNSIGNED NULL,
    target_path_snapshot VARCHAR(700) NOT NULL,
    target_symbol_key_snapshot VARCHAR(512) NULL,
    target_sha256_snapshot CHAR(71) NOT NULL,
    candidate_reason VARCHAR(64) NOT NULL,
    candidate_rank INT UNSIGNED NOT NULL,
    UNIQUE KEY uq_graph_candidate_rank (project_id, edge_type, edge_id, candidate_rank),
    INDEX idx_graph_candidate_source (project_id, source_file_id),
    CONSTRAINT fk_graph_candidate_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT fk_graph_candidate_source FOREIGN KEY (source_file_id) REFERENCES code_index_files(id) ON DELETE CASCADE,
    CONSTRAINT fk_graph_candidate_file FOREIGN KEY (target_file_id) REFERENCES code_index_files(id) ON DELETE SET NULL,
    CONSTRAINT fk_graph_candidate_symbol FOREIGN KEY (target_symbol_id) REFERENCES code_index_symbols(id) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
ALTER TABLE code_index_imports ADD COLUMN target_path_snapshot VARCHAR(700) NULL;
ALTER TABLE code_index_dependencies ADD COLUMN target_path_snapshot VARCHAR(700) NULL;
ALTER TABLE code_index_calls ADD COLUMN target_path_snapshot VARCHAR(700) NULL, ADD COLUMN target_symbol_key_snapshot VARCHAR(512) NULL;
ALTER TABLE code_index_references ADD COLUMN target_path_snapshot VARCHAR(700) NULL, ADD COLUMN target_symbol_key_snapshot VARCHAR(512) NULL;
