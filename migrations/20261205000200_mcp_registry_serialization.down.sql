-- Remove the serialization row and receipt columns after draining MCP.
-- Bỏ dòng tuần tự và cột biên nhận sau khi dừng nhận request MCP.
ALTER TABLE mcp_registry_revisions DROP COLUMN receipt, DROP COLUMN payload_hash;
DROP TABLE mcp_registry_head;
