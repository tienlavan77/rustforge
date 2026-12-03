-- Project-scoped Git metadata without credentials.
-- Metadata Git theo project, không chứa credential.
CREATE TABLE project_git_integrations (
    project_id BIGINT UNSIGNED NOT NULL,
    remote_name VARCHAR(64) NOT NULL DEFAULT 'origin',
    repository_url VARCHAR(500) NULL,
    transport VARCHAR(16) NULL,
    default_branch VARCHAR(255) NULL,
    install_status VARCHAR(32) NOT NULL DEFAULT 'not_initialized',
    authentication_status VARCHAR(32) NOT NULL DEFAULT 'not_checked',
    identity_status VARCHAR(32) NOT NULL DEFAULT 'not_checked',
    github_account_id VARCHAR(128) NULL,
    github_username VARCHAR(255) NULL,
    github_email_verification_status VARCHAR(32) NOT NULL DEFAULT 'not_checked',
    last_verified_at TIMESTAMP(6) NULL,
    created_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    updated_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6)
        ON UPDATE CURRENT_TIMESTAMP(6),
    PRIMARY KEY (project_id),
    CONSTRAINT fk_project_git_integrations_project
        FOREIGN KEY (project_id) REFERENCES projects(id)
        ON DELETE CASCADE
) ENGINE=InnoDB
  DEFAULT CHARSET=utf8mb4
  COLLATE=utf8mb4_unicode_ci;
