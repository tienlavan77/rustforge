-- Remove the optional project-relative source folder.
-- Xóa thư mục source tương đối tùy chọn của project.
ALTER TABLE projects
    DROP COLUMN source_folder;
