-- Remove audit integrity metadata after the control plane is drained and backed up.
-- Bỏ metadata integrity audit sau khi drain control plane và backup.
DROP INDEX idx_mcp_audit_digest ON mcp_audit_events;
ALTER TABLE mcp_audit_events DROP COLUMN archived_at, DROP COLUMN event_digest, DROP COLUMN previous_digest;
