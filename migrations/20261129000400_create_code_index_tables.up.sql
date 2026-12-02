-- Code index and graph tables for project-scoped source analysis.
-- Các bảng code index và graph cho phân tích source theo project.
CREATE TABLE code_index_files (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    path VARCHAR(700) NOT NULL,
    language VARCHAR(50) NULL,
    sha256 CHAR(71) NOT NULL,
    size_bytes BIGINT UNSIGNED NOT NULL,
    summary TEXT NULL,
    indexed_at DATETIME(6) NOT NULL,
    index_version BIGINT UNSIGNED NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_code_index_files_project_path UNIQUE (project_id, path),
    CONSTRAINT fk_code_index_files_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    INDEX idx_code_index_files_project_sha (project_id, sha256),
    INDEX idx_code_index_files_project_path (project_id, path)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE code_index_symbols (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    file_id BIGINT UNSIGNED NOT NULL,
    symbol_key VARCHAR(512) NOT NULL,
    name VARCHAR(255) NOT NULL,
    kind VARCHAR(64) NOT NULL,
    start_line INT UNSIGNED NULL,
    end_line INT UNSIGNED NULL,
    summary TEXT NULL,
    signature TEXT NULL,
    content_sha256 CHAR(71) NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_code_index_symbols_project_key UNIQUE (project_id, symbol_key),
    CONSTRAINT fk_code_index_symbols_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_symbols_file FOREIGN KEY (file_id) REFERENCES code_index_files(id) ON DELETE CASCADE,
    INDEX idx_code_index_symbols_project_file (project_id, file_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE code_index_imports (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    source_file_id BIGINT UNSIGNED NOT NULL,
    target_file_id BIGINT UNSIGNED NULL,
    import_name VARCHAR(512) NOT NULL,
    relation_kind VARCHAR(64) NOT NULL,
    is_broken BOOLEAN NOT NULL DEFAULT FALSE,
    PRIMARY KEY (id),
    CONSTRAINT fk_code_index_imports_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_imports_source FOREIGN KEY (source_file_id) REFERENCES code_index_files(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_imports_target FOREIGN KEY (target_file_id) REFERENCES code_index_files(id) ON DELETE SET NULL,
    INDEX idx_code_index_imports_project_source (project_id, source_file_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE code_index_calls (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    source_file_id BIGINT UNSIGNED NOT NULL,
    caller_symbol_id BIGINT UNSIGNED NULL,
    target_symbol_id BIGINT UNSIGNED NULL,
    line INT UNSIGNED NULL,
    is_broken BOOLEAN NOT NULL DEFAULT FALSE,
    PRIMARY KEY (id),
    CONSTRAINT fk_code_index_calls_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_calls_source FOREIGN KEY (source_file_id) REFERENCES code_index_files(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_calls_caller FOREIGN KEY (caller_symbol_id) REFERENCES code_index_symbols(id) ON DELETE SET NULL,
    CONSTRAINT fk_code_index_calls_target FOREIGN KEY (target_symbol_id) REFERENCES code_index_symbols(id) ON DELETE SET NULL,
    INDEX idx_code_index_calls_project_source (project_id, source_file_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE code_index_references (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    source_file_id BIGINT UNSIGNED NOT NULL,
    target_symbol_id BIGINT UNSIGNED NULL,
    line INT UNSIGNED NULL,
    is_broken BOOLEAN NOT NULL DEFAULT FALSE,
    PRIMARY KEY (id),
    CONSTRAINT fk_code_index_references_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_references_source FOREIGN KEY (source_file_id) REFERENCES code_index_files(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_references_target FOREIGN KEY (target_symbol_id) REFERENCES code_index_symbols(id) ON DELETE SET NULL,
    INDEX idx_code_index_references_project_source (project_id, source_file_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE code_index_tests (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    test_file_id BIGINT UNSIGNED NOT NULL,
    source_file_id BIGINT UNSIGNED NOT NULL,
    test_name VARCHAR(512) NOT NULL DEFAULT '',
    PRIMARY KEY (id),
    CONSTRAINT fk_code_index_tests_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_tests_test FOREIGN KEY (test_file_id) REFERENCES code_index_files(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_tests_source FOREIGN KEY (source_file_id) REFERENCES code_index_files(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE code_index_dependencies (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    source_file_id BIGINT UNSIGNED NOT NULL,
    target_file_id BIGINT UNSIGNED NULL,
    kind VARCHAR(64) NOT NULL,
    is_broken BOOLEAN NOT NULL DEFAULT FALSE,
    PRIMARY KEY (id),
    CONSTRAINT fk_code_index_dependencies_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_dependencies_source FOREIGN KEY (source_file_id) REFERENCES code_index_files(id) ON DELETE CASCADE,
    CONSTRAINT fk_code_index_dependencies_target FOREIGN KEY (target_file_id) REFERENCES code_index_files(id) ON DELETE SET NULL,
    UNIQUE KEY uq_code_index_dependencies_edge (project_id, source_file_id, target_file_id, kind)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE code_index_metadata (
    project_id BIGINT UNSIGNED NOT NULL,
    index_version BIGINT UNSIGNED NOT NULL DEFAULT 0,
    status VARCHAR(32) NOT NULL DEFAULT 'empty',
    updated_at DATETIME(6) NOT NULL,
    PRIMARY KEY (project_id),
    CONSTRAINT fk_code_index_metadata_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
