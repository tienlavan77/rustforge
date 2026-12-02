-- Add an optional project-relative source folder for indexing and workers.
-- Thêm thư mục source tương đối tùy chọn cho việc index và worker của project.
ALTER TABLE projects
    ADD COLUMN source_folder VARCHAR(700) NULL AFTER root_path;
