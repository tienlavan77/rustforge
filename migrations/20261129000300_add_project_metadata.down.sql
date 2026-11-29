ALTER TABLE projects
    DROP INDEX uq_projects_slug,
    DROP COLUMN language,
    DROP COLUMN description,
    DROP COLUMN git_repository_url,
    DROP COLUMN slug;
