ALTER TABLE projects
    ADD COLUMN slug VARCHAR(191) NULL AFTER name,
    ADD COLUMN git_repository_url VARCHAR(500) NULL AFTER root_path,
    ADD COLUMN description TEXT NULL AFTER git_repository_url,
    ADD COLUMN language VARCHAR(50) NULL AFTER description;

UPDATE projects
SET slug = LOWER(
    TRIM(BOTH '-' FROM REGEXP_REPLACE(name, '[^a-zA-Z0-9]+', '-'))
)
WHERE slug IS NULL;

ALTER TABLE projects
    MODIFY COLUMN slug VARCHAR(191) NOT NULL,
    ADD CONSTRAINT uq_projects_slug UNIQUE (slug);
