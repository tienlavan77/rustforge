-- Roll back MCP control-plane tables in dependency order.
-- Rollback các bảng control plane MCP theo thứ tự dependency.
DROP TABLE IF EXISTS mcp_audit_events;
DROP TABLE IF EXISTS mcp_registry_revisions;
DROP TABLE IF EXISTS mcp_tool_policies;
DROP TABLE IF EXISTS mcp_tool_capabilities;
DROP TABLE IF EXISTS mcp_tools;
