-- Persist the trusted built-in key separately from display metadata.
-- Lưu key built-in đáng tin cậy tách khỏi metadata hiển thị.
ALTER TABLE mcp_tools ADD COLUMN handler_key VARCHAR(64) NULL AFTER handler;
UPDATE mcp_tools SET handler_key = handler WHERE handler_key IS NULL;
ALTER TABLE mcp_tools MODIFY handler_key VARCHAR(64) NOT NULL;
