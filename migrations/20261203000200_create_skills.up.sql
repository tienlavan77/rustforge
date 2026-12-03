-- Persistent global and project-scoped skill catalog.
-- Catalog skill global và theo project.
CREATE TABLE skills (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NULL,
    scope_key BIGINT UNSIGNED AS (COALESCE(project_id, 0)) STORED,
    slug VARCHAR(128) NOT NULL,
    name VARCHAR(255) NOT NULL,
    description VARCHAR(2000) NOT NULL,
    source_path VARCHAR(1024) NOT NULL,
    source_scope VARCHAR(16) NOT NULL,
    version VARCHAR(64) NOT NULL DEFAULT '1',
    languages JSON NULL,
    tasks JSON NULL,
    triggers JSON NULL,
    priority INT NOT NULL DEFAULT 0,
    precedence VARCHAR(32) NOT NULL DEFAULT 'global',
    content MEDIUMTEXT NOT NULL,
    content_checksum CHAR(64) NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    source_revision VARCHAR(128) NULL,
    created_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    updated_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    PRIMARY KEY (id),
    UNIQUE KEY uq_skills_scope_slug_version (scope_key, slug, version),
    INDEX idx_skills_project_status (project_id, status),
    CONSTRAINT fk_skills_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE skill_references (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    skill_id BIGINT UNSIGNED NOT NULL,
    relative_path VARCHAR(1024) NOT NULL,
    title VARCHAR(255) NOT NULL,
    content MEDIUMTEXT NOT NULL,
    content_checksum CHAR(64) NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    created_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    updated_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    PRIMARY KEY (id),
    UNIQUE KEY uq_skill_references_path (skill_id, relative_path),
    CONSTRAINT fk_skill_references_skill FOREIGN KEY (skill_id) REFERENCES skills(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
