-- Persistent MCP control-plane state with append-only audit evidence.
-- State control plane MCP persistent cùng audit evidence chỉ append.
CREATE TABLE mcp_tools (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    name VARCHAR(128) NOT NULL,
    version VARCHAR(64) NOT NULL,
    description VARCHAR(2000) NOT NULL,
    input_schema JSON NOT NULL,
    schema_hash CHAR(64) NOT NULL,
    handler VARCHAR(64) NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'draft',
    created_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    updated_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    removed_at TIMESTAMP(6) NULL,
    PRIMARY KEY (id),
    UNIQUE KEY uq_mcp_tools_name_version (name, version),
    CONSTRAINT chk_mcp_tools_status CHECK (status IN ('draft','published','enabled','draining','disabled','removed'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE mcp_tool_capabilities (
    tool_id BIGINT UNSIGNED NOT NULL,
    capability VARCHAR(64) NOT NULL,
    PRIMARY KEY (tool_id, capability),
    CONSTRAINT fk_mcp_tool_capability_tool FOREIGN KEY (tool_id) REFERENCES mcp_tools(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE mcp_tool_policies (
    policy_id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    tool_id BIGINT UNSIGNED NOT NULL,
    scope VARCHAR(16) NOT NULL,
    project_id BIGINT UNSIGNED NULL,
    principal_role VARCHAR(64) NOT NULL,
    capability VARCHAR(64) NOT NULL,
    effect VARCHAR(8) NOT NULL DEFAULT 'deny',
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    version BIGINT UNSIGNED NOT NULL DEFAULT 1,
    updated_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    PRIMARY KEY (policy_id),
    INDEX idx_mcp_policy_scope (scope, project_id, principal_role, status),
    CONSTRAINT fk_mcp_policy_tool FOREIGN KEY (tool_id) REFERENCES mcp_tools(id) ON DELETE CASCADE,
    CONSTRAINT fk_mcp_policy_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT chk_mcp_policy_effect CHECK (effect IN ('allow','deny'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE mcp_registry_revisions (
    revision BIGINT UNSIGNED NOT NULL,
    mutation_id CHAR(36) NOT NULL,
    actor_id BIGINT UNSIGNED NULL,
    operation VARCHAR(32) NOT NULL,
    created_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    PRIMARY KEY (revision),
    UNIQUE KEY uq_mcp_registry_mutation (mutation_id),
    CONSTRAINT fk_mcp_registry_actor FOREIGN KEY (actor_id) REFERENCES users(id) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE mcp_audit_events (
    event_id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    mutation_id CHAR(36) NOT NULL,
    actor_id BIGINT UNSIGNED NULL,
    action VARCHAR(64) NOT NULL,
    resource_type VARCHAR(32) NOT NULL,
    resource_id VARCHAR(256) NOT NULL,
    outcome VARCHAR(16) NOT NULL,
    reason_code VARCHAR(64) NOT NULL,
    registry_revision BIGINT UNSIGNED NULL,
    correlation_id CHAR(36) NOT NULL,
    created_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    PRIMARY KEY (event_id),
    UNIQUE KEY uq_mcp_audit_mutation_action (mutation_id, action, outcome),
    INDEX idx_mcp_audit_created (created_at, event_id),
    CONSTRAINT fk_mcp_audit_actor FOREIGN KEY (actor_id) REFERENCES users(id) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
