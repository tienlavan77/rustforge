-- Store the sha256: prefixed schema hash used by the compiled registry.
-- Lưu schema hash có tiền tố sha256: dùng bởi registry biên dịch.
ALTER TABLE mcp_tools MODIFY schema_hash CHAR(71) NOT NULL;
ALTER TABLE mcp_registry_revisions MODIFY payload_hash CHAR(71) NULL;
