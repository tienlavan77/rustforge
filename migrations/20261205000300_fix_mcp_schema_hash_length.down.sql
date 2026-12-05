-- Restore the previous schema hash width after MCP traffic is drained.
-- Khôi phục độ dài hash cũ sau khi dừng traffic MCP.
ALTER TABLE mcp_tools MODIFY schema_hash CHAR(64) NOT NULL;
ALTER TABLE mcp_registry_revisions MODIFY payload_hash CHAR(64) NULL;
