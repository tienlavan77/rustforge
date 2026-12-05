-- Remove operational state only after draining MCP and backing up approvals.
-- Chỉ bỏ dữ liệu vận hành sau khi drain MCP và sao lưu phê duyệt.
DROP TABLE mcp_admin_rate_windows;
DROP TABLE mcp_approval_requests;
