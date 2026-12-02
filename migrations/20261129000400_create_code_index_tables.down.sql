-- Remove project-scoped code index and graph tables.
-- Xóa các bảng code index và graph theo project.
DROP TABLE IF EXISTS code_index_metadata;
DROP TABLE IF EXISTS code_index_dependencies;
DROP TABLE IF EXISTS code_index_tests;
DROP TABLE IF EXISTS code_index_references;
DROP TABLE IF EXISTS code_index_calls;
DROP TABLE IF EXISTS code_index_imports;
DROP TABLE IF EXISTS code_index_symbols;
DROP TABLE IF EXISTS code_index_files;
