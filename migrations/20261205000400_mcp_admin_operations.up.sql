-- Persist operator approval and shared fixed-window request budgets.
-- Lưu phê duyệt quản trị và hạn mức dùng chung theo cửa sổ cố định.
CREATE TABLE mcp_approval_requests (
    mutation_id CHAR(36) PRIMARY KEY,
    payload_hash CHAR(71) NOT NULL,
    requested_by BIGINT UNSIGNED NOT NULL,
    approved_by BIGINT UNSIGNED NULL,
    expires_at DATETIME(6) NOT NULL,
    consumed BOOLEAN NOT NULL DEFAULT FALSE,
    CHECK (approved_by IS NULL OR approved_by <> requested_by)
) ENGINE=InnoDB;

CREATE TABLE mcp_admin_rate_windows (
    user_id BIGINT UNSIGNED NOT NULL,
    scope VARCHAR(16) NOT NULL,
    window_minute BIGINT UNSIGNED NOT NULL,
    used SMALLINT UNSIGNED NOT NULL,
    PRIMARY KEY (user_id,scope),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
) ENGINE=InnoDB;
