-- Roll back semantic graph resolution metadata.
-- Rollback metadata resolution semantic của graph.
DROP TABLE IF EXISTS code_index_bindings;
DROP TABLE IF EXISTS code_index_scopes;

ALTER TABLE code_index_dependencies
    DROP INDEX idx_code_index_dependencies_target,
    DROP COLUMN target_sha256,
    DROP COLUMN source_sha256,
    DROP COLUMN index_version,
    DROP COLUMN resolver_version,
    DROP COLUMN confidence,
    DROP COLUMN resolution_method,
    DROP COLUMN resolution_reason,
    DROP COLUMN resolution_status;

ALTER TABLE code_index_references
    DROP INDEX idx_code_index_references_target,
    DROP COLUMN source_end_line,
    DROP COLUMN target_sha256,
    DROP COLUMN source_sha256,
    DROP COLUMN index_version,
    DROP COLUMN resolver_version,
    DROP COLUMN confidence,
    DROP COLUMN resolution_method,
    DROP COLUMN resolution_reason,
    DROP COLUMN resolution_status;

ALTER TABLE code_index_calls
    DROP INDEX idx_code_index_calls_target,
    DROP COLUMN source_end_line,
    DROP COLUMN target_sha256,
    DROP COLUMN source_sha256,
    DROP COLUMN index_version,
    DROP COLUMN resolver_version,
    DROP COLUMN confidence,
    DROP COLUMN resolution_method,
    DROP COLUMN resolution_reason,
    DROP COLUMN resolution_status;

ALTER TABLE code_index_imports
    DROP INDEX idx_code_index_imports_target,
    DROP COLUMN source_end_line,
    DROP COLUMN target_sha256,
    DROP COLUMN source_sha256,
    DROP COLUMN index_version,
    DROP COLUMN resolver_version,
    DROP COLUMN confidence,
    DROP COLUMN resolution_method,
    DROP COLUMN resolution_reason,
    DROP COLUMN resolution_status;

ALTER TABLE code_index_symbols
    DROP COLUMN signature_hash,
    DROP COLUMN receiver_type,
    DROP COLUMN parent_symbol_id,
    DROP COLUMN namespace,
    DROP COLUMN module_path,
    DROP COLUMN language;
