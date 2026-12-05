-- Add chained integrity evidence and retention metadata to append-only audit rows.
-- Thêm bằng chứng integrity dạng chuỗi và metadata retention cho audit append-only.
ALTER TABLE mcp_audit_events
    ADD COLUMN previous_digest CHAR(64) NULL,
    ADD COLUMN event_digest CHAR(64) NULL,
    ADD COLUMN archived_at TIMESTAMP(6) NULL;

CREATE INDEX idx_mcp_audit_digest ON mcp_audit_events(event_id, event_digest);
