-- Graph candidate and resolution metadata for explainable semantic indexing.
-- Metadata candidate và resolution graph để index semantic có thể giải thích.
ALTER TABLE code_index_symbols
    ADD COLUMN language VARCHAR(50) NULL AFTER kind,
    ADD COLUMN module_path VARCHAR(1024) NULL AFTER language,
    ADD COLUMN namespace VARCHAR(1024) NULL AFTER module_path,
    ADD COLUMN parent_symbol_id BIGINT UNSIGNED NULL AFTER file_id,
    ADD COLUMN receiver_type VARCHAR(512) NULL AFTER namespace,
    ADD COLUMN signature_hash CHAR(64) NULL AFTER signature;

ALTER TABLE code_index_imports
    ADD COLUMN resolution_status VARCHAR(32) NOT NULL DEFAULT 'unresolved' AFTER is_broken,
    ADD COLUMN resolution_reason VARCHAR(255) NULL AFTER resolution_status,
    ADD COLUMN resolution_method VARCHAR(64) NULL AFTER resolution_reason,
    ADD COLUMN confidence VARCHAR(16) NOT NULL DEFAULT 'low' AFTER resolution_method,
    ADD COLUMN resolver_version VARCHAR(64) NULL AFTER confidence,
    ADD COLUMN index_version BIGINT UNSIGNED NULL AFTER resolver_version,
    ADD COLUMN source_sha256 CHAR(71) NULL AFTER index_version,
    ADD COLUMN target_sha256 CHAR(71) NULL AFTER source_sha256,
    ADD COLUMN source_end_line INT UNSIGNED NULL AFTER target_sha256;

ALTER TABLE code_index_calls
    ADD COLUMN resolution_status VARCHAR(32) NOT NULL DEFAULT 'unresolved' AFTER is_broken,
    ADD COLUMN resolution_reason VARCHAR(255) NULL AFTER resolution_status,
    ADD COLUMN resolution_method VARCHAR(64) NULL AFTER resolution_reason,
    ADD COLUMN confidence VARCHAR(16) NOT NULL DEFAULT 'low' AFTER resolution_method,
    ADD COLUMN resolver_version VARCHAR(64) NULL AFTER confidence,
    ADD COLUMN index_version BIGINT UNSIGNED NULL AFTER resolver_version,
    ADD COLUMN source_sha256 CHAR(71) NULL AFTER index_version,
    ADD COLUMN target_sha256 CHAR(71) NULL AFTER source_sha256,
    ADD COLUMN source_end_line INT UNSIGNED NULL AFTER target_sha256;

ALTER TABLE code_index_references
    ADD COLUMN resolution_status VARCHAR(32) NOT NULL DEFAULT 'unresolved' AFTER is_broken,
    ADD COLUMN resolution_reason VARCHAR(255) NULL AFTER resolution_status,
    ADD COLUMN resolution_method VARCHAR(64) NULL AFTER resolution_reason,
    ADD COLUMN confidence VARCHAR(16) NOT NULL DEFAULT 'low' AFTER resolution_method,
    ADD COLUMN resolver_version VARCHAR(64) NULL AFTER confidence,
    ADD COLUMN index_version BIGINT UNSIGNED NULL AFTER resolver_version,
    ADD COLUMN source_sha256 CHAR(71) NULL AFTER index_version,
    ADD COLUMN target_sha256 CHAR(71) NULL AFTER source_sha256,
    ADD COLUMN source_end_line INT UNSIGNED NULL AFTER target_sha256;

ALTER TABLE code_index_dependencies
    ADD COLUMN resolution_status VARCHAR(32) NOT NULL DEFAULT 'unresolved' AFTER is_broken,
    ADD COLUMN resolution_reason VARCHAR(255) NULL AFTER resolution_status,
    ADD COLUMN resolution_method VARCHAR(64) NULL AFTER resolution_reason,
    ADD COLUMN confidence VARCHAR(16) NOT NULL DEFAULT 'low' AFTER resolution_method,
    ADD COLUMN resolver_version VARCHAR(64) NULL AFTER confidence,
    ADD COLUMN index_version BIGINT UNSIGNED NULL AFTER resolver_version,
    ADD COLUMN source_sha256 CHAR(71) NULL AFTER index_version,
    ADD COLUMN target_sha256 CHAR(71) NULL AFTER source_sha256;

ALTER TABLE code_index_imports ADD INDEX idx_code_index_imports_target (project_id, target_file_id);
ALTER TABLE code_index_calls ADD INDEX idx_code_index_calls_target (project_id, target_symbol_id);
ALTER TABLE code_index_references ADD INDEX idx_code_index_references_target (project_id, target_symbol_id);
ALTER TABLE code_index_dependencies ADD INDEX idx_code_index_dependencies_target (project_id, target_file_id);

CREATE TABLE code_index_scopes (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    file_id BIGINT UNSIGNED NOT NULL,
    parent_scope_id BIGINT UNSIGNED NULL,
    scope_kind VARCHAR(32) NOT NULL,
    name VARCHAR(512) NULL,
    start_line INT UNSIGNED NULL,
    end_line INT UNSIGNED NULL,
    PRIMARY KEY (id),
    INDEX idx_code_index_scopes_file (project_id, file_id),
    CONSTRAINT fk_code_index_scopes_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_scopes_file FOREIGN KEY (file_id) REFERENCES code_index_files(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_scopes_parent FOREIGN KEY (parent_scope_id) REFERENCES code_index_scopes(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE code_index_bindings (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    file_id BIGINT UNSIGNED NOT NULL,
    scope_id BIGINT UNSIGNED NULL,
    local_name VARCHAR(512) NOT NULL,
    binding_kind VARCHAR(64) NOT NULL,
    target_module VARCHAR(1024) NULL,
    target_name VARCHAR(512) NULL,
    target_symbol_id BIGINT UNSIGNED NULL,
    source_line INT UNSIGNED NULL,
    resolution_status VARCHAR(32) NOT NULL DEFAULT 'unresolved',
    PRIMARY KEY (id),
    INDEX idx_code_index_bindings_name (project_id, file_id, local_name),
    INDEX idx_code_index_bindings_target (project_id, target_symbol_id),
    CONSTRAINT fk_code_index_bindings_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_bindings_file FOREIGN KEY (file_id) REFERENCES code_index_files(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_bindings_scope FOREIGN KEY (scope_id) REFERENCES code_index_scopes(id) ON DELETE SET NULL,
    CONSTRAINT fk_code_index_bindings_target FOREIGN KEY (target_symbol_id) REFERENCES code_index_symbols(id) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
